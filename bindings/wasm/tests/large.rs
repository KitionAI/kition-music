//! A song of 50,000 notes opens, takes 2,000 more and saves in the time a person waits for it, and one
//! whose tempo changes all along is worked with as fast. The limits are for the optimized engine; an
//! unoptimized one is given ten times as long.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use kition_kit::KitDocument;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

fn within<R>(what: &str, limit: Duration, run: impl FnOnce() -> R) -> R {
    let limit = if cfg!(debug_assertions) { limit * 10 } else { limit };
    let start = Instant::now();
    let done = run();
    let took = start.elapsed();
    println!("{what}: {} ms", took.as_millis());
    assert!(took <= limit, "{what} took {} ms, more than {} ms", took.as_millis(), limit.as_millis());
    done
}

fn notes(count: i64, from: i64) -> Vec<Value> {
    (0..count).map(|at| json!({ "start": (from + at) * QUARTER / 4, "duration": QUARTER / 4, "pitch": 36 + (from + at * 7) % 48 })).collect()
}

#[test]
fn a_song_of_fifty_thousand_notes_is_quick() {
    let mut doc = MusicDocument::create("Large.kmusic", 0, 0).unwrap();
    let mut last = Value::Null;
    for track in 0..10 {
        let id = run(&mut doc, "track.add", json!({ "name": format!("Track {track}"), "instrument": { "kind": "subtractive" } }))["id"].clone();
        let pattern = run(&mut doc, "pattern.add", json!({ "name": format!("Part {track}"), "duration": 7_000 * QUARTER / 4 }))["id"].clone();
        for part in 0..5 {
            run(&mut doc, "note.add", json!({ "pattern": pattern, "notes": notes(1_000, part * 1_000) }));
        }
        run(&mut doc, "clip.add", json!({ "track": id, "pattern": pattern, "start": 0, "duration": 7_000 * QUARTER / 4 }));
        last = pattern;
    }
    let bytes = doc.save(None).unwrap();
    println!("the file: {} KB", bytes.len() / 1_024);
    let mut doc = within("open", Duration::from_millis(1_500), || MusicDocument::open("Large.kmusic", &bytes).unwrap());
    assert_eq!(doc.model().patterns().iter().map(|pattern| pattern.notes.len()).sum::<usize>(), 50_000);
    let more = json!({ "pattern": last, "notes": notes(2_000, 5_000) });
    within("add 2,000 notes", Duration::from_millis(150), || run(&mut doc, "note.add", more));
    within("undo", Duration::from_millis(150), || run(&mut doc, "edit.undo", json!({})));
    within("picture", Duration::from_millis(500), || doc.render_area(0, 0, doc.width() as i32, doc.height() as i32, 800, 400).unwrap());
    within("save", Duration::from_secs(3), || doc.save(None).unwrap());
}

/// The tempo of the longest song goes evenly from its start to its end, in a quarter of a million steps.
/// They are worked out once for each thing that is asked, not once for each of its beats, sections and
/// recordings.
#[test]
fn a_ramp_over_the_longest_song_is_worked_out_once() {
    // On a thread of its own: worked out for each beat, it would take the better part of an hour.
    let (done, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        ramp();
        done.send(()).unwrap();
    });
    told.recv_timeout(Duration::from_secs(if cfg!(debug_assertions) { 120 } else { 30 })).expect("it takes far too long, or failed above");
}

fn ramp() {
    use base64::Engine as _;
    let mut doc = MusicDocument::create("Long.kmusic", 0, 0).unwrap();
    let end = 65_536 * QUARTER;
    let piece = end / 1_024;
    let steps = |doc: &mut MusicDocument, steps: Vec<Value>| run(doc, "edit.steps", json!({ "steps": steps }));
    steps(
        &mut doc,
        (0..1_000)
            .map(|at| json!({ "command": "section.add", "params": { "name": format!("Part {at}"), "start": at * piece, "duration": piece } }))
            .collect(),
    );
    let file = base64::engine::general_purpose::STANDARD.encode(wav(48_000, 2, &noise(1_000)));
    let recording = run(&mut doc, "recording.add", json!({ "name": "Tick", "data": file }))["id"].clone();
    let track = run(&mut doc, "track.add", json!({ "kind": "audio", "name": "Ticks" }))["id"].clone();
    let clips = (0..1_000).map(|at| json!({ "command": "clip.add", "params": { "track": track, "recording": recording, "start": at * piece, "duration": piece / 4, "sourceIn": 100 } }));
    let made = steps(&mut doc, clips.collect());
    let ids: Vec<Value> = made["results"].as_array().unwrap().iter().map(|answer| answer["id"].clone()).collect();
    let tempos = json!([{ "start": 0, "bpm": 240, "ramp": true }, { "start": end, "bpm": 360 }]);
    within("set the tempo", Duration::from_secs(1), || run(&mut doc, "song.setTempo", json!({ "tempos": tempos })));
    let plan = within("the plan", Duration::from_secs(1), || kition_media_music::Plan::from_bytes(&doc.play_plan().unwrap()).unwrap());
    assert_eq!(plan.clicks.len(), 1_000 * piece as usize / QUARTER as usize);
    assert!(plan.clicks.is_sorted_by_key(|click| click.at) && plan.clicks[4].strong && !plan.clicks[5].strong);
    within("inspect", Duration::from_secs(1), || doc.inspect().unwrap());
    within("check", Duration::from_secs(1), || doc.check());
    within("draw", Duration::from_secs(1), || run(&mut doc, "file.render", json!({})));
    within("move the clips", Duration::from_secs(1), || run(&mut doc, "clip.move", json!({ "ids": ids, "startBy": QUARTER })));
    within("move a section", Duration::from_secs(2), || {
        let section = doc.inspect().unwrap()["sections"][3]["id"].clone();
        run(&mut doc, "section.move", json!({ "id": section }))
    });
}
