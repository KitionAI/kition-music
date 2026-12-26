//! Writes the songs this repository ships: the editor's sample and the conformance file.
//!
//! `KITION_REPRODUCIBLE_IDS=1798000000 cargo run -p kition-music-kit --example sample` writes
//! `web/public/sample/Sample.kmusic` and `conformance/basic.kmusic`, the same bytes each time. With
//! `-- picture` it draws the conformance file instead, as `conformance/expected/basic.png`: an
//! expected result, which only a maintainer changes.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use base64::Engine as _;
use kition_kit::KitDocument;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

const QUARTER: i64 = 10_080;
const EIGHTH: i64 = QUARTER / 2;
const SIXTEENTH: i64 = QUARTER / 4;
const BAR: i64 = 4 * QUARTER;

fn run(song: &mut MusicDocument, command: &str, params: Value) -> Value {
    song.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn id(answer: &Value) -> Value {
    answer["id"].clone()
}

fn note(start: i64, duration: i64, pitch: i64, velocity: f64) -> Value {
    json!({ "start": start, "duration": duration, "pitch": pitch, "velocity": velocity })
}

fn pattern(song: &mut MusicDocument, name: &str, bars: i64, notes: Vec<Value>) -> Value {
    id(&run(song, "pattern.add", json!({ "name": name, "duration": bars * BAR, "notes": notes })))
}

/// A clip of `pattern` from bar `from` on, `bars` long.
fn clip(song: &mut MusicDocument, track: &Value, pattern: &Value, from: i64, bars: i64) {
    run(song, "clip.add", json!({ "track": track, "pattern": pattern, "start": from * BAR, "duration": bars * BAR }));
}

/// The bass and the chord of each bar: Dm9, Bbmaj7, Fmaj9, C.
const CHORDS: [(i64, [i64; 4]); 4] = [(38, [65, 69, 72, 76]), (34, [62, 65, 69, 74]), (41, [64, 67, 69, 72]), (36, [60, 64, 67, 74])];

fn chords() -> Vec<Value> {
    let mut notes = Vec::new();
    for (bar, (_, chord)) in (0..).zip(CHORDS) {
        for (voice, pitch) in (0..).zip(chord) {
            notes.push(note(bar * BAR, 5 * EIGHTH, pitch, 0.62 - 0.03 * f64::from(voice)));
            notes.push(note(bar * BAR + 7 * EIGHTH, EIGHTH, pitch, 0.44));
        }
    }
    notes
}

fn bass() -> Vec<Value> {
    let mut notes = Vec::new();
    for (bar, (root, _)) in (0..).zip(CHORDS) {
        let at = bar * BAR;
        notes.push(note(at, 3 * EIGHTH, root, 0.85));
        notes.push(note(at + 3 * EIGHTH, EIGHTH, root + 12, 0.6));
        notes.push(note(at + 5 * EIGHTH, EIGHTH, root, 0.7));
        notes.push(note(at + 6 * EIGHTH, QUARTER, root + 7, 0.72));
    }
    notes
}

fn beat(full: bool) -> Vec<Value> {
    let mut notes = vec![note(0, SIXTEENTH, 36, 0.95), note(5 * EIGHTH, SIXTEENTH, 36, 0.8)];
    for step in 0..8 {
        notes.push(note(step * EIGHTH, SIXTEENTH, 42, if step % 2 == 0 { 0.5 } else { 0.32 }));
    }
    if full {
        notes.push(note(QUARTER, SIXTEENTH, 38, 0.85));
        notes.push(note(3 * QUARTER, SIXTEENTH, 38, 0.88));
        notes.push(note(7 * SIXTEENTH, SIXTEENTH, 36, 0.55));
    }
    notes
}

fn melody() -> Vec<Value> {
    [
        (0, 3, 77),
        (3, 1, 76),
        (4, 3, 72),
        (8, 2, 74),
        (10, 2, 77),
        (12, 3, 81),
        (16, 3, 79),
        (19, 1, 77),
        (20, 4, 76),
        (24, 2, 74),
        (26, 2, 72),
        (28, 4, 74),
    ]
    .map(|(start, duration, pitch)| note(start * EIGHTH, duration * EIGHTH, pitch, 0.7))
    .to_vec()
}

fn sample() -> MusicDocument {
    let mut song = MusicDocument::create("Harbor Lights.kmusic", 0, 0).unwrap();
    let song_ = &mut song;
    run(song_, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 92 }] }));
    run(song_, "song.set", json!({ "swing": 0.2 }));
    for (name, start, bars, fit) in [("Intro", 0, 4, "fixed"), ("Verse", 4, 8, "repeat"), ("Chorus", 12, 8, "repeat"), ("Outro", 20, 4, "fixed")] {
        run(song_, "section.add", json!({ "name": name, "start": start * BAR, "duration": bars * BAR, "phrase": 4 * BAR, "fit": fit }));
    }
    let drums = id(&run(song_, "track.add", json!({ "name": "Drums", "instrument": { "kind": "drums" }, "volume": -3 })));
    let low = id(&run(song_, "track.add", json!({ "name": "Bass", "instrument": { "kind": "bass" }, "volume": -4 })));
    let keys = id(&run(
        song_,
        "track.add",
        json!({ "name": "Keys", "instrument": { "kind": "electricPiano", "params": { "tremoloDepth": 0.25 } }, "volume": -6, "pan": -0.15 }),
    ));
    let lead = id(&run(
        song_,
        "track.add",
        json!({ "name": "Lead", "instrument": { "kind": "subtractive", "params": { "shape": 2, "cutoff": 2600, "attack": 20 } }, "volume": -9, "pan": 0.2 }),
    ));
    let room = id(&run(song_, "track.add", json!({ "name": "Room", "kind": "submix", "volume": -6 })));
    run(song_, "effect.apply", json!({ "id": room, "effect": { "kind": "reverb" } }));
    run(song_, "effect.apply", json!({ "id": "track:master", "effect": { "kind": "limiter" } }));
    for (track, level) in [(&keys, -12), (&lead, -9)] {
        run(song_, "send.add", json!({ "track": track, "submix": room, "level": level }));
    }
    let chords = pattern(song_, "Chords", 4, chords());
    let line = pattern(song_, "Bass line", 4, bass());
    let light = pattern(song_, "Light beat", 1, beat(false));
    let full = pattern(song_, "Full beat", 1, beat(true));
    let tune = pattern(song_, "Tune", 4, melody());
    clip(song_, &keys, &chords, 0, 24);
    clip(song_, &low, &line, 4, 16);
    clip(song_, &drums, &light, 4, 8);
    clip(song_, &drums, &full, 12, 8);
    clip(song_, &lead, &tune, 12, 8);
    song
}

