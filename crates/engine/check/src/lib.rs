//! `kition-music-check`: `music_check`, what is wrong with a song, so an agent can check its own work
//! and a host can show it.
//!
//! [`check`] reads the song; [`files`] adds the recordings whose audio file is not there, and [`sound`]
//! what is wrong with the sound of it, once it was rendered.
//! The catalogue, with a song for each code, is `agent/checks.json`; the songs are in `conformance/`.
//!
//! | Code | Severity | What |
//! | --- | --- | --- |
//! | `music.missing-pattern` | error | A clip plays a pattern there is not |
//! | `music.missing-recording` | error | The audio file of a recording is not there, or a clip or a sampler plays a recording there is not |
//! | `music.missing-route` | error | A track plays into, or is sent to, a track there is not |
//! | `music.unknown-instrument` | error | A track's instrument is of a kind there is not |
//! | `music.unknown-effect` | error | An effect is of a kind there is not |
//! | `music.silent-song` | error | There are tracks or patterns, and nothing is heard |
//! | `music.unplayable-song` | error | The song is longer, plays more notes or has more effects than can be rendered |
//! | `music.clipping` | error | The song is louder at its peak than a file holds |
//! | `music.silent-track` | warning | A track that is not muted plays no note and no recording |
//! | `music.note-outside-pattern` | warning | Notes start after their pattern's end |
//! | `music.note-overlap` | warning | Notes of one pitch sound over each other |
//! | `music.note-out-of-range` | warning | Notes play a drum there is not, or a pitch their instrument is not made for |
//! | `music.voices-stolen` | warning | Notes end early: more sound at once than the instrument plays |
//! | `music.tail-cut` | warning | Something still sounds, or a sampler still plays, 30 seconds after the end, where it is cut |
//! | `music.loudness-high`, `music.loudness-low` | warning | The whole song is much louder, or much softer, than films and platforms play music |
//! | `music.note-off-grid` | info | Notes start a hair beside a grid line, as `0.333` does for a triplet |
//! | `music.note-out-of-key` | info | Notes are not in the song's scale |
//! | `music.unused-pattern` | info | No clip plays a pattern |
//! | `music.empty-pattern` | info | A clip plays a pattern without notes |
//! | `music.section-gap` | info | There is music between two sections that belongs to neither |
//! | `music.peak-near-limit` | info | The peak is within a decibel of the most a file holds |
//! | `music.measure-pending` | info | The song is too long to render for a check, and was not measured |
//!
//! Notes are reported by pattern, one diagnostic for each code: how many, and where the first is.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use kition_kit::diagnostics::{Diagnostic, Severity, Target};
use kition_kit::kdm::ObjectId;
use kition_kit::kdm::music_map::Timing;
use kition_media_music::synth::Pitches;
use kition_music_kdm::validate::SAMPLER;
use kition_music_kdm::{BEATS_PER_QUARTER, Beat, Pattern, Recording, SongModel, Track, TrackKind, types};
use kition_music_model::params::named;
use kition_music_model::play;
use kition_music_model::recordings::{end_of, heard_of, users};
use kition_music_model::sounds::{Family, find};
use kition_music_model::timeline::meter_at;
use kition_music_model::tracks::DB;
use kition_music_sound::Listened;
use serde_json::json;

/// What `music.tail-cut` says, and an export that ends there.
pub const TAIL_CUT: &str = "Something still sounds, or a sampler still plays its recording, 30 seconds after the end of the song, and is cut there. Shorten a release or a reverb, take feedback from a delay, or set the sampler's `oneShot` to 0, so that its recording ends with the note.";

/// How close to a grid line a start is when it was meant to be on it, in beat units: `0.333` is 3
/// units before a third of a quarter note.
const HAIR: i64 = 5;
/// The lines a note is written on: 128th notes, their triplets, and quintuplets, septuplets and nonuplets
/// of an eighth note.
const LINES: [i64; 5] = [BEATS_PER_QUARTER / 32, BEATS_PER_QUARTER / 24, BEATS_PER_QUARTER / 10, BEATS_PER_QUARTER / 14, BEATS_PER_QUARTER / 18];

