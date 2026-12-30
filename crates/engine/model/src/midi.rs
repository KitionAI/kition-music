//! A song to and from a Standard MIDI file: `file.export` and `file.import` of `.mid`.

use std::borrow::Cow;

use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_media_music::midi::{MidiNote, MidiSong, MidiTrack};
use kition_media_music::synth::instrument_info;
use kition_music_kdm::{Beat, CHORD, MAX_BEATS, Meter, MusicMap, SongModel, Tempo, TrackKind, root_id, stored_map, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::clips::check_count;
use crate::counts::Counts;
use crate::notes::{MAX_NOTES_IN_PATTERN, MAX_PATTERNS, check_total};
use crate::params::{Result, invalid, typed};
use crate::play::{check_all_played, heard, played};
use crate::song::{MAX_MAP, bar_line_before, check_sections};
use crate::timeline::{RAMP_STEP, meter_at, tempo_steps};
use crate::tracks::{DB, MAX_TRACKS};

/// An instrument; the program it asks for in a file; and those a file asks it for, as nothing here sounds
/// closer to them: the first and the last of each group of neighbours.
type Programs = (&'static str, u8, &'static [(u8, u8)]);

/// The programs of the General MIDI set, counted from 0 as a file has them.
const PROGRAMS: [Programs; 9] = [
    ("piano", 0, &[(0, 3)]),
    // With the harpsichord, the clavinet, and the bells and bars that are struck.
    ("electricPiano", 4, &[(4, 14)]),
    // The dulcimer; the sitar, the banjo, the shamisen and the koto.
    ("zither", 107, &[(15, 15), (104, 107)]),
    // Not the distorted ones, which are held; with plucked strings and the harp.
    ("guitar", 24, &[(24, 28), (31, 31), (45, 46)]),
    ("electricBass", 33, &[(32, 37)]),
    ("bass", 38, &[(38, 39)]),
    // Those that are bowed, one player or many, and the synthesized ones.
    ("strings", 48, &[(40, 44), (48, 51)]),
    ("fiddle", 110, &[(110, 110)]),
    // With all that is blown like it, from the piccolo to the ocarina.
    ("flute", 73, &[(72, 79)]),
];
/// The most characters a track's name has.
const MAX_NAME: usize = 200;
/// Any other: a saw lead.
const LEAD: u8 = 81;

/// The same for a drum track, whose programs are the kits of General MIDI 2. Without one it is the standard
/// kit, a real one.
const KITS: [Programs; 2] = [("acousticDrums", 0, &[(0, 23), (26, 127)]), ("drums", 24, &[(24, 25)])];

/// The programs of a track's kind: those of a drum kit, or those of all others.
fn programs(drums: bool) -> &'static [Programs] {
    if drums { &KITS } else { &PROGRAMS }
}

/// How long, in seconds, a note lasts on under the next in an ordinary slur, and no longer: a hand lets go
/// of a key well within a tenth of a second after the next is down, and so do the programs that write one.
const SLUR: f64 = 0.1;

/// Whether notes of a track sound together, at the times `map` gives them: they start as one, or one lasts
/// on under a later one for longer than a slur.
fn has_chords(track: &MidiTrack, map: &MusicMap) -> bool {
    let Ok(timing) = map.timing() else { return false };
    let second = |at: u64| {
        let tick = i64::try_from(at).ok().and_then(|at| timing.tick_at(Beat::new(at).ok()?).ok());
        tick.map_or(f64::INFINITY, |tick| tick.ticks() as f64 / TICKS_PER_SECOND as f64)
    };
    let (mut last, mut held) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    track.notes.iter().any(|note| {
        let (start, end) = (second(note.start), second(note.start + note.duration));
        let together = start - last < CHORD || held.min(end) - start > SLUR;
        (last, held) = (start, held.max(end));
        together
    })
}

/// The instrument whose sound is nearest to what a track of a file asks for.
fn nearest(track: &MidiTrack) -> Option<&'static str> {
    let program = track.program.unwrap_or(0);
    let near = programs(track.drums).iter().find(|(.., near)| near.iter().any(|&(first, last)| (first..=last).contains(&program)));
    near.map(|(kind, ..)| *kind)
}

