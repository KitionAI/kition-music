//! A song to and from a Standard MIDI file: `file.export` and `file.import` of `.mid`.

use kition_media_music::midi::{MidiNote, MidiSong, MidiTrack};
use kition_media_music::synth::instrument_info;
use kition_music_kdm::{Beat, MAX_BEATS, Meter, MusicMap, SongModel, Tempo, TrackKind, root_id, stored_map, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::clips::check_count;
use crate::counts::Counts;
use crate::notes::{MAX_NOTES_IN_PATTERN, MAX_PATTERNS, check_total};
use crate::params::{Result, invalid, typed};
use crate::play::{heard, played};
use crate::song::{bar_line_before, check_sections};
use crate::timeline::{meter_at, tempo_steps};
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
/// Any other: a saw lead.
const LEAD: u8 = 81;

/// The same for a drum track, whose programs are the kits of General MIDI 2. Without one it is the standard
/// kit, a real one.
const KITS: [Programs; 2] = [("acousticDrums", 0, &[(0, 23), (26, 127)]), ("drums", 24, &[(24, 25)])];

/// The programs of a track's kind: those of a drum kit, or those of all others.
fn programs(drums: bool) -> &'static [Programs] {
    if drums { &KITS } else { &PROGRAMS }
}

/// The instrument that plays a track of a file.
fn instrument_of(track: &MidiTrack) -> &'static str {
    let program = track.program.unwrap_or(0);
    let near = programs(track.drums).iter().find(|(.., near)| near.iter().any(|&(first, last)| (first..=last).contains(&program)));
    // The flute and the fiddle play one note at a time: what has chords stays whole on the synthesizer.
    let chords = || track.notes.windows(2).any(|notes| matches!(notes, [one, two] if one.start == two.start));
    let alone = |kind: &str| instrument_info(kind).is_some_and(|info| info.voices == 1);
    near.map(|(kind, ..)| *kind).filter(|kind| !(alone(kind) && chords())).unwrap_or("subtractive")
}

const MAJORS: [&str; 15] = ["b", "gFlat", "dFlat", "aFlat", "eFlat", "bFlat", "f", "c", "g", "d", "a", "e", "b", "fSharp", "cSharp"];
const MINORS: [&str; 15] = ["aFlat", "eFlat", "bFlat", "f", "c", "g", "d", "a", "e", "b", "fSharp", "cSharp", "gSharp", "dSharp", "aSharp"];

/// The song as it is heard: muted tracks, clips and notes are left out, and swing is written into the
/// notes. Effects and automation have no place in the file.
pub fn export(model: &SongModel) -> Result<MidiSong> {
    let on = heard(model);
    let mut tracks = Vec::new();
    for track in model.tracks.iter().filter(|track| track.kind == TrackKind::Instrument && on.get(&track.id) == Some(&true)) {
        let kind = track.instrument.as_ref().map_or("", |instrument| instrument.kind.as_str());
        let drums = KITS.iter().any(|(of, ..)| *of == kind);
        let notes = played(model, track)?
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
    let playing: Vec<&MidiTrack> = file.tracks.iter().filter(|track| !track.notes.is_empty()).collect();
    if playing.is_empty() {
        return Err(invalid("the file has no notes"));
    }
    if model.tracks.len() + playing.len() > MAX_TRACKS || model.patterns().len() + playing.len() > MAX_PATTERNS {
        return Err(invalid(format!("the file has {} tracks: a song has at most {MAX_TRACKS}", playing.len())));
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
    for track in playing {
        tracks.push(add_track(edit, track, &now)?);
    }
    Ok(json!({ "tracks": tracks, "sections": sections }))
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
    map.check()
        .map_err(|why| invalid(format!("the file's tempos and time signatures cannot be a song's ({why}); leave them out with `tempos: false`")))?;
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
    let name: String = track.name.chars().take(200).collect();
    let name = if name.trim().is_empty() { if track.drums { "Drums" } else { "Track" }.to_owned() } else { name };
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
    let instrument = edit.tx.create(types::INSTRUMENT, kition_music_kdm::fields(json!({ "kind": instrument_of(track) })))?;
    let round = |value: f64| (value * 100.0).round() / 100.0;
    let fields = json!({ "name": name, "kind": "instrument", "volume": round(volume), "pan": round(pan), "instrument": instrument.as_str() });
    let master = edit.tx.list_items(&root_id(), "tracks")?.len().saturating_sub(1);
    let id = edit.add(&root_id(), "tracks", types::TRACK, fields, Some(master))?;
    let clip = json!({ "start": start, "duration": duration, "pattern": pattern.as_str(), "sourceIn": 0 });
    edit.add(&id, "clips", types::CLIP, clip, None)?;
    Ok(typed(types::TRACK, &id))
}
