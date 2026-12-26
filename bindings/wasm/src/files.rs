//! What the document makes of the song, and takes into it: `file.properties`, `file.render`,
//! `file.export` and `file.import`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kition_kit::files::FileParam;
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_kit::kdm::{ObjectId, Origin};
use kition_media_music::midi::MidiSong;
use kition_music_kdm::SongModel;
use kition_music_kdm::types;
use kition_music_model::{Edit, midi, params::typed};
use kition_music_picture::{Arrangement, MAX_SIDE, Picture, roll, roll_at, view, view_at};
use serde_json::{Value, json};

use crate::{MusicDocument, object};

/// The formats a song is exported to (`kit.json` `exports`).
pub const EXPORTS: &[&str] = &["wav", "mid"];

/// The parameters that name files on disk.
pub const FILES: &[FileParam] =
    &[FileParam::read("file.import", "path", &["mid", "midi"]), FileParam::read("recording.add", "path", crate::recordings::SOUND_FILES)];

/// Commands that read their files through what the host lends, so an agent may run them headless.
pub const SANDBOXED: &[&str] = &["file.import", "recording.add"];

/// The largest MIDI file that is read.
const MAX_MIDI: u64 = 32 << 20;

/// How long the song is, in whole seconds.
pub fn seconds(model: &SongModel) -> i64 {
    let end = model.map.timing().and_then(|timing| timing.tick_at(model.end())).map_or(0, kition_kit::kdm::tick::Tick::ticks);
    (end + TICKS_PER_SECOND / 2) / TICKS_PER_SECOND
}

pub(crate) fn invalid(message: impl std::fmt::Display) -> String {
    format!("invalid-params: {message}")
}

/// A name without what a file system does not take in one.
pub(crate) fn file_name(name: &str) -> String {
    name.trim().chars().map(|letter| if letter.is_control() || "/\\:*?\"<>|".contains(letter) { '-' } else { letter }).collect()
}

/// A word as it is shown: `dFlat` is `D♭`, `harmonicMinor` is `harmonic minor`.
fn shown(tonic: &str, scale: &str) -> String {
    let (letter, sign) = tonic.split_at(1.min(tonic.len()));
    let sign = match sign {
        "Flat" => "♭",
        "Sharp" => "♯",
        _ => "",
    };
    let mut words = String::new();
    for letter in scale.chars() {
        if letter.is_uppercase() {
            words.push(' ');
        }
        words.extend(letter.to_lowercase());
    }
    format!("{}{sign} {words}", letter.to_uppercase())
}

