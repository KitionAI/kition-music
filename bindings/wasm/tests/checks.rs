//! `music_check` against its catalogue (`agent/checks.json`): each code has a song in `conformance/`
//! that gives it, and gives nothing worse that was not meant.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::path::{Path, PathBuf};

use common::{BAR, QUARTER, run, song};
use kition_kit::KitDocument;
use kition_kit::diagnostics::{Diagnostic, Severity, valid_code};
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn open(name: &str) -> MusicDocument {
    let path = repo().join("conformance").join(name);
    MusicDocument::open(name, &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))).unwrap()
}

fn codes(found: &[Diagnostic]) -> Vec<&str> {
    found.iter().map(|found| found.code.as_str()).collect()
}

#[test]
fn every_code_has_a_song_that_gives_it_alone() {
    let catalogue: Vec<Value> = serde_json::from_slice(&std::fs::read(repo().join("agent/checks.json")).unwrap()).unwrap();
    assert_eq!(catalogue.len(), 23);
    for entry in &catalogue {
        let code = entry["code"].as_str().unwrap();
        assert!(valid_code(code), "{code}");
        let doc = open(entry["fixture"].as_str().unwrap());
        let found = doc.check();
        // Taking a track's only sound away leaves the song silent too; anything else is one finding.
        let expected: Vec<&str> = match code {
            "music.missing-pattern" => vec![code, "music.silent-song", "music.unused-pattern"],
            _ => vec![code],
        };
        assert_eq!(codes(&found), expected, "{code}: {found:#?}");
        assert_eq!(serde_json::to_value(found[0].severity).unwrap(), entry["severity"], "{code}");
        assert!(!doc.dirty() && doc.revision() == 0, "a check changes nothing");
    }
}

#[test]
fn a_new_song_and_the_conformance_song_are_clean() {
    assert_eq!(codes(&MusicDocument::create("New.kmusic", 0, 0).unwrap().check()), [""; 0]);
    assert_eq!(codes(&open("basic.kmusic").check()), [""; 0]);
    let bytes = std::fs::read(repo().join("web/public/sample/Sample.kmusic")).unwrap();
    assert_eq!(codes(&MusicDocument::open("Sample.kmusic", &bytes).unwrap().check()), [""; 0]);
}

/// A fix is a command to run as it is, and what it was for is gone after it.
#[test]
fn a_fix_runs_as_it_is() {
    for code in ["missing-pattern", "missing-route", "unknown-effect", "clipping", "peak-near-limit", "loudness-high", "loudness-low"] {
        let mut doc = open(&format!("check-{code}.kmusic"));
        let code = format!("music.{code}");
        let fix = doc.check().into_iter().find(|found| found.code == code).unwrap().fix.unwrap();
        run(&mut doc, &fix.command, fix.params.unwrap());
        assert!(!codes(&doc.check()).contains(&code.as_str()), "{code}");
    }
}

/// What a diagnostic is about can be drawn by naming its `target` as it is.
#[test]
fn a_target_is_a_view() {
    for entry in std::fs::read_dir(repo().join("conformance")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.starts_with("check-") {
            continue;
        }
        let mut doc = open(&name);
        for found in doc.check() {
            let target = serde_json::to_value(&found.target).unwrap();
            let drawn = run(&mut doc, "file.render", json!({ "target": target }));
            assert!(drawn["width"].as_u64() > Some(0), "{name}: {}", found.code);
        }
    }
}

#[test]
fn places_are_told_as_people_count_them() {
    let (mut doc, made) = song();
    run(&mut doc, "edit.delete", json!({ "ids": [made.section] }));
    run(
        &mut doc,
        "song.setMeter",
        json!({ "meters": [{ "start": 0, "numerator": 4, "denominator": 4 }, { "start": 2 * BAR, "numerator": 3, "denominator": 4 }] }),
    );
    let empty = run(&mut doc, "pattern.add", json!({ "name": "Rest", "duration": BAR }))["id"].clone();
    // Two bars of four, one of three, and a quarter note and a half into the fourth.
    let start = 2 * BAR + 3 * QUARTER + QUARTER + QUARTER / 2 + BAR * 2;
    run(&mut doc, "clip.add", json!({ "track": made.track, "pattern": empty, "start": start }));
    let found = doc.check();
    assert_eq!(codes(&found), ["music.empty-pattern"]);
    // Eight quarter notes further are two bars of three and two more.
    assert!(found[0].message.contains("bar 7, beat 1.5"), "{}", found[0].message);
}

