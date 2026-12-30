//! A song as what is played: every time a sample, every track a strip of a mixer.
//!
//! The score has nothing of the song's beats, bars, swing or repeated clips left in it: they are
//! worked out here, so what plays the score is the same for a song and for any other timeline.

use std::cell::Cell;
use std::collections::BTreeMap;

use kition_kit::kdm::ObjectId;
use kition_kit::kdm::music_map::Timing;
use kition_kit::kdm::tick::{MAX_TICKS, TICKS_PER_SECOND};
use kition_kit::session::KitError;
use kition_media_audio_dsp::ParamSpec;
use kition_media_music::mixer::{Curve, Graph, Insert, Key as Point, Lane, MAX_MEMORY, Mixer, SILENCE_DB, Send, Strip};
use kition_media_music::{MAX_HELD, Part, PartNote, Score, Take};
use kition_music_kdm::{Automation, BEATS_PER_QUARTER, Beat, Clip, Key, Recording, SongModel, Track, TrackKind};
use serde_json::{Value, json};

use crate::params::{Result, invalid};
use crate::play::{check_all_played, continues, heard_at_all, played};
use crate::sounds::{Family, Sound, find};
use crate::timeline::{clock, tempo_steps, value_at};

/// Between two clips of different levels the level moves this long before the second one starts, about
/// five thousandths of a second, so what still sounds of the first does not click.
const MOVE: i64 = BEATS_PER_QUARTER / 96;

/// Which strip each track is, and where it plays to: a track that is not there is the master.
struct Places<'a>(BTreeMap<&'a ObjectId, usize>);

impl<'a> Places<'a> {
    fn new(model: &'a SongModel) -> Places<'a> {
        Places(model.tracks.iter().enumerate().map(|(at, track)| (&track.id, at)).collect())
    }

    fn of(&self, id: Option<&ObjectId>) -> Option<usize> {
        id.and_then(|id| self.0.get(id)).copied()
    }
}

/// The way of the sound through the tracks: outputs, sends and which are solo, at no level.
pub(crate) fn routes(model: &SongModel) -> Graph {
    let places = Places::new(model);
    let strips = model.tracks.iter().map(|track| Strip {
        solo: track.solo,
        output: places.of(track.output.as_ref()),
        sends: track
            .sends
            .iter()
            .filter_map(|send| Some(Send { to: places.of(send.submix.as_ref())?, pre_fader: send.pre_fader, ..Send::default() }))
            .collect(),
        ..Strip::default()
    });
    Graph { strips: strips.collect(), master: places.of(model.master().map(|master| &master.id)).unwrap_or_default() }
}

/// Which of the strips can be got to from those of `from`, where `next` says of each what comes after it.
pub(crate) fn reached(from: Vec<usize>, next: &[Vec<usize>]) -> Vec<bool> {
    let (mut reached, mut waiting) = (vec![false; next.len()], from);
    while let Some(at) = waiting.pop() {
        if let Some(is_new) = reached.get_mut(at).filter(|reached| !**reached) {
            *is_new = true;
            waiting.extend(next.get(at).into_iter().flatten());
        }
    }
    reached
}

/// The ways out of each track that are open, by the strip each goes to and whether it is taken before the
/// fader, and which strip is the master. They are those the mix opens, which says of a strip whether its output is
/// open (`Graph::heard`) and nothing of its sends: when some are solo, all ways out of those and of what they feed,
/// and of the others those that lead to one that is solo.
pub(crate) fn open_ways(model: &SongModel) -> (Vec<Vec<(usize, bool)>>, usize) {
    let Graph { strips, master } = routes(model);
    let ways = strips.iter().enumerate().map(|(at, strip)| {
        let output = (at != master).then(|| (strip.output.unwrap_or(master), false));
        output.into_iter().chain(strip.sends.iter().map(|send| (send.to, send.pre_fader))).collect()
    });
    let mut ways: Vec<Vec<(usize, bool)>> = ways.collect();
    let solo: Vec<usize> = strips.iter().enumerate().filter(|(at, strip)| strip.solo && *at != master).map(|(at, _)| at).collect();
    if solo.is_empty() {
        return (ways, master);
    }
    let feeds: Vec<Vec<usize>> = ways.iter().map(|ways| ways.iter().map(|(to, _)| *to).collect()).collect();
    let mut fed_by = vec![Vec::new(); feeds.len()];
    for (from, feeds) in feeds.iter().enumerate() {
        for to in feeds {
            fed_by.get_mut(*to).into_iter().for_each(|fed_by| fed_by.push(from));
        }
    }
    let (fed, feeding) = (reached(solo.clone(), &feeds), reached(solo, &fed_by));
    for (ways, _) in ways.iter_mut().zip(fed).filter(|(_, is_fed)| !is_fed) {
        ways.retain(|(to, _)| feeding.get(*to) == Some(&true));
    }
    (ways, master)
}

/// What is still to come of a song after its end that a silence there does not tell, in samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tail {
    /// Up to where a sampler is at a recording it plays to its end, heard just then or not; 0 for none.
    pub rings: u64,
    /// The longest silence the delays leave between a sound and what is still to come of it.
    pub echo: u64,
}