/// One of each thing a song is made of, small enough to read.
fn basic() -> MusicDocument {
    let mut song = MusicDocument::create("Basic.kmusic", 0, 0).unwrap();
    let song_ = &mut song;
    run(song_, "section.add", json!({ "name": "Verse", "start": 0, "duration": 4 * BAR }));
    let keys = id(&run(song_, "track.add", json!({ "name": "Keys", "instrument": { "kind": "electricPiano" } })));
    let rise = [60, 64, 67, 72];
    let notes = (0..).zip(rise).map(|(at, pitch)| note(at * QUARTER, QUARTER, pitch, 0.8)).collect();
    let rise = pattern(song_, "Rise", 1, notes);
    clip(song_, &keys, &rise, 0, 4);
    song
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if std::env::args().nth(1).as_deref() == Some("picture") {
        let mut song = MusicDocument::open("Basic.kmusic", &std::fs::read(root.join("conformance/basic.kmusic")).unwrap()).unwrap();
        let drawn = run(&mut song, "file.render", json!({}));
        let png = base64::engine::general_purpose::STANDARD.decode(drawn["png"].as_str().unwrap()).unwrap();
        std::fs::write(root.join("conformance/expected/basic.png"), png).unwrap();
        return;
    }
    for (song, path) in [(sample(), "web/public/sample/Sample.kmusic"), (basic(), "conformance/basic.kmusic")] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, song.save(None).unwrap()).unwrap();
        println!("{} ({})", path.display(), song.summary());
    }
}
