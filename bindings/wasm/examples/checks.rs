//! Writes the conformance songs of `music_check`, one for each code of `agent/checks.json`:
//!
//! `KITION_REPRODUCIBLE_IDS=1798000001 cargo run -p kition-music-kit --example checks` writes
//! `conformance/check-*.kmusic`, the same bytes each time.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_kit::kdm::asset::AssetRef;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

const QUARTER: i64 = 10_080;
const BAR: i64 = 4 * QUARTER;
/// Where the master's volume brings one kick over the most a file holds, and just below it.
const CLIPPING: f64 = 14.0;
const NEAR: f64 = 9.0;

/// A song that nothing is wrong with, and the ids of what is in it.
struct Song {
    doc: MusicDocument,
    track: String,
    pattern: String,
    clip: String,
}

fn note(start: i64, duration: i64, pitch: i64) -> Value {
    json!({ "start": start, "duration": duration, "pitch": pitch })
}

impl Song {
    fn new() -> Song {
        let mut song =
            Song { doc: MusicDocument::create("Check.kmusic", 0, 0).unwrap(), track: String::new(), pattern: String::new(), clip: String::new() };
        song.track = song.add("track.add", json!({ "name": "Keys", "instrument": { "kind": "electricPiano" } }));
        song.pattern =
            song.add("pattern.add", json!({ "name": "Rise", "duration": BAR, "notes": [note(0, QUARTER, 60), note(QUARTER, QUARTER, 64)] }));
        song.clip = song.add("clip.add", json!({ "track": song.track, "pattern": song.pattern, "start": 0, "duration": 2 * BAR }));
        song
    }

    fn run(&mut self, command: &str, params: Value) -> Value {
        self.doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
    }

    fn add(&mut self, command: &str, params: Value) -> String {
        self.run(command, params)["id"].as_str().unwrap().to_owned()
    }

    fn notes(&mut self, notes: Value) {
        let pattern = self.pattern.clone();
        self.run("note.add", json!({ "pattern": pattern, "notes": notes }));
    }

    /// The file, with `from` written as `to` in it: what no command does.
    fn altered(&self, from: &str, to: &str) -> Vec<u8> {
        let mut file = kition_music_kmusic::read(&self.doc.save(None).unwrap()).unwrap();
        let text = String::from_utf8(file.content).unwrap();
        assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
        file.content = text.replace(from, to).into_bytes();
        kition_music_kmusic::write(&file).unwrap()
    }
}

fn bare(id: &str) -> &str {
    id.split_once(':').unwrap().1
}