fn about(code: &str, severity: Severity, ty: &str, id: &ObjectId, message: String) -> Diagnostic {
    Diagnostic::new(format!("music.{code}"), severity, message).on(Target { object_id: Some(named(ty, id).into()), ..Target::default() })
}

/// A place in the song as people count it: `bar 3, beat 2.5`.
fn place(model: &SongModel, at: Beat) -> String {
    let mut bars = 0;
    let meters = &model.map.meters;
    for (meter, next) in meters.iter().zip(meters.iter().skip(1)) {
        if next.start <= at {
            bars += (next.start.units() - meter.start.units()) / meter.bar().max(1);
        }
    }
    let meter = meter_at(&model.map, at);
    let into = at.units() - meter.start.units();
    let bar = meter.bar().max(1);
    let beat = Beat::new(into % bar).unwrap_or_default();
    // Beats are counted from 1, in quarter notes, as an agent writes them.
    let counted = Beat::new(beat.units() + BEATS_PER_QUARTER).unwrap_or(beat);
    format!("bar {}, beat {}", bars + into / bar + 1, counted.quarters_text())
}

fn notes(count: usize) -> String {
    if count == 1 { "1 note".to_owned() } else { format!("{count} notes") }
}

fn verb(count: usize, one: &'static str, more: &'static str) -> &'static str {
    if count == 1 { one } else { more }
}

/// What is wrong with the song, errors first.
pub fn check(model: &SongModel) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    routes(model, &mut out);
    sounds(model, &mut out);
    recordings(model, &mut out);
    clips(model, &mut out);
    silence(model, &mut out);
    // The patterns only drums play: their pitches are drums, not notes of a scale.
    let drummed = drum_patterns(model);
    for pattern in model.patterns() {
        written(model, pattern, drummed.contains(&pattern.id), &mut out);
    }
    ranges(model, &mut out);
    sections(model, &mut out);
    out.sort_by_key(|found| found.severity);
    out
}

/// The loudness a song is brought to, and how far above and below it is too loud and too soft, in LUFS.
const LOUDNESS: f64 = -16.0;
const LOUD: f64 = -9.0;
const SOFT: f64 = -30.0;
/// The peak a song is brought to, in decibels: what is left takes what a lossy file adds.
const PEAK: f64 = -1.0;
/// A song whose highest peak is below this is silence, in decibels.
const SILENT: f64 = -60.0;

/// What is found without listening that can leave a song silent, and says so itself.
const WHY_SILENT: [&str; 5] =
    ["music.silent-song", "music.missing-route", "music.missing-pattern", "music.missing-recording", "music.unknown-instrument"];

/// Adds that the song cannot be rendered at all, and `why`: nobody can hear, measure or export it.
pub fn unplayable(why: &str, out: &mut Vec<Diagnostic>) {
    let why = why.strip_prefix("invalid-params: ").unwrap_or(why);
    let message = format!("The song cannot be played, measured or exported as sound: {why}.");
    out.push(Diagnostic::new("music.unplayable-song", Severity::Error, message));
    out.sort_by_key(|found| found.severity);
}

/// Adds what is wrong with the sound of the song to what `check` found: `heard` is what was measured,
/// or `None` when nobody listened to the song as it is.
pub fn sound(model: &SongModel, heard: Option<&Listened>, out: &mut Vec<Diagnostic>) {
    match heard {
        Some(heard) => levels(model, heard, out),
        None => {
            let message = "The song is too long to render for a check, so its peak, loudness and voices were not looked at. Run song.measure, then check again.";
            out.push(Diagnostic::new("music.measure-pending", Severity::Info, message));
        }
    }
    out.sort_by_key(|found| found.severity);
}

