//! The song as it sounds: measured for `song.measure` and `check`, and rendered into WAV files.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use kition_kit::kdm::ObjectId;
use kition_kit::kdm::music_map::{MusicSection, Timing};
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_kit::outputs::OutputInfo;
use kition_media_music::mixer::GraphError;
use kition_media_music::synth::create_instrument;
use kition_media_music::{Score, ScoreError, Sounds};
use kition_music_kdm::{Beat, MusicMap, Section, SongModel, TrackKind, types};
use kition_music_model::params::{bare, named, typed};
use kition_music_model::score::{score, too_many_effects};
use kition_music_sound::{Ask, Depth, Listened, Measures, Rendering, listen_with, stem, stems};
use serde_json::{Map, Value, json};

use crate::MusicDocument;
use crate::files::{file_name, invalid};

/// The most a check renders by itself, in [`cost`]: three minutes of a band, about two seconds of work.
const CHECKED: u64 = 200_000_000;
/// The most bytes an export makes.
struct Most {
    file: u64,
    /// All the files together: of an export that holds them until it is done, and of one in steps,
    /// whose files are taken as they are made.
    held: u64,
    in_steps: u64,
}
/// A page's engine has 4 GB for everything. A file is there with its samples while it is written, in up
/// to four times its size.
const PAGE: Most = Most { file: 512 << 20, held: 1 << 30, in_steps: 2 << 30 };
const PROCESS: Most = Most { file: 1 << 30, held: 8 << 30, in_steps: 8 << 30 };
const MOST: Most = if cfg!(target_pointer_width = "32") { PAGE } else { PROCESS };
/// How long a song may ring on after its end in a file, in seconds.
const TAIL: u64 = 30;
/// The two kinds of export, as places in [`MusicDocument::exported`].
const AT_ONCE: usize = 0;
const IN_STEPS: usize = 1;
/// How much of a file is rendered at a time: a second of sound.
const PIECE: usize = 48_000;

fn failed(error: ScoreError) -> String {
    match error {
        // There was room for the effects, which `score` counts, and not for the lines that wait for the late
        // ones among them.
        ScoreError::Mix(GraphError::TooMuchMemory(_)) => too_many_effects().to_string(),
        error => format!("the song cannot be played: {error}"),
    }
}

/// Clock time as samples, and back.
pub(crate) fn sample_at(ticks: i64, rate: u32) -> u64 {
    let second = i128::from(TICKS_PER_SECOND);
    u64::try_from((i128::from(ticks) * i128::from(rate) + second / 2) / second).unwrap_or_default()
}

pub(crate) fn ticks_of(samples: u64, rate: u32) -> i64 {
    i64::try_from(i128::from(samples) * i128::from(TICKS_PER_SECOND) / i128::from(rate.max(1))).unwrap_or(i64::MAX)
}

/// The times of the song's beats: worked out once for all that are asked for, as a ramp has many tempos.
pub(crate) fn timing(model: &SongModel) -> Result<Timing, String> {
    model.map.timing().map_err(|error| format!("the song cannot be played: {error}"))
}

pub(crate) fn beat_at(timing: &Timing, beat: Beat, rate: u32) -> u64 {
    timing.tick_at(beat).map_or(0, |tick| sample_at(tick.ticks(), rate))
}

/// What a sample of a recording costs to decode, in [`cost`]: five minutes take one to three seconds in a
/// page's engine, by the format and whether the rate is another.
const DECODED: u64 = 16;
/// The same of a sample of an instrument's own recordings, which are all of the quickest format and at the rate
/// it is decoded at: those of seven take a second.
const OWN: u64 = 2;

/// How much work a score is to render: samples of its strips, of its notes with what they ring on, and of
/// its recordings.
fn cost(score: &Score) -> u64 {
    let ring = u64::from(score.sample_rate) / 2;
    let effects = |strip: &kition_media_music::mixer::Strip| strip.inserts.iter().filter(|insert| insert.enabled).count() as u64;
    let strips: u64 = score.mix.strips.iter().map(|strip| score.length * (1 + 2 * effects(strip))).sum();
    let notes: u64 = score.parts.iter().flat_map(|part| &part.notes).map(|note| note.end - note.start + ring).sum();
    let takes: u64 = score.parts.iter().flat_map(|part| &part.takes).map(|take| take.end - take.start).sum();
    strips + notes + takes
}

