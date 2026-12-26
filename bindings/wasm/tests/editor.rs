//! What the page's editor asks of the engine besides the commands an agent has.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use common::{BAR, QUARTER, run, song};
use kition_kit::KitDocument;
use kition_media_music::Plan;
use serde_json::{Value, json};

fn state(doc: &kition_music_kit::MusicDocument) -> Value {
    let mut state = doc.inspect().unwrap();
    for name in ["canUndo", "canRedo"] {
        state.as_object_mut().unwrap().remove(name);
    }
    state
}

/// A gesture that needs several commands is one step to undo, and a later step names what an earlier
/// one made.
#[test]
fn several_steps_are_one_to_undo() {
    let (mut doc, made) = song();
    let before = state(&doc);
    let steps = json!([
        { "command": "pattern.add", "params": { "name": "New", "duration": BAR } },
        { "command": "clip.add", "params": { "track": made.track, "pattern": "$0", "start": 4 * BAR } },
        { "command": "note.add", "params": { "pattern": "$0", "notes": [{ "start": 0, "duration": QUARTER, "pitch": 60 }] } },
    ]);
    let answer = run(&mut doc, "edit.steps", json!({ "steps": steps }));
    let pattern = &answer["results"][0]["id"];
    let after = state(&doc);
    assert_eq!(after["tracks"][0]["clips"][1]["pattern"], *pattern);
    assert_eq!(after["patterns"].as_array().unwrap().iter().find(|one| one["id"] == *pattern).unwrap()["notes"], 1);
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before);
    run(&mut doc, "edit.redo", json!({}));
    assert_eq!(state(&doc), after);
}

/// When one is refused, the song is as it was, and so is what can be undone and redone: a redo gives
/// back the step undone before the gesture, not half of the gesture.
#[test]
fn a_refused_step_takes_the_others_back() {
    let (mut doc, made) = song();
    run(&mut doc, "track.set", json!({ "id": made.track, "volume": -6 }));
    let louder = state(&doc);
    run(&mut doc, "edit.undo", json!({}));
    let before = state(&doc);
    let over = json!([
        { "command": "pattern.add", "params": { "name": "New", "duration": BAR } },
        { "command": "clip.add", "params": { "track": made.track, "pattern": "$0", "start": 0 } },
    ]);
    assert!(doc.execute("edit.steps", json!({ "steps": over })).is_err());
    assert_eq!(state(&doc), before);
    for wrong in [
        json!([]),
        json!([{ "command": "edit.undo", "params": {} }]),
        json!([{ "command": "pattern.get", "params": {} }]),
        json!([{ "command": "no.such", "params": {} }]),
    ] {
        assert!(doc.execute("edit.steps", json!({ "steps": wrong })).unwrap_err().starts_with("invalid-params"));
    }
    assert_eq!(state(&doc), before);
    run(&mut doc, "edit.redo", json!({}));
    assert_eq!(state(&doc), louder);
    assert_eq!(doc.inspect().unwrap()["canRedo"], false);
}

/// A gesture that is refused leaves nothing behind, in the song and beside it: the file it saves to, that
/// there is nothing to save, and what can be made again.
#[test]
fn a_refused_gesture_leaves_nothing_to_save() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    let (mut doc, made) = song();
    let file = common::wav(48_000, 2, &common::noise(2_000));
    let whole = json!({ "command": "recording.add", "params": { "name": "Voice", "data": STANDARD.encode(&file) } });
    let wrong = json!({ "command": "track.set", "params": { "id": "track:gone", "volume": 0 } });
    // Its host keeps the file of the recording, so the song's file does not carry it.
    doc.give_asset(&common::reference(&file), file.clone()).unwrap();
    run(&mut doc, "recording.add", json!({ "name": "Voice", "asset": common::asset(&file) }));
    run(&mut doc, "track.set", json!({ "id": made.track, "volume": -6 }));
    let louder = state(&doc);
    run(&mut doc, "edit.undo", json!({}));
    let saved = doc.save(None).unwrap();
    doc.mark_saved();
    let (before, revision) = (state(&doc), doc.revision());
    let rename = |name: &str| json!({ "command": "song.rename", "params": { "name": name } });
    for steps in [json!([whole, wrong]), json!([rename("Other"), whole, rename("Another"), wrong]), json!([rename("Other"), wrong])] {
        assert!(doc.execute("edit.steps", json!({ "steps": steps })).unwrap_err().contains("track:gone"));
        assert!(!doc.dirty(), "there is nothing to save after {steps}");
        assert_eq!((state(&doc), doc.revision()), (before.clone(), revision));
        assert!(doc.save(None).unwrap() == saved, "{steps}");
    }
    run(&mut doc, "edit.redo", json!({}));
    assert_eq!(state(&doc), louder);
    // Alone, the same file is taken in as one the song carries.
    run(&mut doc, "edit.steps", json!({ "steps": [whole] }));
    assert!(doc.save(None).unwrap().len() > saved.len() + 1_000);
}