impl MusicDocument {
    pub(crate) fn properties(&mut self, params: &Value, origin: &Origin) -> Result<Value, String> {
        if let Some(set) = params.get("set").filter(|set| !set.is_null()) {
            let set = set.as_object().ok_or_else(|| invalid("`set` is { name }"))?;
            if let Some(other) = set.keys().find(|key| *key != "name") {
                return Err(invalid(format!("`set.{other}` is not a property of a song: `set` is {{ name }}")));
            }
            self.edit("song.rename", &json!({ "name": set.get("name") }), origin)?;
        }
        let model = self.model();
        let seconds = seconds(model);
        let bpm = |milli: u32| f64::from(milli) / 1_000.0;
        let (slow, fast) = model.map.tempos.iter().fold((u32::MAX, 0), |(low, high), tempo| (low.min(tempo.milli_bpm), high.max(tempo.milli_bpm)));
        let mut facts = vec![("Name", model.name.clone())];
        if let Some((tonic, scale)) = model.tonic.as_deref().zip(model.scale.as_deref()) {
            facts.push(("Key", shown(tonic, scale)));
        }
        facts.push(("Tempo", if slow == fast { format!("{} bpm", bpm(fast)) } else { format!("{} to {} bpm", bpm(slow), bpm(fast)) }));
        facts.push(("Length", format!("{}:{:02}", seconds / 60, seconds % 60)));
        facts.push(("Tracks", model.tracks.len().to_string()));
        facts.push(("Patterns", model.patterns().len().to_string()));
        facts.push(("Notes", model.patterns().iter().map(|pattern| pattern.notes.len()).sum::<usize>().to_string()));
        if !model.recordings.is_empty() {
            facts.push(("Recordings", model.recordings.len().to_string()));
        }
        let facts: Vec<Value> = facts.into_iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "facts": facts, "metadata": { "name": model.name } }))
    }

    pub(crate) fn render_view(&self, params: &Value) -> Result<Value, String> {
        let model = self.model();
        let target = match params.get("target") {
            None | Some(Value::Null) => None,
            Some(Value::Object(target)) => {
                if let Some(other) = target.keys().find(|key| *key != "objectId") {
                    return Err(invalid(format!(
                        "`target.{other}` is not known here: `target` is {{ objectId }}, a section, a track, a pattern or a clip"
                    )));
                }
                target
                    .get("objectId")
                    .filter(|id| !id.is_null())
                    .map(|id| id.as_str().ok_or_else(|| invalid("`target.objectId` must be an id, a string")))
                    .transpose()?
            }
            Some(_) => return Err(invalid("`target` is { objectId }")),
        };
        let scale = match params.get("scale").filter(|scale| !scale.is_null()) {
            None => 1.0,
            Some(value) => value
                .as_f64()
                .filter(|scale| *scale > 0.0 && *scale <= 2.0)
                .ok_or_else(|| invalid(format!("`scale` is {value}: it is a number above 0, at most 2")))?,
        };
        let most = match params.get("maxSize").filter(|most| !most.is_null()) {
            None => u32::MAX,
            Some(value) => value
                .as_u64()
                .filter(|most| (16..=4_096).contains(most))
                .map(|most| most as u32)
                .ok_or_else(|| invalid(format!("`maxSize` is {value}: it is a whole number from 16 to 4096")))?,
        };
        // Above its own size a picture is drawn again with finer pixels, not enlarged.
        let answer = |own: &Picture, finer: &dyn Fn(u32) -> Picture, start: i64, duration: i64, tracks: Vec<Value>| -> Result<Value, String> {
            let longest = own.width.max(own.height);
            let side = ((f64::from(longest) * scale).round() as u32).min(most).min(MAX_SIDE as u32);
            let (png, width, height) = if side > longest { finer(side).png(side) } else { own.png(side) }?;
            Ok(json!({
                "png": STANDARD.encode(png), "mimeType": "image/png", "width": width, "height": height,
                "scale": f64::from(width.max(height)) / f64::from(longest), "start": start, "duration": duration, "tracks": tracks,
            }))
        };
        let drawn = |own: &Arrangement, only: Option<&ObjectId>| {
            let finer = |side: u32| view_at(model, own.start, own.start + own.duration, only, side).picture;
            answer(&own.picture, &finer, own.start, own.duration, own.tracks.iter().map(|id| typed(types::TRACK, id)).collect())
        };
        let Some(target) = target else { return drawn(&self.picture(), None) };
        let id = object(target);
        if let Some(pattern) = model.pattern(&id) {
            return answer(&roll(model, pattern), &|side| roll_at(model, pattern, side), 0, pattern.duration.units(), Vec::new());
        }
        if let Some(section) = model.section(&id) {
            return drawn(&view(model, section.start.units(), section.start.units() + section.duration.units(), None), None);
        }
        let clip = model.tracks.iter().find_map(|track| Some((&track.id, track.clips.iter().find(|clip| clip.id == id)?)));
        if let Some((track, clip)) = clip {
            return drawn(&view(model, clip.start.units(), clip.start.units() + clip.duration.units(), Some(track)), Some(track));
        }
        match model.track(&id).map(|track| track.kind) {
            Some(kind) if kind.has_clips() => {
                let whole = self.picture();
                drawn(&view(model, whole.start, whole.start + whole.duration, Some(&id)), Some(&id))
            }
            Some(_) => Err(invalid(format!("`target.objectId`: {target} plays no clips; draw an audio or an instrument track"))),
            None => Err(format!("not-found: `target.objectId`: there is no section, track, pattern or clip {target}")),
        }
    }

    /// The song as one file. The sound of the whole song, with the parameters `file.export` takes.
    pub(crate) fn export_bytes(&self, format: &str, params: &Value) -> Result<Vec<u8>, String> {
        match format {
            "wav" => match <[_; 1]>::try_from(self.wav_files(params)?) {
                Ok([(_, bytes)]) => Ok(bytes),
                Err(_) => Err(invalid("`stems` makes several files: run file.export")),
            },
            "mid" => Ok(midi::export(self.model())?.write()),
            _ => Err(invalid(format!("`format` is one of {}, not {format:?}", EXPORTS.join(", ")))),
        }
    }

    pub(crate) fn export_file(&mut self, params: &Value) -> Result<Value, String> {
        let format = params.get("format").and_then(Value::as_str).ok_or_else(|| invalid(format!("`format` is required: {}", EXPORTS.join(", "))))?;
        if format == "wav" {
            return self.export_wav(params);
        }
        if let Some(other) = ["bitDepth", "stems"].into_iter().find(|key| params.get(key).is_some_and(|value| !value.is_null())) {
            return Err(invalid(format!("`{other}` is for wav files, not for {format}")));
        }
        let bytes = self.export_bytes(format, params)?;
        let name = file_name(&self.model().name);
        let mut answer = json!({ "format": format, "mime": "audio/midi", "extension": format, "name": format!("{name}.{format}"), "base64": STANDARD.encode(bytes) });
        let left_out = self.heard_recordings();
        if let Some(answer) = answer.as_object_mut().filter(|_| !left_out.is_empty()) {
            let tracks = left_out.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ");
            let warning = format!("A MIDI file holds notes only: the recordings of these tracks are not in it: {tracks}.");
            answer.insert("warnings".into(), json!([warning]));
        }
        Ok(answer)
    }

    pub(crate) fn import_file(&mut self, params: &Value, origin: &Origin) -> Result<Value, String> {
        let given = |key: &str| params.get(key).filter(|value| !value.is_null());
        let text = |key: &str| given(key).map(|value| value.as_str().ok_or_else(|| invalid(format!("`{key}` must be a string")))).transpose();
        let tempos = given("tempos").map(|value| value.as_bool().ok_or_else(|| invalid("`tempos` must be true or false"))).transpose()?;
        let bytes = match (text("path")?, text("base64")?) {
            (Some(path), None) => {
                if kition_kit::host::size(path)? > MAX_MIDI {
                    return Err(invalid("`path`: the file is larger than 32 MB, which no MIDI file of a song is"));
                }
                kition_kit::host::read(path)?
            }
            (None, Some(bytes)) => STANDARD.decode(bytes).map_err(|error| invalid(format!("`base64` is not base64: {error}")))?,
            _ => return Err(invalid("give the MIDI file as `path` or as `base64`")),
        };
        let song = MidiSong::read(&bytes).map_err(|error| format!("unsupported-format: {error}"))?;
        let (answer, damage) = self.session.execute(origin, |model, tx| midi::import(&mut Edit { model, tx }, &song, tempos))?;
        self.changed(&damage);
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use kition_kit::KitDocument;

    use super::*;

    #[test]
    fn every_file_parameter_is_declared() -> Result<(), String> {
        let problems = kition_kit::files::check(&MusicDocument::create("Song.kmusic", 1, 1)?.commands(), FILES, &[]);
        assert!(problems.is_empty(), "{problems:#?}");
        Ok(())
    }

    #[test]
    fn a_key_is_shown_as_people_write_it() {
        assert_eq!(shown("dFlat", "harmonicMinor"), "D♭ harmonic minor");
        assert_eq!(shown("a", "major"), "A major");
    }
}