/// The instrument that plays a track of a file, whose notes are at the times of `map`.
fn instrument_of(track: &MidiTrack, map: &MusicMap) -> &'static str {
    // The flute and the fiddle play one note at a time: what has chords stays whole on the synthesizer.
    let alone = |kind: &str| instrument_info(kind).is_some_and(|info| info.voices == 1);
    nearest(track).filter(|kind| !(alone(kind) && has_chords(track, map))).unwrap_or("subtractive")
}

/// A track of a file as the instruments here can play it. Neither drum kit has every sound a file may ask
/// for: the notes that the kit of a drum track has none for and the other kit has are a track for that one,
/// at their own pitches and times.
fn playable(track: &MidiTrack) -> Vec<Cow<'_, MidiTrack>> {
    let whole = |track| vec![Cow::Borrowed(track)];
    let Some(own) = nearest(track).filter(|_| track.drums) else { return whole(track) };
    let Some((other, program, _)) = KITS.iter().find(|(kind, ..)| *kind != own) else { return whole(track) };
    let has = |kind: &str, note: &MidiNote| instrument_info(kind).is_some_and(|info| info.pitches.contains(note.pitch));
    let (others, owns): (Vec<MidiNote>, Vec<MidiNote>) = track.notes.iter().copied().partition(|note| !has(own, note) && has(other, note));
    if others.is_empty() {
        return whole(track);
    }
    let program = Some(*program);
    if !owns.iter().any(|note| has(own, note)) {
        return vec![Cow::Owned(MidiTrack { program, ..track.clone() })];
    }
    let part = |name: String, program, notes| Cow::Owned(MidiTrack { name, program, notes, drums: true, volume: track.volume, pan: track.pan });
    vec![part(name_of(track, MAX_NAME), track.program, owns), part(name_of(track, MAX_NAME - 2) + " 2", program, others)]
}

/// What a track of a file is called in the song, in at most `most` characters.
fn name_of(track: &MidiTrack, most: usize) -> String {
    let name = if !track.name.trim().is_empty() {
        &track.name
    } else if track.drums {
        "Drums"
    } else {
        "Track"
    };
    name.chars().take(most).collect()
}

const MAJORS: [&str; 15] = ["b", "gFlat", "dFlat", "aFlat", "eFlat", "bFlat", "f", "c", "g", "d", "a", "e", "b", "fSharp", "cSharp"];
const MINORS: [&str; 15] = ["aFlat", "eFlat", "bFlat", "f", "c", "g", "d", "a", "e", "b", "fSharp", "cSharp", "gSharp", "dSharp", "aSharp"];

/// The song as it is heard: muted tracks, clips and notes are left out, and swing is written into the
/// notes. Effects and automation have no place in the file.
pub fn export(model: &SongModel) -> Result<MidiSong> {
    let on = heard(model);
    let mut tracks = Vec::new();
    let mut count = 0;
    for track in model.tracks.iter().filter(|track| track.kind == TrackKind::Instrument && on.get(&track.id) == Some(&true)) {
        let kind = track.instrument.as_ref().map_or("", |instrument| instrument.kind.as_str());
        let drums = KITS.iter().any(|(of, ..)| *of == kind);
        let notes = played(model, track)?;
        // As many as can be heard, all the tracks together.
        count += notes.len();
        check_all_played(count)?;
        let notes = notes
            .into_iter()
            .map(|note| MidiNote {
                start: note.start as u64,
                duration: (note.end - note.start) as u64,
                pitch: note.pitch,
                velocity: (note.velocity * 127.0).round().clamp(1.0, 127.0) as u8,
            })
            .collect();
        tracks.push(MidiTrack {
            name: track.name.clone(),
            drums,
            program: Some(programs(drums).iter().find(|(of, ..)| *of == kind).map_or(LEAD, |(_, program, _)| *program)),
            volume: Some((127.0 * 10f64.powf(track.volume / 40.0)).round().clamp(0.0, 127.0) as u8),
            pan: Some((64.0 + track.pan * 63.0).round().clamp(0.0, 127.0) as u8),
            notes,
        });
    }
    let table = |at: &str, minor: bool| {
        let row = if minor { &MINORS } else { &MAJORS };
        row.iter().enumerate().filter(|(_, tonic)| **tonic == at).map(|(place, _)| place as i8 - 7).min_by_key(|sharps| sharps.abs())
    };
    let key = model.tonic.as_deref().zip(model.scale.as_deref()).and_then(|(tonic, scale)| {
        let minor = match scale {
            "major" | "majorPentatonic" => false,
            "minor" | "harmonicMinor" | "melodicMinor" | "minorPentatonic" | "blues" => true,
            _ => return None,
        };
        table(tonic, minor).map(|sharps| (sharps, minor))
    });
    Ok(MidiSong {
        name: model.name.clone(),
        tempos: tempos(model),
        meters: model.map.meters.iter().map(|meter| (meter.start.units() as u64, meter.numerator, meter.denominator)).collect(),
        key,
        markers: model.sections.iter().map(|section| (section.start.units() as u64, section.name.clone())).collect(),
        tracks,
    })
}