fn levels(model: &SongModel, heard: &Listened, out: &mut Vec<Diagnostic>) {
    // The master's volume is the last thing the sound passes, so a decibel there is one of the whole song.
    let master = model.master().filter(|master| master.automations.iter().all(|automation| automation.param != "volume"));
    let turned = |found: Diagnostic, by: f64| match master {
        Some(master) => {
            let volume = ((master.volume + by) * 10.0).floor() / 10.0;
            found.fix("track.set", Some(json!({ "id": named(types::TRACK, &master.id), "volume": volume.clamp(DB.0, DB.1) })))
        }
        None => found,
    };
    let peak = heard.mix.peak;
    // What was heard decides, not what the mutes and routes let expect.
    let silent = peak.is_none_or(|peak| peak < SILENT);
    if !silent {
        out.retain(|found| found.code != "music.silent-song");
    }
    // Notes are played and nothing comes out; one of these may be why already.
    let explained = out.iter().any(|found| WHY_SILENT.contains(&found.code.as_str()));
    let timing = model.map.timing().ok();
    if !explained && silent && players(model).any(|track| plays(model, timing.as_ref(), track)) {
        let message = "The song is silent: notes or recordings are played, and none of them is heard. See whether the master or a submix is muted, and the volumes.";
        out.push(Diagnostic::new("music.silent-song", Severity::Error, message));
        return;
    }
    match peak {
        Some(peak) if peak > 0.0 => {
            let message = format!(
                "The song peaks at {peak:+.1} dBTP: above 0 a file, or what plays it, cuts the sound off. Turn the master down, or the track that is loudest there."
            );
            out.push(turned(Diagnostic::new("music.clipping", Severity::Error, message), PEAK - peak));
        }
        Some(peak) if peak > PEAK => {
            let message = format!("The song peaks at {peak:.1} dBTP: less than 1 dB is left, and a lossy file may go over.");
            out.push(turned(Diagnostic::new("music.peak-near-limit", Severity::Info, message), PEAK - peak));
        }
        _ => {}
    }
    match heard.mix.loudness {
        Some(loudness) if loudness > LOUD => {
            let message =
                format!("The song is {loudness:.1} LUFS loud, which leaves little of its dynamics; music for a film is about {LOUDNESS:.0}.");
            out.push(turned(Diagnostic::new("music.loudness-high", Severity::Warning, message), LOUDNESS - loudness));
        }
        Some(loudness) if loudness < SOFT => {
            let message = format!("The song is {loudness:.1} LUFS loud, which is hard to hear; music for a film is about {LOUDNESS:.0}.");
            let found = Diagnostic::new("music.loudness-low", Severity::Warning, message);
            let room = peak.map_or(0.0, |peak| PEAK - peak);
            out.push(if room > 0.0 { turned(found, (LOUDNESS - loudness).min(room)) } else { found });
        }
        _ => {}
    }
    if heard.is_cut {
        out.push(Diagnostic::new("music.tail-cut", Severity::Warning, TAIL_CUT));
    }
    for voices in heard.voices.iter().filter(|voices| voices.stolen > 0) {
        if let Some(track) = model.tracks.get(voices.strip) {
            let message = format!(
                "The track {:?} plays more notes at once than its instrument can: {} ended early. Shorten its notes or its release, or give some to another track.",
                track.name,
                notes(voices.stolen)
            );
            out.push(about("voices-stolen", Severity::Warning, types::TRACK, &track.id, message));
        }
    }
}