/// The sections as samples, in their order.
fn sections(model: &SongModel, timing: &Timing) -> Vec<Range<u64>> {
    let at = |units: i64| beat_at(timing, Beat::new(units).unwrap_or_default(), model.sample_rate);
    model.sections.iter().map(|section| at(section.start.units())..at(section.start.units() + section.duration.units())).collect()
}

fn rounded(value: Option<f64>, places: i32) -> Value {
    let scale = 10f64.powi(places);
    // −0 is 0.
    value.map_or(Value::Null, |value| json!((value * scale).round() / scale + 0.0))
}

/// What is measured, without what there is none of.
fn told(measures: &Measures) -> Map<String, Value> {
    let bands = measures
        .bands
        .map(|[low, middle, high]| json!({ "low": rounded(Some(low), 2), "middle": rounded(Some(middle), 2), "high": rounded(Some(high), 2) }));
    let members = [
        ("loudness", rounded(measures.loudness, 1)),
        ("truePeak", rounded(measures.peak, 1)),
        ("bands", json!(bands)),
        ("stereoWidth", rounded(measures.width, 2)),
        ("correlation", rounded(measures.correlation, 2)),
    ];
    members.into_iter().filter(|(_, value)| !value.is_null()).map(|(name, value)| (name.to_owned(), value)).collect()
}

fn about(ty: &str, id: &ObjectId, name: &str, measures: &Measures) -> Map<String, Value> {
    let mut out = told(measures);
    out.insert("id".into(), typed(ty, id));
    out.insert("name".into(), json!(name));
    out
}

impl MusicDocument {
    fn score(&self) -> Result<Score, String> {
        Ok(score(self.model(), self.model().sample_rate)?)
    }

    /// The whole song in numbers, each strip and section among them when they are asked for; rendered
    /// again only when the song changed, or more is asked for.
    fn listened(&self, score: &Score, sounds: &Sounds, ask: &Ask) -> Result<Arc<Listened>, String> {
        if let Some(kept) = self.kept().filter(|kept| !ask.strips || !kept.strips.is_empty()) {
            return Ok(kept);
        }
        let listened = Arc::new(listen_with(score, ask, &create_instrument, sounds).map_err(failed)?);
        *self.listened.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((self.revision, listened.clone()));
        Ok(listened)
    }

    fn kept(&self) -> Option<Arc<Listened>> {
        let kept = self.listened.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        kept.as_ref().filter(|(at, _)| *at == self.revision).map(|(_, listened)| listened.clone())
    }

    /// What there is to say of the sound: what was measured, or what a song short enough to render in a
    /// moment measures. `None` for a longer one nobody has measured since its last change.
    pub(crate) fn sound_to_check(&self) -> Option<Result<Arc<Listened>, String>> {
        if let Some(kept) = self.kept() {
            return Some(Ok(kept));
        }
        if self.missing_instruments() != json!([]) {
            return None;
        }
        let (recordings, own) = self.to_decode();
        match self.score() {
            Ok(score) if cost(&score) + DECODED * recordings + OWN * own > CHECKED => None,
            Ok(score) => Some(self.listened(&score, &self.sounds(), &Ask::mix())),
            Err(error) => Some(Err(error)),
        }
    }