/// A parameter of an instrument over a song.
struct Course {
    lane: Lane,
    spec: &'static ParamSpec,
    /// No less than the least and no more than the most it is on the way to each key and from there on.
    later: Vec<(f32, f32)>,
}

impl Course {
    fn of(part: &Part, sound: &Sound, id: &str) -> Option<Course> {
        let spec = sound.param(id)?;
        let lane = part.params.iter().find(|(own, _)| own == id).map_or_else(|| Lane::fixed(spec.default), |(_, lane)| lane.clone());
        let mut before: Option<&Point> = None;
        let ways = lane.keys.iter().map(|key| {
            let from = before.replace(key);
            // A curve may go beyond the keys it is between, up to its handles.
            let handles = match from.map(|from| (from.value, from.curve)) {
                Some((from, Curve::Bezier([_, first, _, second]))) => [first, second].map(|part| from + (key.value - from) * part),
                _ => [key.value; 2],
            };
            let [least, most] = [f32::min, f32::max].map(|which| spec.sanitize(handles.into_iter().fold(key.value, which)));
            (least, most)
        });
        let mut later: Vec<(f32, f32)> = ways.collect();
        let (mut least, mut most) = (f32::INFINITY, f32::NEG_INFINITY);
        for way in later.iter_mut().rev() {
            (least, most) = (least.min(way.0), most.max(way.1));
            *way = (least, most);
        }
        Some(Course { lane, spec, later })
    }

    /// What it is at `sample`, as it is played: within its limits.
    fn at(&self, sample: u64) -> f32 {
        self.spec.sanitize(self.lane.at(sample))
    }

    /// The least and the most it is from `sample` on.
    fn after(&self, sample: u64) -> (f32, f32) {
        let now = self.at(sample);
        let next = self.lane.keys.partition_point(|key| key.at <= sample);
        self.later.get(next).map_or((now, now), |(least, most)| (least.min(now), most.max(now)))
    }
}