/// Notes a clip plays and its instrument is not made for: once for each pattern, with the first track
/// that plays them. A track that is muted or beside a solo one now is told of too: that passes.
fn ranges(model: &SongModel, out: &mut Vec<Diagnostic>) {
    let mut told = HashSet::new();
    for track in &model.tracks {
        let Some(sound) = track.instrument.as_ref().and_then(|instrument| find(Family::Instrument, &instrument.kind)) else { continue };
        let mut played: BTreeMap<&ObjectId, BTreeSet<usize>> = BTreeMap::new();
        for note in play::played(model, track).unwrap_or_default().iter().filter(|note| !sound.plays(note.pitch)) {
            if let Some(pattern) = track.clips.get(note.clip).and_then(|clip| clip.pattern.as_ref()) {
                played.entry(pattern).or_default().insert(note.note);
            }
        }
        for (pattern, at) in played.iter().filter_map(|(id, at)| Some((model.pattern(id)?, at))) {
            let foreign: Vec<_> = at.iter().filter_map(|at| pattern.notes.get(*at)).collect();
            let Some(first) = foreign.first().filter(|_| !told.contains(&pattern.id)) else { continue };
            told.insert(&pattern.id);
            let what = match sound.instrument.map(|info| info.pitches) {
                Some(Pitches::Range(lowest, highest)) => {
                    format!("{} outside the {lowest} to {highest} that {} is made for", verb(foreign.len(), "is", "are"), sound.name)
                }
                _ => format!("{} no drum, so {} not heard", verb(foreign.len(), "plays", "play"), verb(foreign.len(), "it is", "they are")),
            };
            let message = format!(
                "The pattern {:?}, played by {:?}: {} {what}. The first is the pitch {} at {}. preset.list lists the pitches of an instrument.",
                pattern.name,
                track.name,
                notes(foreign.len()),
                first.pitch,
                first.start.quarters_text()
            );
            out.push(about("note-out-of-range", Severity::Warning, types::PATTERN, &pattern.id, message));
        }
    }
}

fn routes(model: &SongModel, out: &mut Vec<Diagnostic>) {
    let missing = |id: &Option<ObjectId>| id.as_ref().is_none_or(|id| model.track(id).is_none());
    for track in &model.tracks {
        if track.output.is_some() && missing(&track.output) {
            let message = format!(
                "The track {:?} plays into a track that is not there, so it is not heard. Name a submix or the master as its `output`.",
                track.name
            );
            out.push(
                about("missing-route", Severity::Error, types::TRACK, &track.id, message)
                    .fix("track.set", Some(json!({ "id": named(types::TRACK, &track.id), "output": "track:master" }))),
            );
        }
        for send in track.sends.iter().filter(|send| missing(&send.submix)) {
            let message = format!("The track {:?} is sent to a submix that is not there.", track.name);
            out.push(
                about("missing-route", Severity::Error, types::TRACK, &track.id, message)
                    .fix("edit.delete", Some(json!({ "ids": [named(types::SEND, &send.id)] }))),
            );
        }
    }
}

fn sounds(model: &SongModel, out: &mut Vec<Diagnostic>) {
    for track in &model.tracks {
        if let Some(instrument) = track.instrument.as_ref().filter(|instrument| find(Family::Instrument, &instrument.kind).is_none()) {
            let message = format!(
                "The track {:?} has an instrument of the kind {:?}, which there is not, so it is not heard. preset.list names the instruments there are.",
                track.name, instrument.kind
            );
            out.push(about("unknown-instrument", Severity::Error, types::TRACK, &track.id, message));
        }
        for effect in track.effects.iter().filter(|effect| find(Family::Effect, &effect.kind).is_none()) {
            let message =
                format!("The track {:?} has an effect of the kind {:?}, which there is not: sound passes it unchanged.", track.name, effect.kind);
            out.push(
                about("unknown-effect", Severity::Error, types::TRACK, &track.id, message)
                    .fix("edit.delete", Some(json!({ "ids": [named(types::EFFECT, &effect.id)] }))),
            );
        }
    }
}

