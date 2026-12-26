//! The view patched from what changed is the view read anew.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_kit::kdm::Tx;
use kition_music_kdm::{SongModel, root_id};
use serde_json::json;

#[test]
fn patching_gives_what_reading_gives() {
    let mut state = song();
    let mut model = SongModel::read(&state).unwrap();
    state.take_changed();
    let steps: Vec<fn(&mut Tx<'_>)> = vec![
        |tx| tx.set(&id("n1"), "pitch", json!(65)).unwrap(),
        |tx| add(tx, "riff", "notes", "Note", "n9", note(3 * QUARTER, 72)),
        |tx| {
            tx.list_remove(&id("riff"), "notes", 0).unwrap();
            tx.delete(&id("n0")).unwrap();
        },
        |tx| add(tx, "song", "patterns", "Pattern", "fill", json!({ "name": "Fill", "duration": BAR })),
        |tx| add(tx, "fill", "notes", "Note", "f1", note(0, 40)),
        |tx| {
            // A note goes from one pattern to another.
            tx.list_remove(&id("riff"), "notes", 0).unwrap();
            tx.list_insert(&id("fill"), "notes", 0, &id("n1")).unwrap();
        },
        |tx| tx.list_move(&root_id(), "patterns", 1, 0).unwrap(),
        |tx| tx.set(&id("riff"), "name", json!("Hook")).unwrap(),
        |tx| tx.set(&id("swell"), "keys", json!([])).unwrap(),
        |tx| tx.map_set(&id("bass-sound"), "params", "cutoff", json!(300)).unwrap(),
        |tx| tx.set(&root_id(), "swing", json!(0.5)).unwrap(),
        |tx| {
            tx.list_remove(&root_id(), "patterns", 1).unwrap();
            tx.delete(&id("riff")).unwrap();
        },
    ];
    for (at, step) in steps.into_iter().enumerate() {
        write(&mut state, step);
        let changed = state.take_changed();
        model.refresh(&state, &changed).unwrap_or_else(|error| panic!("step {at}: {error}"));
        let anew = SongModel::read(&state).unwrap();
        assert_eq!(model.song(), anew.song(), "step {at}");
        assert_eq!(model.patterns(), anew.patterns(), "step {at}");
        assert_eq!(model.pattern_of(&id("n2")).map(|p| p.id.clone()), anew.pattern_of(&id("n2")).map(|p| p.id.clone()), "step {at}");
    }
}

#[test]
fn the_music_ends_with_its_last_clip_or_section() {
    assert_eq!(SongModel::read(&song()).unwrap().end().units(), 6 * BAR);
}

/// An undo repairs with what it changed: a note it brings back out of range is seen.
#[test]
fn a_repair_told_what_changed_looks_at_those_notes() {
    let mut state = song();
    state.take_changed();
    write(&mut state, |tx| tx.set(&id("n2"), "velocity", json!(0)).unwrap());
    let changed = state.take_changed();
    write(&mut state, |tx| assert!(kition_music_kdm::validate::repair(tx, Some(&changed)).unwrap()));
    assert!(state.get(&id("n2"), "velocity").unwrap().as_f64().unwrap() > 0.0);
}