    /// `song.measure {start?, duration?, ids?}`.
    pub(crate) fn measure(&self, params: &Value) -> Result<Value, String> {
        let time = |key: &str, least: i64| {
            let given = params.get(key).filter(|value| !value.is_null());
            given
                .map(|value| {
                    value.as_i64().filter(|ticks| *ticks >= least).ok_or_else(|| {
                        invalid(format!("`{key}` is {value}: it is a time in seconds, {}", if least > 0 { "above 0" } else { "0 or later" }))
                    })
                })
                .transpose()
        };
        let (start, duration) = (time("start", 0)?, time("duration", 1)?);
        let model = self.model();
        let only = self.asked_for(params)?;
        let asked = |id: &ObjectId| only.as_ref().is_none_or(|only| only.contains(id));
        let rate = model.sample_rate;
        let from = sample_at(start.unwrap_or(0), rate);
        let to = duration.map_or(u64::MAX, |duration| sample_at(start.unwrap_or(0).saturating_add(duration), rate));
        let timing = timing(model)?;
        let (score, ask) = (self.score()?, Ask { stretch: from..to, sections: sections(model, &timing), strips: true });
        let sounds = self.all_sounds()?;
        let heard = if start.is_none() && duration.is_none() {
            self.listened(&score, &sounds, &ask)?
        } else {
            Arc::new(listen_with(&score, &ask, &create_instrument, &sounds).map_err(failed)?)
        };
        if from > 0 && from >= heard.length {
            return Err(invalid("`start` is after the end of the song"));
        }
        let to = to.min(heard.length);
        let end = beat_at(&timing, model.end(), rate);
        let mut out = told(&heard.mix);
        out.insert("start".into(), json!(ticks_of(from, rate)));
        out.insert("duration".into(), json!(ticks_of(to - from, rate)));
        out.insert("tail".into(), json!(ticks_of(heard.length.saturating_sub(end), rate)));
        let silences = heard
            .mix
            .silences
            .iter()
            .map(|(first, last)| json!({ "start": ticks_of(from + *first as u64, rate), "duration": ticks_of((last - first) as u64, rate) }));
        out.insert("silences".into(), silences.collect());
        let parts = model.sections.iter().zip(&ask.sections).zip(&heard.sections).filter(|((_, place), _)| place.start < to && place.end > from);
        let parts = parts.filter(|((section, _), _)| asked(&section.id));
        let parts = parts.map(|((section, _), measures)| Value::Object(about(types::SECTION, &section.id, &section.name, measures)));
        out.insert("sections".into(), parts.collect());
        out.insert("tracks".into(), self.measured_tracks(&heard, &asked));
        Ok(Value::Object(out))
    }

    /// The tracks and sections `ids` names; `None` for all.
    fn asked_for(&self, params: &Value) -> Result<Option<Vec<ObjectId>>, String> {
        let Some(ids) = params.get("ids").filter(|ids| !ids.is_null()) else { return Ok(None) };
        let model = self.model();
        // With what is written before an id, or without it; before it is written what it is.
        let is = |given: &str, ty: &str, id: &ObjectId| given == id.as_str() || given == named(ty, id);
        let there = |given: &str| {
            let id = bare(given);
            let section = || model.sections.iter().any(|section| section.id == id) && is(given, types::SECTION, &id);
            (model.track(&id).is_some() && is(given, types::TRACK, &id) || section()).then_some(id)
        };
        let ids = ids.as_array().ok_or_else(|| invalid("`ids` is a list of the ids of tracks and sections"))?;
        let one = |id: &Value| id.as_str().and_then(there).ok_or_else(|| format!("not-found: `ids`: there is no track or section {id}"));
        ids.iter().map(one).collect::<Result<_, _>>().map(Some)
    }

    fn measured_tracks(&self, heard: &Listened, asked: &dyn Fn(&ObjectId) -> bool) -> Value {
        let model = self.model();
        // What plays into the master adds up to the song before the master.
        let direct = model.tracks.iter().zip(&heard.strips).filter(|(track, _)| track.kind != TrackKind::Master && track.output.is_none());
        let whole: f64 = direct.map(|(_, measures)| measures.energy).sum();
        let tracks = model.tracks.iter().zip(&heard.strips).enumerate().map(|(at, (track, measures))| {
            let mut out = about(types::TRACK, &track.id, &track.name, measures);
            if whole > 0.0 {
                out.insert("energyShare".into(), rounded(Some(measures.energy / whole), 2));
            }
            if let Some(voices) = heard.voices.iter().find(|voices| voices.strip == at) {
                out.insert("voices".into(), json!(voices.most));
                out.insert("voicesStolen".into(), json!(voices.stolen));
            }
            (track, Value::Object(out))
        });
        tracks.filter(|(track, _)| track.kind != TrackKind::Master && asked(&track.id)).map(|(_, out)| out).collect()
    }
}

/// A WAV export on its way: the whole song, or a file for each track that plays into the master.
pub(crate) struct WavJob {
    pub(crate) id: u64,
    depth: Depth,
    map: MusicMap,
    stems: bool,
    score: Score,
    sounds: Sounds,
    /// The files to be made: each a name, and the strip it is the stem of when it is one.
    waiting: VecDeque<(String, Option<usize>)>,
    running: Option<(String, Rendering)>,
    /// How many files there are, and how many are done.
    files: (usize, usize),
    /// The files that are done and not handed over.
    made: Vec<(String, Vec<u8>)>,
    lost: Lost,
}