fn clips(model: &SongModel, out: &mut Vec<Diagnostic>) {
    let mut used = HashSet::new();
    let mut empty = HashSet::new();
    for track in model.tracks.iter().filter(|track| track.kind == TrackKind::Instrument) {
        for clip in &track.clips {
            let Some(pattern) = clip.pattern.as_ref().and_then(|id| model.pattern(id)) else {
                let message = format!("A clip of the track {:?} at {} plays a pattern that is not there.", track.name, place(model, clip.start));
                out.push(
                    about("missing-pattern", Severity::Error, types::CLIP, &clip.id, message)
                        .fix("edit.delete", Some(json!({ "ids": [named(types::CLIP, &clip.id)] }))),
                );
                continue;
            };
            used.insert(&pattern.id);
            if pattern.notes.is_empty() && empty.insert(&pattern.id) {
                let message = format!("The pattern {:?} is played at {} and has no notes.", pattern.name, place(model, clip.start));
                out.push(about("empty-pattern", Severity::Info, types::PATTERN, &pattern.id, message));
            }
        }
    }
    for pattern in model.patterns().iter().filter(|pattern| !used.contains(&pattern.id)) {
        let message = format!("No clip plays the pattern {:?}, so it is not heard. clip.add puts it on a track.", pattern.name);
        out.push(about("unused-pattern", Severity::Info, types::PATTERN, &pattern.id, message));
    }
}

/// Clips and samplers of a recording that is no longer in the song.
fn recordings(model: &SongModel, out: &mut Vec<Diagnostic>) {
    let gone = |id: Option<&ObjectId>| id.is_none_or(|id| model.recording(id).is_none());
    for track in &model.tracks {
        for clip in track.clips.iter().filter(|_| track.kind == TrackKind::Audio).filter(|clip| gone(clip.recording.as_ref())) {
            let message = format!("A clip of the track {:?} at {} plays a recording that is not there.", track.name, place(model, clip.start));
            out.push(
                about("missing-recording", Severity::Error, types::CLIP, &clip.id, message)
                    .fix("edit.delete", Some(json!({ "ids": [named(types::CLIP, &clip.id)] }))),
            );
        }
        if track.instrument.as_ref().is_some_and(|instrument| instrument.kind == SAMPLER && gone(instrument.recording.as_ref())) {
            let message = format!(
                "The sampler of the track {:?} has no recording to play, so it is not heard. instrument.set gives it one that file.inspect lists.",
                track.name
            );
            out.push(about("missing-recording", Severity::Error, types::TRACK, &track.id, message));
        }
    }
}

/// Adds the recordings that something plays and whose audio file is not there, or is not the one they name:
/// `held` says whether it is. The song is heard without one that only muted tracks play.
pub fn files(model: &SongModel, held: &dyn Fn(&Recording) -> bool, out: &mut Vec<Diagnostic>) {
    let heard: HashSet<&ObjectId> = heard_of(model).map(|recording| &recording.id).collect();
    for recording in model.recordings.iter().filter(|recording| !held(recording)) {
        let (clips, samplers) = users(model, &recording.id);
        // One nothing plays is missed by nobody.
        let Some((ty, first)) = clips.first().map(|id| (types::CLIP, id)).or(samplers.first().map(|id| (types::TRACK, id))) else { continue };
        let so = if heard.contains(&recording.id) {
            ", so it is not heard, and the song cannot be measured or exported as sound"
        } else {
            ". Nothing that plays it is heard as the song is now, so the song is measured and exported without it"
        };
        let message = format!(
            "The audio file of the recording {:?} is not there, or is not the one it names{so}. Add the same file again with recording.add, or give what plays it another recording with clip.set or instrument.set.",
            recording.name
        );
        out.push(about("missing-recording", Severity::Error, ty, first, message));
    }
    out.sort_by_key(|found| found.severity);
}