/// What a player waits for when the song is over, as an export does. `score` is that of the song. `rings` is no less
/// than what the samplers play, and may be more: a note counts as slow as a `root` or `tune` that moves gets after it
/// started, and to its end though it is cut off for want of voices or faded out before.
#[must_use]
pub fn tail(model: &SongModel, score: &Score) -> Tail {
    let heard = heard_at_all(model);
    let mut rings = 0;
    for part in &score.parts {
        let track = model.tracks.get(part.strip).filter(|track| heard.get(&track.id) == Some(&true));
        let Some(instrument) = track.and_then(|track| track.instrument.as_ref()) else { continue };
        let Some(recording) = instrument.recording.as_ref().and_then(|id| model.recording(id)) else { continue };
        let Some(sound) = find(Family::Instrument, &instrument.kind) else { continue };
        let courses = ["root", "tune", "start", "oneShot"].map(|id| Course::of(part, &sound, id));
        let [Some(root), Some(tune), Some(start), Some(one_shot)] = courses else { continue };
        let rate = f64::from(score.sample_rate);
        let frames = recording.duration.ticks() as f64 / TICKS_PER_SECOND as f64 * rate;
        for note in &part.notes {
            // As a note is played: these two stay as they are when it starts, and its pitch goes along with the others.
            let left = frames - (f64::from(start.at(note.start)) * 0.001 * rate).round();
            if one_shot.at(note.start) < 0.5 || left <= 0.0 {
                continue;
            }
            let slowest = f64::from(note.pitch - root.after(note.start).1 + tune.after(note.start).0);
            rings = rings.max(note.start + (left * (-slowest / 12.0).exp2()).ceil() as u64);
        }
    }
    // Only what leaves such a silence is made, not all the effects of the song.
    let mut mix = score.mix.clone();
    for strip in &mut mix.strips {
        strip.inserts.retain(|insert| insert.enabled && insert.effect == "delay");
    }
    let sources = mix.strips.iter().map(|_| None).collect();
    let echo = Mixer::new(&mix, sources, score.sample_rate as f32).map_or(0, |mut mixer| {
        mixer.seek(score.length);
        mixer.echo()
    });
    Tail { rings, echo }
}

/// The refusal of a song whose effects take more memory than there is for a mix.
#[must_use]
pub fn too_many_effects() -> KitError {
    let most = MAX_MEMORY >> 20;
    invalid(format!(
        "the effects of the song take more than {most} MB of memory: take some out or switch some off, or send several tracks to one effect on a submix"
    ))
}

/// Whether more notes are held at one sample than there is room for, as what plays them counts: one that
/// ends where another starts is over by then.
fn holds_too_many(notes: &[PartNote]) -> bool {
    if notes.len() <= MAX_HELD {
        return false;
    }
    let mut starts: Vec<u64> = notes.iter().map(|note| note.start).collect();
    let mut ends: Vec<u64> = notes.iter().map(|note| note.end).collect();
    starts.sort_unstable();
    ends.sort_unstable();
    // When one starts after `MAX_HELD` others, as many of them as came before those must be over.
    starts.iter().skip(MAX_HELD).zip(&ends).any(|(start, end)| end > start)
}

/// The song at `sample_rate` samples a second. An instrument or an effect of a kind there is not is
/// left out, as is a track that plays into one that is not there; `music_check` tells of them. A song
/// that takes more than what plays it has room for is refused here, in words for the person.
pub fn score(model: &SongModel, sample_rate: u32) -> Result<Score> {
    let time =
        Time { timing: model.map.timing().map_err(invalid)?, steps: tempo_steps(&model.map), rate: i128::from(sample_rate), points: Cell::new(0) };
    if time.timing.tick_at(model.end()).is_err() {
        return Err(invalid("the song lasts longer than 9.8 hours, the most there is a time for"));
    }
    let mut mix = routes(model);
    let mut parts = Vec::new();
    let mut count = 0;
    for (at, (track, strip)) in model.tracks.iter().zip(&mut mix.strips).enumerate() {
        fill(model, &time, track, strip);
        if track.kind == TrackKind::Audio {
            let takes = takes(model, &time, track);
            parts.push(Part {
                strip: at,
                instrument: String::new(),
                params: Vec::new(),
                gain: gain(model, &time, track),
                notes: Vec::new(),
                takes,
                sound: None,
            });
            continue;
        }
        let Some((instrument, sound)) =
            track.instrument.as_ref().and_then(|instrument| Some((instrument, find(Family::Instrument, &instrument.kind)?)))
        else {
            continue;
        };
        let notes = notes(model, &time, track)?;
        count += notes.len();
        check_all_played(count)?;
        if holds_too_many(&notes) {
            return Err(invalid(format!(
                "the track {:?} holds more than {MAX_HELD} notes at once: shorten them, or give some of them to another track",
                track.name
            )));
        }
        parts.push(Part {
            strip: at,
            instrument: instrument.kind.clone(),
            params: time.params(&sound, &instrument.params, &instrument.automations),
            gain: gain(model, &time, track),
            notes,
            takes: Vec::new(),
            sound: if is_recorded(&instrument.kind) {
                Some(instrument_key(&instrument.kind, sample_rate))
            } else {
                instrument.recording.as_ref().and_then(|id| model.recording(id)).map(|recording| sound_key(recording, sample_rate))
            },
        });
    }
    if time.points.get() > MAX_POINTS {
        return Err(invalid(format!(
            "the automations of the song take more than {MAX_POINTS} points to play, one for each step of a tempo ramp they go across: shorten the ramps, or take some automations out"
        )));
    }
    if mix.memory(sample_rate as f32) > MAX_MEMORY {
        return Err(too_many_effects());
    }
    Ok(Score { sample_rate, length: time.sample(model.end().units()), parts, mix })
}