/// What is heard in the song and is not in the files that are done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Lost {
    /// How many dB the song is louder than its file holds, in tenths rounded up; 0 when it is not.
    over: f64,
    /// Whether something sounds on where a file ends.
    cut: bool,
}

impl Lost {
    /// A sentence each.
    fn told(self, depth: Depth) -> Vec<String> {
        let over = (self.over > 0.0).then(|| {
            let bits = depth.bytes() * 8;
            format!("The song is {:.1} dB louder than a file of {bits} bits holds, and distorted where it is: take `bitDepth` 32, or turn the master down.", self.over)
        });
        over.into_iter().chain(self.cut.then(|| kition_music_check::TAIL_CUT.to_owned())).collect()
    }
}

/// Refuses files that would not fit before anything is rendered.
fn fits(files: usize, score: &Score, depth: Depth, file: u64, together: u64) -> Result<(), String> {
    let one = (score.length + TAIL * u64::from(score.sample_rate)) * 2 * depth.bytes();
    let all = one * files as u64;
    if one <= file && all <= together {
        return Ok(());
    }
    let size = |bytes: u64| format!("{:.1} GB", bytes as f64 / f64::from(1 << 30));
    let (what, is, most) = if one > file { ("a file of the song", one, file) } else { ("the files together", all, together) };
    Err(invalid(format!("{what} may be {}, and {} is the most: take a smaller `bitDepth`, or export a shorter song", size(is), size(most))))
}

impl WavJob {
    /// The export with the number `id` in steps, or one made at once (`None`).
    fn new(doc: &MusicDocument, id: Option<u64>, params: &Value) -> Result<WavJob, String> {
        let given = |key: &str| params.get(key).filter(|value| !value.is_null());
        let depth = match given("bitDepth").map(Value::as_u64) {
            None | Some(Some(24)) => Depth::Int24,
            Some(Some(16)) => Depth::Int16,
            Some(Some(32)) => Depth::Float32,
            Some(_) => return Err(invalid("`bitDepth` is one of 16, 24, 32")),
        };
        let stem = given("stems").map(|stems| stems.as_bool().ok_or_else(|| invalid("`stems` must be true or false"))).transpose()?;
        let model = doc.model();
        let score = doc.score()?;
        let waiting: VecDeque<(String, Option<usize>)> = if stem == Some(true) {
            let mut names = std::collections::BTreeMap::<String, usize>::new();
            let files = stems(&score).into_iter().map(|at| {
                let track = model.tracks.get(at).map_or("", |track| track.name.as_str());
                let name = file_name(&format!("{} - {}", model.name.trim(), track.trim()));
                // Tracks of one name are told apart by a number.
                let same = names.entry(name.to_lowercase()).or_default();
                *same += 1;
                (if *same > 1 { format!("{name} {same}") } else { name }, Some(at))
            });
            files.collect()
        } else {
            [(file_name(&model.name), None)].into()
        };
        if waiting.is_empty() {
            return Err(invalid("`stems`: no track of the song plays into the master"));
        }
        let sounds = doc.all_sounds()?;
        fits(waiting.len(), &score, depth, MOST.file, if id.is_some() { MOST.in_steps } else { MOST.held })?;
        let mut map = model.map.clone();
        let named = |section: &Section| MusicSection { name: section.name.clone(), start: section.start, duration: section.duration };
        map.sections = model.sections.iter().map(named).collect();
        Ok(WavJob {
            id: id.unwrap_or_default(),
            depth,
            map,
            stems: stem == Some(true),
            files: (waiting.len(), 0),
            score,
            sounds,
            waiting,
            running: None,
            made: Vec::new(),
            lost: Lost::default(),
        })
    }