/// A gesture has a thousand steps at most, and each is a command there is: known before the first is run.
#[test]
fn a_gesture_that_cannot_be_is_refused_before_it_starts() {
    let (mut doc, _) = song();
    let rename = |at: usize| json!({ "command": "song.rename", "params": { "name": format!("Name {at}") } });
    let before = (state(&doc), doc.version());
    let many = |count: usize| (0..count).map(rename).collect::<Vec<_>>();
    // More steps than the changes that are kept to take back.
    for count in [1_001, 10_500] {
        let mut steps = many(count - 1);
        steps.push(json!({ "command": "no.such", "params": {} }));
        let error = doc.execute("edit.steps", json!({ "steps": steps })).unwrap_err();
        assert!(error.starts_with("invalid-params") && error.contains("`steps`") && error.contains("1000"), "{error}");
        assert!(error.contains("split them between two calls"), "{error}");
        assert_eq!((state(&doc), doc.version()), before);
    }
    run(&mut doc, "edit.steps", json!({ "steps": many(1_000) }));
    assert_eq!(state(&doc)["name"], "Name 999");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before.0);
}

/// A gesture that wrote very much and is refused is over: the next one works, and is a step of its own.
#[test]
fn a_gesture_is_over_when_it_fails() {
    let (mut doc, _) = song();
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "Full", "duration": BAR }))["id"].clone();
    let notes: Vec<Value> = (0..2_000).map(|at| json!({ "start": at, "duration": 1, "pitch": 60 })).collect();
    let mut ids = Vec::new();
    for _ in 0..10 {
        ids.extend(run(&mut doc, "note.add", json!({ "pattern": pattern, "notes": notes }))["ids"].as_array().unwrap().clone());
    }
    // Each of them changes two values of 20,000 notes.
    let step = |by: i64| json!({ "command": "note.move", "params": { "ids": ids, "startBy": 1, "pitchBy": by } });
    let mut steps: Vec<Value> = (0..14).map(|at| step(1 - at % 2 * 2)).collect();
    steps.push(json!({ "command": "track.set", "params": { "id": "track:gone", "volume": 0 } }));
    let whole = (state(&doc), doc.revision());
    let error = doc.execute("edit.steps", json!({ "steps": steps })).unwrap_err();
    assert!(error.contains("track:gone") && !error.contains("stay"), "{error}");
    assert_eq!((state(&doc), doc.revision()), whole);
    let before = state(&doc);
    run(&mut doc, "edit.steps", json!({ "steps": [{ "command": "song.rename", "params": { "name": "Next" } }] }));
    assert_eq!(state(&doc)["name"], "Next");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before);
}

/// The page is told the notes of a pattern again only when they changed.
#[test]
fn notes_are_told_again_when_they_change() {
    let (mut doc, made) = song();
    let id = made.pattern.as_str().unwrap();
    let all = doc.pattern_notes(&json!({}));
    assert_eq!(all[id]["notes"].as_array().unwrap().len(), 4);
    assert_eq!(all[id]["notes"][1].as_array().unwrap()[1..], [json!(QUARTER), json!(QUARTER), json!(64), json!(0.8), json!(false)]);
    let known = json!({ id: all[id]["print"] });
    assert_eq!(doc.pattern_notes(&known), json!({}));
    // A track's volume is no note.
    run(&mut doc, "track.set", json!({ "id": made.track, "volume": -6 }));
    assert_eq!(doc.pattern_notes(&known), json!({}));
    let first = all[id]["notes"][0][0].clone();
    run(&mut doc, "note.set", json!({ "notes": [{ "id": first, "velocity": 0.5 }] }));
    let changed = doc.pattern_notes(&known);
    assert_eq!(changed[id]["notes"][0][4], 0.5);
    assert_ne!(changed[id]["print"], all[id]["print"]);
}