/// Whether a track plays a note or a recording, as far as its clips say. One that would play too many
/// is not silent.
fn plays(model: &SongModel, timing: Option<&Timing>, track: &Track) -> bool {
    if track.kind == TrackKind::Audio {
        return track.clips.iter().any(|clip| {
            let recording = clip.recording.as_ref().and_then(|id| model.recording(id)).filter(|_| !clip.muted);
            let over = recording.zip(timing).map(|(own, timing)| end_of(timing, clip.start.units(), clip.source_in.units(), own.duration));
            over.is_some_and(|over| over.is_ok_and(|over| over > clip.start.units()))
        });
    }
    play::played(model, track).map_or(true, |notes| !notes.is_empty())
}

/// The tracks that have clips.
fn players(model: &SongModel) -> impl Iterator<Item = &Track> {
    model.tracks.iter().filter(|track| track.kind.has_clips())
}

fn silence(model: &SongModel, out: &mut Vec<Diagnostic>) {
    let (heard, heard_at_all) = (play::heard(model), play::heard_at_all(model));
    let timing = model.map.timing().ok();
    let plays = |track: &Track| plays(model, timing.as_ref(), track);
    let silent: Vec<&Track> = players(model).filter(|track| heard.get(&track.id) == Some(&true) && !plays(track)).collect();
    if !players(model).any(|track| heard_at_all.get(&track.id) == Some(&true) && plays(track)) {
        // A song nobody has written anything in yet is not wrong.
        if players(model).next().is_some() || !model.patterns().is_empty() {
            let message = "No note of the song is heard: put patterns with notes on tracks with clip.add, and see which tracks are muted or solo.";
            out.push(Diagnostic::new("music.silent-song", Severity::Error, message));
        }
        return;
    }
    for track in silent {
        let what = if track.kind == TrackKind::Audio { "no recording" } else { "no note" };
        let message = format!("The track {:?} is not muted and plays {what}.", track.name);
        out.push(about("silent-track", Severity::Warning, types::TRACK, &track.id, message));
    }
}

fn drum_patterns(model: &SongModel) -> HashSet<ObjectId> {
    let mut by: BTreeMap<&ObjectId, bool> = BTreeMap::new();
    for track in &model.tracks {
        let drums = track.instrument.as_ref().is_some_and(|instrument| instrument.kind == "drums");
        for pattern in track.clips.iter().filter_map(|clip| clip.pattern.as_ref()) {
            by.entry(pattern).and_modify(|only| *only &= drums).or_insert(drums);
        }
    }
    by.into_iter().filter(|(_, only)| *only).map(|(id, _)| id.clone()).collect()
}

/// How far a start is from the nearest line a note is written on.
fn beside(start: i64) -> i64 {
    LINES.iter().map(|line| (start % line).min(line - start % line)).min().unwrap_or(0)
}