    /// Renders the next piece; whether that was the last.
    fn step(&mut self) -> Result<bool, String> {
        if self.running.is_none() {
            let Some((name, strip)) = self.waiting.pop_front() else { return Ok(true) };
            let stem = strip.map(|strip| stem(&self.score, strip));
            let score = stem.as_ref().unwrap_or(&self.score);
            self.running = Some((name, Rendering::with_sounds(score, &create_instrument, &self.sounds).map_err(failed)?));
        }
        if self.running.as_mut().is_some_and(|(_, rendering)| rendering.step(PIECE))
            && let Some((name, rendering)) = self.running.take()
        {
            let over = 20.0 * rendering.sound.peak().log10();
            let is_over = self.depth != Depth::Float32 && over > 0.0;
            // A stem comes before the master that brings it down: it is not what anybody hears, and added to
            // the others it would not be the song.
            if self.stems && is_over {
                return Err(invalid(format!(
                    "{name:?} is {over:.1} dB louder than a file of {} bits holds: take `bitDepth` 32, or turn the track down and the master up",
                    self.depth.bytes() * 8
                )));
            }
            self.lost.over = if is_over { (f64::from(over) * 10.0).ceil() / 10.0 } else { 0.0 };
            self.lost.cut |= rendering.is_cut();
            self.made.push((format!("{name}.wav"), rendering.sound.into_wav(self.depth, &self.map)?));
            self.files.1 += 1;
        }
        Ok(self.running.is_none() && self.waiting.is_empty())
    }

    fn progress(&self) -> f64 {
        let part = self.running.as_ref().map_or(0.0, |(_, rendering)| rendering.progress());
        (self.files.1 as f64 + part) / self.files.0.max(1) as f64
    }
}

/// Files by their names, and what of the song is not in them, in words.
type Made = (Vec<(String, Vec<u8>)>, Vec<String>);

impl MusicDocument {
    /// The song's WAV files, rendered to the end.
    fn wav_files_and_lost(&self, params: &Value) -> Result<Made, String> {
        let mut job = WavJob::new(self, None, params)?;
        while !job.step()? {}
        Ok((job.made, job.lost.told(job.depth)))
    }

    pub(crate) fn wav_files(&self, params: &Value) -> Result<Vec<(String, Vec<u8>)>, String> {
        Ok(self.wav_files_and_lost(params)?.0)
    }

    /// `file.export` of WAV files: they are taken with `take_output`.
    pub(crate) fn export_wav(&mut self, params: &Value) -> Result<Value, String> {
        let (files, lost) = self.wav_files_and_lost(params)?;
        self.forget(AT_ONCE);
        let mut answer = json!({ "format": "wav", "outputs": self.hand_over(AT_ONCE, files) });
        if let Some(answer) = answer.as_object_mut().filter(|_| !lost.is_empty()) {
            answer.insert("warnings".into(), json!(lost));
        }
        Ok(answer)
    }

    /// Gives the files of an export out to be taken.
    fn hand_over(&mut self, by: usize, files: Vec<(String, Vec<u8>)>) -> Vec<OutputInfo> {
        let outputs: Vec<OutputInfo> = files.into_iter().map(|(name, bytes)| self.outputs.keep(bytes, &name, "audio/wav")).collect();
        if let Some(exported) = self.exported.get_mut(by) {
            exported.extend(outputs.iter().map(|output| output.id.clone()));
        }
        outputs
    }

    /// Lets go of what nobody took of an export.
    fn forget(&mut self, by: usize) {
        for id in self.exported.get_mut(by).map(std::mem::take).unwrap_or_default() {
            // Taken already is as good.
            let _ = self.outputs.take(&id, None);
        }
    }

    /// Starts an export to WAV files with `file.export`'s parameters, for [`Self::export_step`]. One
    /// that runs already is dropped.
    pub fn export_start(&mut self, params: &Value) -> Result<u64, String> {
        self.jobs += 1;
        self.job = Some(WavJob::new(self, Some(self.jobs), params)?);
        self.forget(IN_STEPS);
        Ok(self.jobs)
    }

    /// Renders the next second of an export: `{finished, progress, outputs, over, cut}`, the outputs being the
    /// file this step finished, if it did. Taken before the next step, no two files are held at a time. The
    /// song may change meanwhile; the export is of the one it started with. `over` is how many dB the song is
    /// louder than the file holds, or 0, and `cut` whether something sounds on where a file ends.
    pub fn export_step(&mut self, job: u64) -> Result<Value, String> {
        let running = self.job.as_mut().filter(|running| running.id == job).ok_or_else(|| format!("not-found: no export {job} is running"))?;
        let (finished, progress, files) = (running.step(), running.progress(), std::mem::take(&mut running.made));
        let Lost { over, cut } = running.lost;
        if finished != Ok(false) {
            self.job = None;
        }
        if finished.is_err() {
            self.forget(IN_STEPS);
        }
        Ok(json!({ "finished": finished?, "progress": progress, "outputs": self.hand_over(IN_STEPS, files), "over": over, "cut": cut }))
    }