/// The levels, the effects and the sends of a track.
fn fill(model: &SongModel, time: &Time, track: &Track, strip: &mut Strip) {
    let lost = |id: &Option<ObjectId>| id.as_ref().is_some_and(|id| model.track(id).is_none());
    strip.volume_db = time.own(track.volume, "volume", &track.automations);
    strip.pan = time.own(track.pan, "pan", &track.automations);
    strip.muted = Lane::fixed(f32::from(track.muted || lost(&track.output)));
    strip.inserts = track
        .effects
        .iter()
        .filter_map(|effect| {
            let sound = find(Family::Effect, &effect.kind)?;
            // `mix` is how much of the effect is heard. A parameter some effects have by that name stays as set.
            let (share, own): (Vec<_>, Vec<_>) = effect.automations.iter().cloned().partition(|automation| automation.param == "mix");
            Some(Insert {
                effect: effect.kind.clone(),
                params: time.params(&sound, &effect.params, &own),
                enabled: effect.enabled,
                mix: time.own(effect.mix, "mix", &share),
            })
        })
        .collect();
    let there = track.sends.iter().filter(|send| send.submix.is_some() && !lost(&send.submix));
    for (send, to) in there.zip(&mut strip.sends) {
        to.level_db = time.own(send.level, "level", &send.automations);
        to.pre_fader = send.pre_fader;
    }
}

fn notes(model: &SongModel, time: &Time, track: &Track) -> Result<Vec<PartNote>> {
    let mut out = Vec::new();
    for note in played(model, track)? {
        let Some(clip) = track.clips.get(note.clip) else { continue };
        let Some(own) = clip.pattern.as_ref().and_then(|id| model.pattern(id)).and_then(|pattern| pattern.notes.get(note.note)) else { continue };
        let start = time.sample(note.start);
        out.push(PartNote {
            key: key(&clip.id, &own.id, note.pass),
            start,
            end: time.sample(note.end).max(start + 1),
            pitch: f32::from(note.pitch),
            velocity: note.velocity as f32,
        });
    }
    Ok(out)
}

/// The recordings a track plays, each at its own speed: a tempo says when it starts and is cut, not how
/// fast it goes. Two clips that a split made sound as the one did: both are of a recording that starts
/// at the same sample.
fn takes(model: &SongModel, time: &Time, track: &Track) -> Vec<Take> {
    let clips = track.clips.iter().filter(|clip| !clip.muted);
    let take = |clip: &Clip| {
        let recording = clip.recording.as_ref().and_then(|id| model.recording(id))?;
        let (from, to) = (clip.start.units(), clip.start.units() + clip.duration.units());
        let start = time.sample(from);
        Some(Take {
            key: key(&clip.id, &recording.id, 0),
            sound: sound_key(recording, time.rate as u32),
            start,
            end: time.sample(to).max(start + 1),
            from: start as i64 - time.place(from - clip.source_in.units()),
        })
    };
    let mut takes: Vec<Take> = clips.filter_map(take).collect();
    takes.sort_by_key(|take| (take.start, take.key));
    takes
}