/// What the notes of one pattern say.
fn written(model: &SongModel, pattern: &Pattern, drums: bool, out: &mut Vec<Diagnostic>) {
    let sounding: Vec<_> = pattern.notes.iter().filter(|note| !note.muted).collect();
    let mut report = |code: &str, severity: Severity, found: &[Beat], say: &dyn Fn(usize) -> String| {
        if let Some(first) = found.first() {
            let message = format!("The pattern {:?}: {} The first is at {}.", pattern.name, say(found.len()), first.quarters_text());
            out.push(about(code, severity, types::PATTERN, &pattern.id, message));
        }
    };

    let outside: Vec<Beat> = sounding.iter().filter(|note| note.start >= pattern.duration).map(|note| note.start).collect();
    report("note-outside-pattern", Severity::Warning, &outside, &|count| {
        format!(
            "{} {} after its end at {} and {} not heard. pattern.set makes it longer.",
            notes(count),
            verb(count, "starts", "start"),
            pattern.duration.quarters_text(),
            verb(count, "is", "are")
        )
    });

    // The end of the last note of each pitch; notes are in the order they start.
    let mut until: BTreeMap<u8, i64> = BTreeMap::new();
    let mut over = Vec::new();
    for note in &sounding {
        let end = note.start.units().saturating_add(note.duration.units());
        let last = until.entry(note.pitch).or_insert(i64::MIN);
        if note.start.units() < *last {
            over.push(note.start);
        }
        *last = end.max(*last);
    }
    report("note-overlap", Severity::Warning, &over, &|count| {
        format!("{} {} while another of the same pitch still sounds.", notes(count), verb(count, "starts", "start"))
    });

    // Notes played by hand lie anywhere; only where every note is on a line or a hair beside one was a
    // number written with too few decimals.
    let off = || sounding.iter().map(|note| (note.start, beside(note.start.units()))).filter(|(_, by)| *by > 0);
    if off().all(|(_, by)| by <= HAIR) {
        let starts: Vec<Beat> = off().map(|(start, _)| start).collect();
        report("note-off-grid", Severity::Info, &starts, &|count| {
            format!(
                "{} {} a hair beside a grid line. Write a triplet with four decimals (0.3333), or use note.quantize.",
                notes(count),
                verb(count, "starts", "start")
            )
        });
    }

    if let Some(scale) = model.tonic.as_deref().zip(model.scale.as_deref()).and_then(|(tonic, scale)| pitches(tonic, scale)).filter(|_| !drums) {
        let foreign: Vec<Beat> =
            sounding.iter().filter(|note| !scale.get(usize::from(note.pitch % 12)).copied().unwrap_or(true)).map(|note| note.start).collect();
        report("note-out-of-key", Severity::Info, &foreign, &|count| {
            format!("{} {} not in the song's scale, which may be meant.", notes(count), verb(count, "is", "are"))
        });
    }
}

/// Which of the twelve pitch classes, from C, a scale has.
fn pitches(tonic: &str, scale: &str) -> Option<[bool; 12]> {
    let mut letters = tonic.chars();
    let natural = match letters.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let root = match letters.as_str() {
        "" => natural,
        "Sharp" => natural + 1,
        "Flat" => natural + 11,
        _ => return None,
    };
    let steps: &[usize] = match scale {
        "major" => &[0, 2, 4, 5, 7, 9, 11],
        "minor" => &[0, 2, 3, 5, 7, 8, 10],
        "harmonicMinor" => &[0, 2, 3, 5, 7, 8, 11],
        "melodicMinor" => &[0, 2, 3, 5, 7, 9, 11],
        "dorian" => &[0, 2, 3, 5, 7, 9, 10],
        "phrygian" => &[0, 1, 3, 5, 7, 8, 10],
        "lydian" => &[0, 2, 4, 6, 7, 9, 11],
        "mixolydian" => &[0, 2, 4, 5, 7, 9, 10],
        "locrian" => &[0, 1, 3, 5, 6, 8, 10],
        "majorPentatonic" => &[0, 2, 4, 7, 9],
        "minorPentatonic" => &[0, 3, 5, 7, 10],
        "blues" => &[0, 3, 5, 6, 7, 10],
        _ => return None,
    };
    let mut has = [false; 12];
    for step in steps {
        if let Some(class) = has.get_mut((root + step) % 12) {
            *class = true;
        }
    }
    Some(has)
}

/// Music between two sections is in neither, so `section.move` and `song.fit` leave it where it is.
fn sections(model: &SongModel, out: &mut Vec<Diagnostic>) {
    for (one, next) in model.sections.iter().zip(model.sections.iter().skip(1)) {
        let (from, to) = (one.start.units() + one.duration.units(), next.start.units());
        let music = || {
            model
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .any(|clip| clip.start.units() < to && clip.start.units() + clip.duration.units() > from)
        };
        if from < to && music() {
            let message = format!(
                "The music from {} to {} is in no section, between {:?} and {:?}: section.move and song.fit do not take it along.",
                place(model, Beat::new(from).unwrap_or_default()),
                place(model, next.start),
                one.name,
                next.name
            );
            out.push(about("section-gap", Severity::Info, types::SECTION, &one.id, message));
        }
    }
}