/// A WAV file: a second at one level, 8,000 samples of 16 bits.
fn second() -> Vec<u8> {
    let data = 1_000_i16.to_le_bytes().repeat(8_000);
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(8_000_u32.to_le_bytes());
    file.extend(16_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

fn songs() -> Vec<(&'static str, Vec<u8>)> {
    let made = |change: &dyn Fn(&mut Song)| {
        let mut song = Song::new();
        change(&mut song);
        song.doc.save(None).unwrap()
    };
    let missing_pattern = {
        let song = Song::new();
        song.altered(&format!("\"pattern\":\"{}\"", bare(&song.pattern)), "\"pattern\":\"nothing\"")
    };
    let missing_route = {
        let mut song = Song::new();
        let room = song.add("track.add", json!({ "name": "Room", "kind": "submix" }));
        let track = song.track.clone();
        song.run("track.set", json!({ "id": track, "output": room }));
        song.altered(&format!("\"output\":\"{}\"", bare(&room)), "\"output\":\"nothing\"")
    };
    let unknown_effect = {
        let mut song = Song::new();
        let track = song.track.clone();
        song.run("effect.apply", json!({ "id": track, "effect": { "kind": "reverb" } }));
        song.altered("\"kind\":\"reverb\"", "\"kind\":\"shimmer\"")
    };
    // The master up by so much; the track plays only what is given.
    let kicks = |volume: f64| {
        made(&|song| {
            let (track, clip) = (song.track.clone(), song.clip.clone());
            song.run("instrument.change", json!({ "id": track, "kind": "drums" }));
            song.run("edit.delete", json!({ "ids": [clip] }));
            let pattern = song.pattern.clone();
            song.run("edit.delete", json!({ "ids": [pattern] }));
            let beat = song.add("pattern.add", json!({ "name": "Kick", "duration": BAR, "notes": [note(0, QUARTER, 36)] }));
            song.add("clip.add", json!({ "track": track, "pattern": beat, "start": 0, "duration": 2 * BAR }));
            song.run("track.set", json!({ "id": "track:master", "volume": volume }));
        })
    };
    let effect = |song: &mut Song, id: &str, kind: &str, params: Value| {
        song.run("effect.apply", json!({ "id": id, "effect": { "kind": kind, "params": params } }));
    };
    vec![
        ("missing-pattern", missing_pattern),
        ("missing-route", missing_route),
        ("unknown-instrument", Song::new().altered("\"kind\":\"electricPiano\"", "\"kind\":\"theremin\"")),
        ("unknown-effect", unknown_effect),
        (
            "silent-song",
            made(&|song| {
                let track = song.track.clone();
                song.run("track.set", json!({ "id": track, "muted": true }));
            }),
        ),
        (
            "silent-track",
            made(&|song| {
                song.add("track.add", json!({ "name": "Bass", "instrument": { "kind": "bass" } }));
            }),
        ),
        ("note-outside-pattern", made(&|song| song.notes(json!([note(BAR, QUARTER, 67)])))),
        ("note-overlap", made(&|song| song.notes(json!([note(QUARTER / 2, QUARTER, 60)])))),
        ("note-off-grid", made(&|song| song.notes(json!([note(2 * QUARTER + 3_357, QUARTER / 3, 67)])))),
        (
            "note-out-of-key",
            made(&|song| {
                song.run("song.set", json!({ "tonic": "c", "scale": "major" }));
                song.notes(json!([note(2 * QUARTER, QUARTER, 66)]));
            }),
        ),
        (
            "unused-pattern",
            made(&|song| {
                song.add("pattern.add", json!({ "name": "Spare", "duration": BAR, "notes": [note(0, QUARTER, 72)] }));
            }),
        ),
        (
            "empty-pattern",
            made(&|song| {
                let pattern = song.add("pattern.add", json!({ "name": "Rest", "duration": BAR }));
                let track = song.track.clone();
                song.add("clip.add", json!({ "track": track, "pattern": pattern, "start": 2 * BAR }));
            }),
        ),
        (
            "section-gap",
            made(&|song| {
                let clip = song.clip.clone();
                song.run("clip.set", json!({ "id": clip, "duration": 4 * BAR }));
                for (name, start) in [("Verse", 0), ("Chorus", 3 * BAR)] {
                    song.add("section.add", json!({ "name": name, "start": start, "duration": BAR }));
                }
            }),
        ),
        ("clipping", kicks(CLIPPING)),
        ("peak-near-limit", kicks(NEAR)),
        (
            "loudness-high",
            made(&|song| {
                let track = song.track.clone();
                song.run("instrument.change", json!({ "id": track, "kind": "subtractive", "params": { "sustain": 1, "cutoff": 20_000 } }));
                song.notes(json!([note(2 * QUARTER, 2 * QUARTER, 48)]));
                song.run("track.set", json!({ "id": track, "volume": 15 }));
                effect(song, "track:master", "limiter", json!({ "inputGain": 6, "ceiling": -1.5 }));
            }),
        ),
        (
            "loudness-low",
            made(&|song| {
                let track = song.track.clone();
                song.run("track.set", json!({ "id": track, "volume": -20 }));
            }),
        ),
        (
            "tail-cut",
            made(&|song| {
                let track = song.track.clone();
                effect(song, &track, "delay", json!({ "time": 500, "feedback": 95 }));
            }),
        ),
        (
            "voices-stolen",
            made(&|song| {
                let track = song.track.clone();
                song.run("instrument.change", json!({ "id": track, "kind": "bass" }));
                let notes: Vec<Value> = (0..20).map(|pitch| note(2 * QUARTER, QUARTER, 30 + pitch)).collect();
                song.notes(json!(notes));
                song.run("track.set", json!({ "id": track, "volume": -15 }));
            }),
        ),
        ("note-out-of-range", made(&|song| song.notes(json!([note(2 * QUARTER, QUARTER, 110)])))),
        (
            "measure-pending",
            made(&|song| {
                let clip = song.clip.clone();
                song.run("clip.set", json!({ "id": clip, "duration": 720 * BAR }));
            }),
        ),
        (
            "unplayable-song",
            made(&|song| {
                let (track, clip) = (song.track.clone(), song.clip.clone());
                let tick = song.add("pattern.add", json!({ "name": "Tick", "duration": 10, "notes": [note(0, 10, 72)] }));
                song.run("clip.set", json!({ "id": clip, "duration": BAR }));
                song.add("clip.add", json!({ "track": track, "pattern": tick, "start": BAR, "duration": 1_000 * QUARTER }));
            }),
        ),
        // Last, so that it takes no id from the others. A host keeps the audio file, and the song names it.
        (
            "missing-recording",
            made(&|song| {
                let file = second();
                let asset = AssetRef::of_bytes(&file, "audio/wav").with_name("Voice.wav");
                song.doc.give_asset(&asset.asset, file).unwrap();
                let recording = song.add("recording.add", json!({ "name": "Voice", "asset": asset }));
                let track = song.add("track.add", json!({ "name": "Voice", "kind": "audio" }));
                song.add("clip.add", json!({ "track": track, "recording": recording, "start": 0 }));
            }),
        ),
    ]
}

fn main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    for (code, bytes) in songs() {
        let path = folder.join(format!("check-{code}.kmusic"));
        std::fs::write(&path, bytes).unwrap();
        println!("{}", path.display());
    }
}