/// The tempos are those that are played: a ramp is told step by step.
#[test]
fn tempos_are_told_as_they_are_played() {
    let (mut doc, _) = song();
    assert_eq!(doc.song_tempos(), json!([[0, 120_000]]));
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 100, "ramp": true }, { "start": QUARTER, "bpm": 140 }] }));
    let steps = doc.song_tempos();
    assert_eq!(steps.as_array().unwrap().len(), 5);
    assert_eq!(steps[4], json!([QUARTER, 140_000]));
    let bpm: Vec<i64> = steps.as_array().unwrap().iter().map(|step| step[1].as_i64().unwrap()).collect();
    assert!(bpm.is_sorted() && bpm[0] > 100_000, "each step has the tempo of its middle: {bpm:?}");
}

/// Each step of a ramp has the tempo of its middle: on the way from 100 to 140 in four steps, neither the
/// tempo it starts from nor one that stays.
#[test]
fn a_ramp_goes_evenly_to_the_next_tempo() {
    let (mut doc, _) = song();
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 100, "ramp": true }, { "start": QUARTER, "bpm": 140 }] }));
    let step = QUARTER / 4;
    assert_eq!(doc.song_tempos(), json!([[0, 105_000], [step, 115_000], [2 * step, 125_000], [3 * step, 135_000], [QUARTER, 140_000]]));
    // Down as well, over two bars.
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 160, "ramp": true }, { "start": 2 * BAR, "bpm": 96 }] }));
    let told = doc.song_tempos();
    let told: Vec<(i64, i64)> = told.as_array().unwrap().iter().map(|step| (step[0].as_i64().unwrap(), step[1].as_i64().unwrap())).collect();
    let mut meant: Vec<(i64, i64)> = (0..32).map(|at| (at * step, 159_000 - at * 2_000)).collect();
    meant.push((2 * BAR, 96_000));
    assert_eq!(told, meant);
}

/// A color can be read as it was written.
#[test]
fn colors_are_read() {
    let (mut doc, made) = song();
    for (command, id) in [("track.set", &made.track), ("section.set", &made.section)] {
        run(&mut doc, command, json!({ "id": id, "color": { "rgb": "#0F766E" } }));
    }
    let song = state(&doc);
    assert_eq!(song["tracks"][0]["color"], json!({ "rgb": "#0F766E" }));
    assert_eq!(song["sections"][0]["color"], json!({ "rgb": "#0F766E" }));
}

/// The player is given what an export renders; a track is the same strip whatever is changed of it, and
/// the metronome tells every counted beat.
#[test]
fn the_player_is_given_the_song() {
    let (mut doc, made) = song();
    let plan = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap();
    let rate = u64::from(plan.score.sample_rate);
    let tracks = state(&doc)["tracks"].as_array().unwrap().len();
    assert_eq!((plan.keys.len(), plan.score.mix.strips.len()), (tracks, tracks));
    let sounding: usize = plan.score.parts.iter().map(|part| part.notes.len()).sum();
    assert_eq!(sounding, 16, "the clip plays its pattern four times");
    // 120 beats a minute in 4/4: a click each half second, every fourth of them strong.
    assert!(!plan.clicks.is_empty() && plan.clicks.len().is_multiple_of(4));
    for (at, click) in plan.clicks.iter().enumerate() {
        assert_eq!((click.at, click.strong), (at as u64 * rate / 2, at % 4 == 0));
    }

    run(&mut doc, "track.rename", json!({ "id": made.track, "name": "Another" }));
    run(&mut doc, "track.set", json!({ "id": made.track, "volume": -6 }));
    run(&mut doc, "track.add", json!({ "name": "New", "instrument": { "kind": "electricPiano" }, "before": made.track }));
    let next = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap();
    assert_eq!(next.keys.len(), tracks + 1);
    assert_eq!(next.keys[1..], plan.keys);

    // Four eighths: the counted beat is an eighth.
    run(&mut doc, "song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 4, "denominator": 8 }] }));
    let clicks = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap().clicks;
    assert!(clicks.iter().enumerate().all(|(at, click)| click.strong == (at % 4 == 0)) && clicks[1].at == rate / 4);
}