fn print(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// What a note's chance is drawn from: which note of which clip it is, and how often it was played
/// before, so it sounds the same after any other note is added or taken away, and after its clip is split.
/// FNV-1a.
fn key(clip: &ObjectId, note: &ObjectId, pass: usize) -> u64 {
    print(clip.as_str().bytes().chain([0]).chain(note.as_str().bytes()).chain([0]).chain((pass as u64).to_le_bytes()))
}

/// The sound of a recording's audio file at a sample rate, as a score names it: the same after any
/// edit, and another at another rate. Of two recordings that say different lengths of one file, at most one
/// is right, so they are not the same sound.
#[must_use]
pub fn sound_key(recording: &Recording, sample_rate: u32) -> u64 {
    let long = recording.duration.ticks().to_le_bytes();
    print(recording.asset.asset.bytes().chain([0]).chain(sample_rate.to_le_bytes()).chain(long))
}

/// Whether an instrument plays recordings of its own, which the kit has and a song does not name.
#[must_use]
pub fn is_recorded(kind: &str) -> bool {
    find(Family::Instrument, kind).and_then(|sound| sound.instrument).is_some_and(|info| info.recorded)
}

/// The recordings of such an instrument at a sample rate, as a score names them.
#[must_use]
pub fn instrument_key(kind: &str, sample_rate: u32) -> u64 {
    print(b"instrument".iter().copied().chain([0]).chain(kind.bytes()).chain([0]).chain(sample_rate.to_le_bytes()))
}

fn level(clip: &Clip) -> f64 {
    if clip.gain <= f64::from(SILENCE_DB) { 0.0 } else { 10f64.powf(clip.gain / 20.0) }
}

/// A part of a track at one level: a clip, or clips that continue each other at the same one. A fade that
/// is longer than its clip goes on in the next that continues it, until that has one of its own, so it may
/// begin before the part and end after it.
#[derive(Clone, Copy)]
struct Stretch {
    start: i64,
    end: i64,
    level: f64,
    /// Whether it goes on with what the one before it plays.
    is_continued: bool,
    /// From where on it comes in, and how long that takes.
    rise: Option<(i64, i64)>,
    /// Until where it goes out, and how long that takes.
    fall: Option<(i64, i64)>,
}

impl Stretch {
    fn at(&self, beat: i64) -> f64 {
        let part = |(into, fade): (i64, i64)| (into as f64 / fade as f64).clamp(0.0, 1.0);
        let up = self.rise.map_or(1.0, |(from, fade)| part((beat - from, fade)));
        let down = self.fall.map_or(1.0, |(to, fade)| part((to - beat, fade)));
        self.level * up.min(down)
    }

    /// Where between its ends the level bends: where it has come in and starts to go out, or where the one
    /// meets the other when both are under way.
    fn bends(&self) -> Vec<i64> {
        let (up, down) = (self.rise.map(|(from, fade)| from + fade), self.fall.map(|(to, fade)| to - fade));
        let mut bends: Vec<i64> = match (self.rise, self.fall) {
            (Some((from, rising)), Some((to, falling))) if up > down => {
                let whole = i128::from(from) * i128::from(falling) + i128::from(to) * i128::from(rising);
                i64::try_from(whole / i128::from(rising + falling)).into_iter().collect()
            }
            _ => up.into_iter().chain(down).collect(),
        };
        bends.retain(|beat| (self.start + 1..self.end).contains(beat));
        bends.sort_unstable();
        bends.dedup();
        bends
    }
}

/// The parts of a track, in order.
fn stretches(model: &SongModel, clips: &[&Clip]) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = Vec::new();
    let mut before: Option<&Clip> = None;
    for clip in clips.iter().copied() {
        let (start, end) = (clip.start.units(), clip.start.units() + clip.duration.units());
        let level = level(clip);
        let fade = |at: i64, fade: Beat| (fade > Beat::ZERO).then_some((at, fade.units()));
        let (rise, fall) = (fade(start, clip.fade_in), fade(end, clip.fade_out));
        let is_continued = before.is_some_and(|before| continues(model, before, clip));
        before = Some(clip);
        match out.last_mut() {
            Some(last) if is_continued && last.level == level && last.fall.is_none() && rise.is_none() => {
                last.end = end;
                last.fall = fall;
            }
            _ => out.push(Stretch { start, end, level, is_continued, rise, fall }),
        }
    }
    // Fades that go on in the next part, and those that began in the one before.
    let mut under_way = None;
    for stretch in &mut out {
        let own = under_way.filter(|(from, fade)| stretch.is_continued && from + fade > stretch.start);
        stretch.rise = stretch.rise.or(own);
        under_way = stretch.rise;
    }
    let mut next: Option<Stretch> = None;
    for stretch in out.iter_mut().rev() {
        let own = next.filter(|next| next.is_continued).and_then(|next| next.fall).filter(|(to, fade)| to - fade < stretch.end);
        stretch.fall = stretch.fall.or(own);
        next = Some(*stretch);
    }
    out
}