/// The tempos in microseconds a quarter note, a ramp as the steps it sounds in.
fn tempos(model: &SongModel) -> Vec<(u64, u32)> {
    let micros = |milli_bpm: u32| (60_000_000_000 + u64::from(milli_bpm) / 2).checked_div(u64::from(milli_bpm)).unwrap_or(500_000) as u32;
    let mut out: Vec<(u64, u32)> = tempo_steps(&model.map).into_iter().map(|(at, tempo)| (at as u64, micros(tempo))).collect();
    out.dedup_by_key(|(_, tempo)| *tempo);
    out
}

/// Adds the tracks of a file to the song, each as one pattern played once. With `map` its tempos, time
/// signatures, key and markers (as sections) are the song's as well.
pub fn import(edit: &mut Edit<'_, '_>, file: &MidiSong, map: Option<bool>) -> Result<Value> {
    let model = edit.model;
    let empty = model.sections.is_empty() && model.tracks.iter().all(|track| track.clips.is_empty());
    let timed = map.unwrap_or(empty);
    let end = file.tracks.iter().flat_map(|track| &track.notes).map(|note| note.start + note.duration).max().unwrap_or(0);
    if end > MAX_BEATS as u64 {
        return Err(invalid("the file is longer than 65536 quarter notes, the most a song has"));
    }
    let playing: Vec<Cow<'_, MidiTrack>> = file.tracks.iter().filter(|track| !track.notes.is_empty()).flat_map(playable).collect();
    if playing.is_empty() {
        return Err(invalid("the file has no notes"));
    }
    if model.tracks.len() + playing.len() > MAX_TRACKS || model.patterns().len() + playing.len() > MAX_PATTERNS {
        return Err(invalid(format!("the file comes to {} tracks: a song has at most {MAX_TRACKS}", playing.len())));
    }
    if let Some(track) = playing.iter().find(|track| track.notes.len() > MAX_NOTES_IN_PATTERN) {
        return Err(invalid(format!(
            "the track {:?} of the file has {} notes: a pattern holds at most {MAX_NOTES_IN_PATTERN}",
            track.name,
            track.notes.len()
        )));
    }
    check_total(edit, playing.iter().map(|track| track.notes.len()).sum())?;
    check_count(Counts::of(edit.model).clips + playing.len())?;
    let mut sections = Vec::new();
    let mut now = model.map.clone();
    if timed {
        now = read_map(file)?;
        check_sections(&now, &model.sections)
            .map_err(|why| invalid(format!("the file's time signatures {why}; leave them out with `tempos: false`")))?;
        edit.put(&root_id(), "map", stored_map(&now))?;
        if let Some((sharps, minor)) = file.key {
            let tonic = if minor { &MINORS } else { &MAJORS }.get(usize::try_from(sharps + 7).unwrap_or(usize::MAX));
            if let Some(tonic) = tonic {
                edit.put(&root_id(), "tonic", json!(tonic))?;
                edit.put(&root_id(), "scale", json!(if minor { "minor" } else { "major" }))?;
            }
        }
        if model.sections.is_empty() {
            sections = add_sections(edit, file, &now, end as i64)?;
        }
    }
    let mut tracks = Vec::new();
    for track in &playing {
        tracks.push(add_track(edit, track, &now)?);
    }
    Ok(json!({ "tracks": tracks, "sections": sections }))
}

/// How far the tempo of a step may lie beside the line of a ramp, in thousandths of a beat a minute: a file has it
/// in whole microseconds a quarter note, and the song in whole thousandths.
fn allowance(milli_bpm: f64) -> f64 {
    1.5 + milli_bpm * milli_bpm / 60e9
}