    /// Stops an export and forgets what was not taken of it; whether it was running.
    pub fn export_cancel(&mut self, job: u64) -> bool {
        let stopped = self.job.take_if(|running| running.id == job).is_some();
        if stopped {
            self.forget(IN_STEPS);
        }
        stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the score could not tell before it was made ready to play is said in the same words.
    #[test]
    fn too_much_memory_is_told_in_words() {
        let told = failed(ScoreError::Mix(GraphError::TooMuchMemory(1 << 30)));
        assert!(told.starts_with("invalid-params: the effects of the song take more than 512 MB of memory"), "{told}");
    }

    /// A page writes the tracks of a five minute song, and refuses what its engine has no room for.
    #[test]
    fn a_page_takes_what_its_memory_holds() {
        let minutes = |minutes: u64| Score { sample_rate: 48_000, length: minutes * 60 * 48_000, parts: Vec::new(), mix: Default::default() };
        let page = |files: usize, length: u64, depth: Depth, together: u64| fits(files, &minutes(length), depth, PAGE.file, together);
        assert!(page(12, 5, Depth::Int24, PAGE.in_steps).is_ok());
        assert!(page(12, 5, Depth::Int24, PAGE.held).unwrap_err().contains("together"));
        assert!(page(25, 5, Depth::Int24, PAGE.in_steps).unwrap_err().contains("together"));
        assert!(page(1, 30, Depth::Int24, PAGE.held).is_ok());
        // Half an hour and what rings on, which makes it more than the most.
        assert!(page(1, 31, Depth::Int24, PAGE.held).unwrap_err().contains("bitDepth"));
        assert!(page(1, 31, Depth::Int16, PAGE.held).is_ok());
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;

    fn error(message: impl std::fmt::Display) -> JsError {
        JsError::new(&message.to_string())
    }

    #[wasm_bindgen(js_class = "MusicDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// Starts an export to WAV files; `params` is `file.export`'s as JSON. Answers the job's number.
        #[wasm_bindgen(js_name = exportStart)]
        pub fn export_start(&mut self, params: &str) -> Result<f64, JsError> {
            let params = serde_json::from_str(params).map_err(error)?;
            self.0.export_start(&params).map(|job| job as f64).map_err(error)
        }

        /// Renders the next second of an export: `{finished, progress, outputs, over, cut}` as JSON.
        #[wasm_bindgen(js_name = exportStep)]
        pub fn export_step(&mut self, job: f64) -> Result<String, JsError> {
            self.0.export_step(job as u64).map(|report| report.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = exportCancel)]
        pub fn export_cancel(&mut self, job: f64) -> bool {
            self.0.export_cancel(job as u64)
        }

        /// The tempos as the song is played: `[[beat, thousandths of a beat a minute]]` as JSON.
        #[wasm_bindgen(js_name = songTempos)]
        pub fn song_tempos(&self) -> String {
            self.0.song_tempos().to_string()
        }

        /// The notes of the patterns whose print is not the one in `known`, a JSON object by pattern id.
        #[wasm_bindgen(js_name = patternNotes)]
        pub fn pattern_notes(&self, known: &str) -> Result<String, JsError> {
            let known = serde_json::from_str(known).map_err(error)?;
            Ok(self.0.pattern_notes(&known).to_string())
        }

        /// The song for the player of the page's audio thread (`kition_media_music::Plan`).
        #[wasm_bindgen(js_name = playPlan)]
        pub fn play_plan(&self) -> Result<Vec<u8>, JsError> {
            self.0.play_plan().map_err(error)
        }

        /// What it waits for when the song is over and nothing is heard: `{rings, echo}` in samples, as JSON.
        #[wasm_bindgen(js_name = playTail)]
        pub fn play_tail(&self) -> Result<String, JsError> {
            Ok(self.0.play_tail().map_err(error)?.to_string())
        }
    }
}
