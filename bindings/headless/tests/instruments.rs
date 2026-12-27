//! The recordings the kit has with it for the instruments that play some: all are there and can be read, and
//! each instrument sounds on the pitches it is made for.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kition_kit::KitDocument;
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

const QUARTER: i64 = 10_080;

fn run(doc: &mut MusicDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// A track that plays `pitches`, one a beat, on the instrument `kind`.
fn plays(doc: &mut MusicDocument, kind: &str, pitches: &[u64]) -> Value {
    let track = run(doc, "track.add", json!({ "name": kind, "instrument": { "kind": kind } }))["id"].clone();
    let note = |(at, pitch): (i64, &u64)| json!({ "start": at * QUARTER, "duration": QUARTER * 3 / 4, "pitch": pitch, "velocity": 0.7 });
    let (notes, long): (Vec<Value>, _) = ((0..).zip(pitches).map(note).collect(), pitches.len() as i64 * QUARTER);
    let pattern = run(doc, "pattern.add", json!({ "name": kind, "duration": long, "notes": notes }))["id"].clone();
    run(doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0, "duration": long }));
    track
}

#[test]
fn every_recorded_instrument_is_heard_on_all_its_pitches() {
    kition_music::give_instruments().unwrap();
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    let listed = run(&mut doc, "preset.list", json!({ "family": "instrument" }));
    let recorded: Vec<&str> =
        listed["instruments"].as_array().unwrap().iter().filter(|one| one["recorded"] == true).map(|one| one["kind"].as_str().unwrap()).collect();
    assert_eq!(recorded.len(), 8);
    for kind in ["piano", "electricBass", "acousticDrums", "strings", "flute", "fiddle", "zither"] {
        assert!(recorded.contains(&kind), "{kind}");
    }
    for kind in recorded {
        let whole = run(&mut doc, "preset.list", json!({ "kind": kind }))["instruments"][0].clone();
        let number = |value: &Value| value.as_u64().unwrap();
        let pitches: Vec<u64> = match whole["drums"].as_array() {
            Some(drums) => drums.iter().map(|drum| number(&drum["pitch"])).collect(),
            // The lowest, the highest and some between.
            None => (0..=8).map(|part| number(&whole["lowest"]) + (number(&whole["highest"]) - number(&whole["lowest"])) * part / 8).collect(),
        };
        let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
        plays(&mut doc, kind, &pitches);
        for (at, pitch) in pitches.iter().enumerate() {
            // Half a second a beat, at 120 a minute.
            let heard = run(&mut doc, "song.measure", json!({ "start": at as i64 * TICKS_PER_SECOND / 2, "duration": TICKS_PER_SECOND / 2 }));
            let peak = heard["truePeak"].as_f64().unwrap_or(-99.0);
            assert!((-46.0..0.0).contains(&peak), "{kind} at {pitch}: {peak} dB");
        }
        assert!(doc.check().iter().all(|found| !found.code.contains("range") && !found.code.contains("silent")), "{kind}");
    }
}

#[test]
fn a_song_of_them_all_is_exported() {
    kition_music::give_instruments().unwrap();
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    for (kind, pitches) in [
        ("piano", &[57, 60, 64, 69][..]),
        ("electricBass", &[33, 33, 40, 41]),
        ("acousticDrums", &[36, 38, 36, 38]),
        ("strings", &[57, 60, 64, 65]),
        ("flute", &[76, 74, 72, 69]),
        ("fiddle", &[69, 72, 74, 76]),
        ("zither", &[69, 72, 76, 81]),
        ("guitar", &[45, 52, 57, 60]),
    ] {
        plays(&mut doc, kind, pitches);
    }
    let wav = doc.export("wav", &json!({ "bitDepth": 24 })).unwrap();
    assert!(wav.len() > 48_000 * 6 * 2, "two seconds and what rings on");
    assert_eq!(doc.missing_instruments(), json!([]));
}

/// Drums of a MIDI file that the recorded kit has no sound for are heard: the second kick, the clap and the
/// conga of the General MIDI map, each at its time.
#[test]
fn every_drum_of_a_midi_file_is_heard() {
    kition_music::give_instruments().unwrap();
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    let pitches = [36, 35, 39, 62, 41, 38];
    // One every two seconds, a bar of four quarter notes at 120 a minute; a quarter note has 24 ticks.
    let mut track: Vec<u8> =
        pitches.iter().enumerate().flat_map(|(at, &pitch)| [if at == 0 { 0 } else { 72 }, 0x99, pitch, 100, 24, 0x89, pitch, 0]).collect();
    track.extend([0, 0xFF, 0x2F, 0]);
    let file = [&b"MThd\0\0\0\x06\0\0\0\x01\0\x18MTrk"[..], &(track.len() as u32).to_be_bytes(), &track].concat();
    run(&mut doc, "file.import", json!({ "base64": STANDARD.encode(file) }));
    let mut peak = |start: i64| {
        let heard = run(&mut doc, "song.measure", json!({ "start": start, "duration": TICKS_PER_SECOND / 4 }));
        heard["truePeak"].as_f64().unwrap_or(-99.0)
    };
    for (at, pitch) in (0..).zip(pitches) {
        let start = 2 * at * TICKS_PER_SECOND;
        let struck = peak(start);
        assert!((-40.0..0.0).contains(&struck), "{pitch}: {struck} dB");
        // It is this drum, and not what rings on from the one before it.
        let before = if at == 0 { -99.0 } else { peak(start - TICKS_PER_SECOND / 4) };
        assert!(before < struck - 20.0, "{pitch}: {struck} dB after {before}");
    }
}
