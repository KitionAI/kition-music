//! A page of a pattern's notes is one that reaches a caller of the kit's tools whole, so following
//! `nextOffset` reads each note once.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_kit::kdm::Origin;
use kition_kit::paging::STEP_RESULT_LIMIT;
use kition_kit::session::KitSessionDocument;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

const NOTES: i64 = 600;

/// A pattern of [`NOTES`] notes, a third of a quarter note each, each velocity telling its place.
fn long_pattern() -> (MusicDocument, Value) {
    let (mut doc, _) = song();
    let notes: Vec<Value> = (0..NOTES).map(|at| json!({ "start": at * QUARTER / 3, "duration": QUARTER / 3, "pitch": 24 + at % 80 })).collect();
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "Long", "duration": NOTES * QUARTER / 3, "notes": notes }))["id"].clone();
    (doc, pattern)
}

// regressions/issue-note-pages-too-long
#[test]
fn following_next_offset_reads_every_note_once() {
    let (mut doc, pattern) = long_pattern();
    let agent = Origin::agent("a1");
    for limit in [None, Some(200), Some(30)] {
        let (mut starts, mut offset) = (Vec::new(), 0);
        loop {
            let mut params = json!({ "id": pattern, "offset": offset });
            if let Some(limit) = limit {
                params["limit"] = json!(limit);
            }
            let page = doc.execute_as("pattern.get", params, &agent).unwrap();
            let notes = page["notes"].as_array().unwrap();
            assert!(!notes.is_empty() && notes.len() <= limit.unwrap_or(NOTES as usize), "{} notes", notes.len());
            assert!(page.to_string().len() <= STEP_RESULT_LIMIT, "{} bytes for {} notes", page.to_string().len(), notes.len());
            assert_eq!(page["total"], NOTES);
            starts.extend(notes.iter().map(|note| note["start"].as_i64().unwrap() / (QUARTER / 3)));
            match page.get("nextOffset") {
                Some(next) => offset = next.as_u64().unwrap() as usize,
                None => break,
            }
            assert_eq!(offset, starts.len(), "the next page starts after the last note given");
        }
        assert_eq!(starts, (0..NOTES).collect::<Vec<_>>(), "limit {limit:?}");
    }
}

/// The page in the editor is as long as it asks for.
#[test]
fn the_editor_reads_as_many_as_it_asks_for() {
    let (mut doc, pattern) = long_pattern();
    let page = run(&mut doc, "pattern.get", json!({ "id": pattern, "limit": 400 }));
    assert_eq!((page["notes"].as_array().unwrap().len(), page["nextOffset"].as_i64()), (400, Some(400)));
    assert!(page.to_string().len() > STEP_RESULT_LIMIT, "too long to give an agent of one answer");
}