/// How many tempos, the first and those after it, are the steps of one ramp, and how much each step is faster.
fn on_a_line(steps: &[Tempo]) -> (usize, f64) {
    let Some(first) = steps.first() else { return (0, 0.0) };
    let (mut count, mut slope) = (0, 0.0);
    // The slopes with which all steps so far are near enough to the line.
    let (mut least, mut most) = (f64::NEG_INFINITY, f64::INFINITY);
    for (step, next) in steps.iter().zip(steps.iter().skip(1)) {
        let [from, to] = [step, next].map(|tempo| tempo.start.units() - first.start.units());
        let value = f64::from(step.milli_bpm);
        let (tempo, far) = (value - f64::from(first.milli_bpm), allowance(value));
        // One that holds for more than a step is that of the steps after it too, as one that sounds as the one before
        // is not in the file. Each has the tempo of its middle, and the last of a ramp may be a short one.
        for step in [from, (to - 1) / RAMP_STEP * RAMP_STEP] {
            let nth = (step + (step + RAMP_STEP).min(to) - RAMP_STEP) as f64 / (2 * RAMP_STEP) as f64;
            if nth > 0.0 {
                (least, most) = (least.max((tempo - far) / nth), most.min((tempo + far) / nth));
            }
        }
        if least > most {
            break;
        }
        (count, slope) = (count + 1, f64::midpoint(least, most));
        if to % RAMP_STEP != 0 {
            break;
        }
    }
    (count, slope)
}

/// Whether a ramp from `ramp` to the tempo `next` sounds as `steps` do up to there, within what is lost by rounding:
/// that of the steps in the file, and that of its two ends.
fn sounds_as(ramp: Tempo, next: Tempo, steps: &[Tempo]) -> bool {
    let from = ramp.start.units();
    let Ok(end) = Beat::new(next.start.units() - from) else { return false };
    let tempos = vec![Tempo { start: Beat::ZERO, ..ramp }, Tempo { start: end, ramp: false, ..next }];
    let mut own = steps.iter().peekable();
    let mut now = ramp;
    let played = tempo_steps(&MusicMap { tempos, ..MusicMap::default() });
    let mut before_end = played.into_iter().filter(|(at, _)| *at < end.units()).peekable();
    before_end.peek().is_some()
        && before_end.all(|(at, milli_bpm)| {
            while let Some(step) = own.next_if(|step| step.start.units() - from <= at) {
                now = *step;
            }
            f64::from(milli_bpm.abs_diff(now.milli_bpm)) <= allowance(f64::from(now.milli_bpm)) + 0.5
        })
}

/// The tempos of a file with its ramps as such. A file has none, only the steps they sound in, which are more
/// than a song has tempos where a ramp goes on for long. Steps that no ramp sounds as stay what they are.
fn with_ramps(steps: &[Tempo]) -> Vec<Tempo> {
    /// Fewer steps than these are none.
    const LEAST: usize = 4;
    let mut parts = Vec::new();
    let mut rest = steps;
    while !rest.is_empty() {
        let (count, slope) = on_a_line(rest);
        let (own, after) = rest.split_at(if count < LEAST { 1 } else { count });
        parts.push((own, slope));
        rest = after;
    }
    // From the last to the first, as a ramp goes to the tempo that follows it.
    let mut out: Vec<Tempo> = Vec::new();
    for (own, slope) in parts.into_iter().rev() {
        let ramp = own.first().map(|first| Tempo { milli_bpm: (f64::from(first.milli_bpm) - slope / 2.0).round() as u32, ramp: true, ..*first });
        // The last of them may be what the ramp has come to, which is hardly beside the line of a slow one.
        let goes = |count: usize| {
            let (steps, held) = own.split_at(count);
            let next = held.first().or(out.last());
            count >= LEAST && ramp.zip(next).is_some_and(|(ramp, next)| sounds_as(ramp, *next, steps))
        };
        let count = [own.len(), own.len() - 1].into_iter().find(|count| goes(*count)).unwrap_or(0);
        out.extend(own.iter().skip(count).rev());
        out.extend(ramp.filter(|_| count > 0));
    }
    out.reverse();
    out
}