/// Playing by hand is not a mistake; a triplet written with three decimals is.
#[test]
fn only_a_hair_beside_the_grid_is_told() {
    let (mut doc, made) = song();
    let off = |doc: &MusicDocument| codes(&doc.check()).contains(&"music.note-off-grid");
    let add = |doc: &mut MusicDocument, start: i64| {
        run(doc, "note.add", json!({ "pattern": made.pattern, "notes": [{ "start": start, "duration": 100, "pitch": 40 }] }));
    };
    for start in [3_360, 2_016, 1_440, 1_120, 315] {
        add(&mut doc, start);
    }
    assert!(!off(&doc), "triplets, quintuplets, septuplets, nonuplets and 128th notes are on the grid");
    add(&mut doc, 3_357);
    assert!(off(&doc));
    add(&mut doc, 5_140);
    assert!(!off(&doc), "a note anywhere else: these were played");
}

#[test]
fn drums_are_in_no_key() {
    let (mut doc, made) = song();
    run(&mut doc, "song.set", json!({ "tonic": "c", "scale": "major" }));
    run(&mut doc, "note.add", json!({ "pattern": made.pattern, "notes": [{ "start": 0, "duration": 100, "pitch": 42 }] }));
    assert_eq!(codes(&doc.check()), ["music.note-out-of-key"]);
    run(&mut doc, "instrument.change", json!({ "id": made.track, "kind": "drums" }));
    // Two of the notes play no drum; on ones that do, nothing is wrong.
    let found = doc.check();
    assert_eq!(codes(&found), ["music.note-out-of-range"]);
    assert!(found[0].message.contains("2 notes play no drum") && found[0].message.contains("pitch 67 at 2"), "{}", found[0].message);
    for (id, pitch) in notes_of(&mut doc, &made.pattern) {
        run(&mut doc, "note.set", json!({ "notes": [{ "id": id, "pitch": if pitch > 64 { 38 } else { pitch } }] }));
    }
    assert_eq!(codes(&doc.check()), [""; 0]);
}

/// Each note's id and pitch.
fn notes_of(doc: &mut MusicDocument, pattern: &Value) -> Vec<(Value, i64)> {
    let read = run(doc, "pattern.get", json!({ "id": pattern }));
    read["notes"].as_array().unwrap().iter().map(|note| (note["id"].clone(), note["pitch"].as_i64().unwrap())).collect()
}

#[test]
fn errors_come_first() {
    let (mut doc, made) = song();
    run(&mut doc, "pattern.add", json!({ "name": "Spare", "duration": BAR }));
    run(&mut doc, "track.set", json!({ "id": made.track, "muted": true }));
    let found = doc.check();
    assert_eq!(codes(&found), ["music.silent-song", "music.unused-pattern"]);
    assert_eq!(found[0].severity, Severity::Error);
}

/// A fix of the level brings it where it belongs, and nothing else comes up for it.
#[test]
fn a_fixed_level_is_a_good_one() {
    let level = |doc: &mut MusicDocument, key: &str| run(doc, "song.measure", json!({}))[key].as_f64().unwrap();
    for (code, key, wanted) in [("clipping", "truePeak", -1.0), ("peak-near-limit", "truePeak", -1.0), ("loudness-high", "loudness", -16.0)] {
        let mut doc = open(&format!("check-{code}.kmusic"));
        let fix = doc.check()[0].fix.clone().unwrap();
        run(&mut doc, &fix.command, fix.params.unwrap());
        assert_eq!(codes(&doc.check()), [""; 0], "{code}");
        assert!((level(&mut doc, key) - wanted).abs() <= 0.15, "{code}: {}", level(&mut doc, key));
    }
    // A soft song gets no louder than its peaks have room for.
    let mut doc = open("check-loudness-low.kmusic");
    let fix = doc.check()[0].fix.clone().unwrap();
    run(&mut doc, &fix.command, fix.params.unwrap());
    assert!(level(&mut doc, "truePeak") <= -0.9 && level(&mut doc, "loudness") <= -15.9);
    // Where the master's volume moves, one number does not fix it.
    let mut doc = open("check-clipping.kmusic");
    run(
        &mut doc,
        "automation.set",
        json!({ "id": "track:master", "param": "volume", "keys": [{ "time": 0, "value": 14 }, { "time": BAR, "value": 13 }] }),
    );
    let found = doc.check();
    assert!(found[0].code == "music.clipping" && found[0].fix.is_none());
}