/// The level of a track's clips and their fades over the song; `None` when all play as they are. After
/// a clip its last level stays until the next one, for what still sounds of it.
fn gain(model: &SongModel, time: &Time, track: &Track) -> Option<Lane> {
    let mut clips: Vec<&Clip> = track.clips.iter().filter(|clip| !clip.muted).collect();
    if clips.iter().all(|clip| clip.gain == 0.0 && clip.fade_in == Beat::ZERO && clip.fade_out == Beat::ZERO) {
        return None;
    }
    clips.sort_by_key(|clip| clip.start);
    let mut keys: Vec<Key> = Vec::new();
    let mut put = |time: i64, value: f64, holds: bool| {
        // Where a clip starts as another ends, the later says.
        while keys.last().is_some_and(|key| key.time.units() >= time) {
            keys.pop();
        }
        keys.push(Key { time: Beat::new(time).unwrap_or_default(), value, easing: holds.then(|| json!("hold")) });
    };
    let mut before: Option<Stretch> = None;
    for stretch in stretches(model, &clips) {
        let first = stretch.at(stretch.start);
        if let Some(earlier) = before.filter(|earlier| earlier.at(earlier.end) != first) {
            let moves = stretch.start - MOVE;
            if earlier.end < moves {
                put(moves, earlier.at(earlier.end), false);
            } else if earlier.start < moves {
                // It ends as this one starts: its own level holds until just before.
                put(moves, earlier.at(moves), false);
            }
        }
        put(stretch.start, first, false);
        stretch.bends().into_iter().for_each(|beat| put(beat, stretch.at(beat), false));
        put(stretch.end, stretch.at(stretch.end), true);
        before = Some(stretch);
    }
    Some(time.lane(1.0, &keys))
}

/// Beats as samples.
struct Time {
    timing: Timing,
    /// Where the tempo changes, a ramp step by step.
    steps: Vec<(i64, u32)>,
    rate: i128,
    /// How many points the lanes made so far have.
    points: Cell<usize>,
}

/// The most points of all the lanes of a song. One that is over it is refused, and none are made beyond it: every
/// automation across a long tempo ramp has a point for each of its steps.
const MAX_POINTS: usize = 2_000_000;

/// A curve that a tempo change cuts has a point this often, and one where the tempo changes between two of them.
const SIXTEENTH: i64 = BEATS_PER_QUARTER / 4;

impl Time {
    /// Counts so many points more; whether there is room for them.
    fn has_room(&self, more: usize) -> bool {
        self.points.set(self.points.get().saturating_add(more));
        self.points.get() <= MAX_POINTS
    }