fn read_map(file: &MidiSong) -> Result<MusicMap> {
    let beat = |at: u64| i64::try_from(at).ok().and_then(|at| Beat::new(at).ok());
    let mut map = MusicMap { tempos: Vec::new(), meters: Vec::new(), sections: Vec::new() };
    for &(at, micros) in &file.tempos {
        if let Some(start) = beat(at) {
            map.tempos.push(Tempo { start, milli_bpm: ((60_000_000_000 + u64::from(micros) / 2) / u64::from(micros.max(1))) as u32, ramp: false });
        }
    }
    for &(at, numerator, denominator) in &file.meters {
        if let Some(start) = beat(at) {
            map.meters.push(Meter { start, numerator, denominator });
        }
    }
    let refused =
        |why: String| invalid(format!("the file's tempos and time signatures cannot be a song's ({why}); leave them out with `tempos: false`"));
    map.check().map_err(refused)?;
    if map.tempos.len() > MAX_MAP {
        map.tempos = with_ramps(&map.tempos);
        map.check().map_err(refused)?;
    }
    for (what, count) in [("tempos", map.tempos.len()), ("meters", map.meters.len())] {
        if count > MAX_MAP {
            return Err(refused(format!("it has more than {MAX_MAP} {what}, the most there can be")));
        }
    }
    Ok(map)
}

/// The first bar line at `at` or after it.
fn bar_line_after(map: &MusicMap, at: i64) -> i64 {
    let before = bar_line_before(map, at);
    if before == at { at } else { before + meter_at(map, Beat::new(at).unwrap_or_default()).bar() }
}

/// A section from each marker that has a name and lies on a bar line, to the next one.
fn add_sections(edit: &mut Edit<'_, '_>, file: &MidiSong, map: &MusicMap, end: i64) -> Result<Vec<Value>> {
    let mut starts: Vec<(i64, &str)> = Vec::new();
    for (at, name) in &file.markers {
        let at = i64::try_from(*at).unwrap_or(i64::MAX);
        let good = at < end && !name.is_empty() && map.is_bar_line(Beat::new(at).unwrap_or_default());
        if good && starts.last().is_none_or(|(last, _)| *last < at) {
            starts.push((at, name));
        }
    }
    let last = bar_line_after(map, end);
    let ends: Vec<i64> = starts.iter().skip(1).map(|(at, _)| *at).chain([last]).collect();
    let mut ids = Vec::new();
    for ((start, name), end) in starts.into_iter().zip(ends).take(1_000) {
        let name: String = name.chars().take(200).collect();
        let fields = json!({ "name": name, "start": start, "duration": end - start, "fit": "fixed" });
        ids.push(typed(types::SECTION, &edit.add(&root_id(), "sections", types::SECTION, fields, None)?));
    }
    Ok(ids)
}

fn add_track(edit: &mut Edit<'_, '_>, track: &MidiTrack, map: &MusicMap) -> Result<Value> {
    let name = name_of(track, MAX_NAME);
    let volume = track.volume.map_or(0.0, |volume| (40.0 * (f64::from(volume) / 127.0).log10()).max(DB.0));
    let pan = track.pan.map_or(0.0, |pan| ((f64::from(pan) - 64.0) / 63.0).clamp(-1.0, 1.0));
    // The pattern goes from the bar the track begins in to the end of the one it ends in.
    let first = track.notes.iter().map(|note| note.start as i64).min().unwrap_or(0);
    let last = track.notes.iter().map(|note| (note.start + note.duration) as i64).max().unwrap_or(0);
    let start = bar_line_before(map, first);
    let duration = bar_line_after(map, last).min(MAX_BEATS) - start;
    let pattern = edit.add(&root_id(), "patterns", types::PATTERN, json!({ "name": name, "duration": duration, "swing": 0 }), None)?;
    for (at, note) in track.notes.iter().enumerate() {
        let velocity = f64::from(note.velocity) / 127.0;
        let fields = json!({ "start": note.start as i64 - start, "duration": note.duration, "pitch": note.pitch, "velocity": (velocity * 1_000.0).round() / 1_000.0 });
        edit.add(&pattern, "notes", types::NOTE, fields, Some(at))?;
    }
    let instrument = edit.tx.create(types::INSTRUMENT, kition_music_kdm::fields(json!({ "kind": instrument_of(track, map) })))?;
    let round = |value: f64| (value * 100.0).round() / 100.0;
    let fields = json!({ "name": name, "kind": "instrument", "volume": round(volume), "pan": round(pan), "instrument": instrument.as_str() });
    let master = edit.tx.list_items(&root_id(), "tracks")?.len().saturating_sub(1);
    let id = edit.add(&root_id(), "tracks", types::TRACK, fields, Some(master))?;
    let clip = json!({ "start": start, "duration": duration, "pattern": pattern.as_str(), "sourceIn": 0 });
    edit.add(&id, "clips", types::CLIP, clip, None)?;
    Ok(typed(types::TRACK, &id))
}