/// Notes that nobody hears are told from what is rendered; a reverb heard alone is not silence.
#[test]
fn silence_is_what_is_heard() {
    let (mut doc, made) = song();
    let room = run(&mut doc, "track.add", json!({ "name": "Room", "kind": "submix" }))["id"].clone();
    run(&mut doc, "effect.apply", json!({ "id": room, "effect": { "kind": "reverb" } }));
    run(&mut doc, "send.add", json!({ "track": made.track, "submix": room, "level": 0 }));
    run(&mut doc, "track.set", json!({ "id": room, "solo": true }));
    assert!(!codes(&doc.check()).contains(&"music.silent-song"), "what is sent to it is heard: {:?}", codes(&doc.check()));
    run(&mut doc, "track.set", json!({ "id": room, "solo": false }));
    for change in [json!({ "muted": true }), json!({ "muted": false, "volume": -96 })] {
        let mut params = change.clone();
        params["id"] = json!("track:master");
        run(&mut doc, "track.set", params);
        let found = doc.check();
        assert_eq!(codes(&found), ["music.silent-song"], "{change}");
    }
    // What is wrong beside that does not hide it.
    let mut other = open("check-unknown-effect.kmusic");
    run(&mut other, "track.set", json!({ "id": "track:master", "muted": true }));
    assert_eq!(codes(&other.check()), ["music.unknown-effect", "music.silent-song"]);
}

/// A muted track is still sent where it is sent before its fader, whoever is solo.
#[test]
fn what_is_sent_before_the_fader_is_heard_of_a_muted_track() {
    let (mut doc, made) = song();
    let room = run(&mut doc, "track.add", json!({ "name": "Room", "kind": "submix" }))["id"].clone();
    let send = run(&mut doc, "send.add", json!({ "track": made.track, "submix": room, "level": 0, "preFader": true }))["id"].clone();
    run(&mut doc, "track.set", json!({ "id": made.track, "muted": true }));
    // Heard, whether it was rendered or only read.
    assert!(!codes(&doc.check()).contains(&"music.silent-song"), "{:?}", codes(&doc.check()));
    assert!(!kition_music_check::check(doc.model()).iter().any(|found| found.code == "music.silent-song"));
    run(&mut doc, "send.set", json!({ "id": send, "preFader": false }));
    assert_eq!(codes(&doc.check()), ["music.silent-song"]);
    assert!(kition_music_check::check(doc.model()).iter().any(|found| found.code == "music.silent-song"));
}

#[test]
fn pitches_nobody_plays_are_not_told() {
    let (mut doc, made) = song();
    run(&mut doc, "note.add", json!({ "pattern": made.pattern, "notes": [{ "start": 5 * QUARTER, "duration": QUARTER, "pitch": 110 }] }));
    assert_eq!(codes(&doc.check()), ["music.note-outside-pattern"], "it starts after the end of its pattern");

    // A clip that ends before it, and one that begins after it.
    let (mut doc, made) = song();
    run(&mut doc, "note.add", json!({ "pattern": made.pattern, "notes": [{ "start": 2 * QUARTER, "duration": QUARTER, "pitch": 110 }] }));
    let out_of_range = |doc: &mut MusicDocument| codes(&doc.check()).contains(&"music.note-out-of-range");
    assert!(out_of_range(&mut doc));
    run(&mut doc, "clip.set", json!({ "id": made.clip, "duration": 2 * QUARTER }));
    assert!(!out_of_range(&mut doc));
    run(&mut doc, "clip.set", json!({ "id": made.clip, "duration": QUARTER, "sourceIn": 3 * QUARTER }));
    assert!(!out_of_range(&mut doc));
    run(&mut doc, "clip.set", json!({ "id": made.clip, "duration": 4 * QUARTER }));
    assert!(out_of_range(&mut doc), "it comes round again");
}

/// Measured once for each change of the song, and by a measure for a song a check does not render.
#[test]
fn a_long_song_is_checked_once_it_was_measured() {
    let mut doc = open("check-measure-pending.kmusic");
    assert_eq!(codes(&doc.check()), ["music.measure-pending"]);
    run(&mut doc, "song.measure", json!({}));
    assert_eq!(codes(&doc.check()), [""; 0]);
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": -1 }));
    assert_eq!(codes(&doc.check()), ["music.measure-pending"], "what was measured is of the song before");
}