    /// The sample nearest to when a beat sounds. A key may lie after all there is a time for, though the
    /// song may not: it is at the last there is, not at the start.
    fn sample(&self, beat: i64) -> u64 {
        let tick = Beat::new(beat.max(0)).ok().and_then(|beat| self.timing.tick_at(beat).ok());
        let ticks = i128::from(tick.map_or(MAX_TICKS, |tick| tick.ticks()));
        let second = i128::from(TICKS_PER_SECOND);
        u64::try_from((ticks * self.rate + second / 2) / second).unwrap_or_default()
    }

    /// The sample nearest to when a beat sounds that may lie before the start of the song.
    fn place(&self, beat: i64) -> i64 {
        if beat >= 0 {
            return i64::try_from(self.sample(beat)).unwrap_or(i64::MAX);
        }
        let ticks = i128::from(clock(&self.timing, beat).unwrap_or_default());
        let second = i128::from(TICKS_PER_SECOND);
        i64::try_from((ticks * self.rate + second / 2).div_euclid(second)).unwrap_or_default()
    }

    /// A value of the song's own, or its automation.
    fn own(&self, value: f64, param: &str, automations: &[Automation]) -> Lane {
        self.lane(value, automations.iter().find(|automation| automation.param == param).map_or(&[], |automation| &automation.keys))
    }

    /// The parameters of a sound that are set or move; the others keep the sound's own values.
    fn params(&self, sound: &Sound, set: &BTreeMap<String, f64>, automations: &[Automation]) -> Vec<(String, Lane)> {
        let given = sound.params.iter().filter(|param| set.contains_key(param.id) || automations.iter().any(|own| own.param == param.id));
        given
            .map(|param| (param.id.to_owned(), self.own(set.get(param.id).copied().unwrap_or(f64::from(param.default)), param.id, automations)))
            .collect()
    }

    /// An automation over samples. A line over beats bends where the tempo changes, so it gets a point
    /// at each change; a curve that a change cuts is drawn by one every 16th note as well. Where the two meet is one.
    fn lane(&self, value: f64, keys: &[Key]) -> Lane {
        if !self.has_room(keys.len()) {
            return Lane::fixed(value as f32);
        }
        let mut points = Vec::with_capacity(keys.len());
        for (at, key) in keys.iter().enumerate() {
            let start = key.time.units();
            let mut put = |beat: i64, value: f64, curve: Curve| points.push(Point { at: self.sample(beat), value: value as f32, curve });
            let Some(next) = keys.get(at + 1) else {
                put(start, key.value, Curve::Hold);
                continue;
            };
            if key.easing.as_ref().is_some_and(|easing| easing == "hold") || key.value == next.value && key.easing.is_none() {
                put(start, key.value, Curve::Hold);
                continue;
            }
            let end = next.time.units();
            let bezier = key.easing.as_ref().and_then(curve);
            let from = self.steps.partition_point(|(step, _)| *step <= start);
            let to = self.steps.partition_point(|(step, _)| *step < end);
            let changes = self.steps.get(from..to).unwrap_or_default();
            if changes.is_empty() {
                put(start, key.value, bezier.map_or(Curve::Line, Curve::Bezier));
                continue;
            }
            let is_drawn = |beat: i64| bezier.is_some() && (beat - start) % SIXTEENTH == 0;
            let drawn = || bezier.iter().flat_map(|_| (start..end).step_by(SIXTEENTH as usize).skip(1));
            let others = || changes.iter().map(|(step, _)| *step).filter(|step| !is_drawn(*step));
            if !self.has_room(drawn().count() + others().count()) {
                return Lane::fixed(value as f32);
            }
            let mut beats: Vec<i64> = drawn().chain(others()).collect();
            beats.sort_unstable();
            put(start, key.value, Curve::Line);
            beats.into_iter().for_each(|beat| put(beat, value_at(keys, beat), Curve::Line));
        }
        Lane { value: value as f32, keys: points }
    }
}

fn curve(easing: &Value) -> Option<[f32; 4]> {
    let numbers: Vec<f32> = easing.as_array()?.iter().filter_map(Value::as_f64).map(|number| number as f32).collect();
    numbers.try_into().ok()
}
