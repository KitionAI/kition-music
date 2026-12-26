//! What the document makes of a song, and takes into it.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use kition_kit::KitDocument;
use kition_media_music::midi::MidiSong;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

/// Runs a command and checks its answer against what the catalogue says it answers.
fn answered(doc: &mut MusicDocument, command: &str, params: Value) -> Value {
    let answer = run(doc, command, params);
    let output = doc.commands().into_iter().find(|known| known.id == command).unwrap().output_schema.unwrap();
    kition_kit::schema::check_params(&json!({ "answer": output }), json!({ "answer": answer }).as_object().unwrap()).unwrap();
    answer
}

fn refused(doc: &mut MusicDocument, command: &str, params: Value) -> String {
    let revision = doc.revision();
    let error = doc.execute(command, params).unwrap_err();
    assert_eq!(doc.revision(), revision, "{command} refused and changed the song");
    error
}

#[test]
fn properties_say_what_the_song_is_and_name_it() {
    let (mut doc, _) = song();
    run(&mut doc, "song.set", json!({ "tonic": "fSharp", "scale": "minor" }));
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 92.5 }] }));
    let revision = doc.revision();
    let answer = answered(&mut doc, "file.properties", json!({}));
    assert_eq!(doc.revision(), revision, "reading the properties changes nothing");
    let fact = |label: &str| answer["facts"].as_array().unwrap().iter().find(|fact| fact["label"] == label).unwrap()["value"].clone();
    assert_eq!([fact("Key"), fact("Tempo"), fact("Length"), fact("Notes")], ["F♯ minor", "92.5 bpm", "0:10", "4"]);
    assert_eq!(answered(&mut doc, "file.properties", json!({ "set": { "name": "Dusk" } }))["metadata"], json!({ "name": "Dusk" }));
    assert!(refused(&mut doc, "file.properties", json!({ "set": { "name": "  " } })).contains("name"));
    assert!(refused(&mut doc, "file.properties", json!({ "set": { "title": "x" } })).contains("set.title"));
}

#[test]
fn a_picture_shows_what_is_asked_for() {
    let (mut doc, made) = song();
    let picture = |doc: &mut MusicDocument, params: Value| {
        let answer = answered(doc, "file.render", params);
        let png = STANDARD.decode(answer["png"].as_str().unwrap()).unwrap();
        // The size a PNG says it has is in its first chunk.
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((json!(side(16)), json!(side(20))), (answer["width"].clone(), answer["height"].clone()));
        answer
    };
    let whole = picture(&mut doc, json!({}));
    assert_eq!(
        (&whole["start"], &whole["duration"], &whole["tracks"], &whole["scale"]),
        (&json!(0), &json!(4 * BAR), &json!([made.track]), &json!(1.0))
    );
    assert_eq!(whole["width"], doc.width());
    let small = picture(&mut doc, json!({ "maxSize": 64 }));
    assert_eq!(small["width"].as_u64().unwrap().max(small["height"].as_u64().unwrap()), 64);
    let roll = picture(&mut doc, json!({ "target": { "objectId": made.pattern } }));
    assert_eq!((&roll["duration"], &roll["tracks"]), (&json!(BAR), &json!([])));
    run(&mut doc, "section.add", json!({ "name": "End", "start": 4 * BAR, "duration": BAR }));
    let verse = picture(&mut doc, json!({ "target": { "objectId": made.section } }));
    assert_eq!((&verse["start"], &verse["duration"]), (&json!(0), &json!(4 * BAR)));
    assert_eq!(picture(&mut doc, json!({ "target": { "objectId": made.track } }))["duration"], json!(5 * BAR));
    let master = doc.inspect().unwrap()["tracks"][1]["id"].clone();
    assert!(refused(&mut doc, "file.render", json!({ "target": { "objectId": master } })).contains("instrument track"));
    assert!(refused(&mut doc, "file.render", json!({ "target": { "objectId": "track:none" } })).starts_with("not-found"));
    assert!(refused(&mut doc, "file.render", json!({ "scale": 0 })).contains("scale"));
}

/// What a preview at scale 2 asks for: each kind of picture with twice the pixels both ways.
#[test]
fn a_picture_at_scale_two_has_twice_the_pixels() {
    let (mut doc, made) = song();
    for target in [json!(null), json!(made.section), json!(made.track), json!(made.pattern)] {
        let at = |doc: &mut MusicDocument, scale: f64| {
            let mut params = json!({ "scale": scale });
            if !target.is_null() {
                params["target"] = json!({ "objectId": target });
            }
            let answer = answered(doc, "file.render", params);
            assert_eq!(answer["scale"], json!(scale), "{target}");
            [answer["width"].as_u64().unwrap(), answer["height"].as_u64().unwrap()]
        };
        let own = at(&mut doc, 1.0);
        assert_eq!(at(&mut doc, 2.0), own.map(|side| 2 * side), "{target}");
    }
    assert!(refused(&mut doc, "file.render", json!({ "scale": 2.5 })).contains("at most 2"));
}

#[test]
fn the_picture_follows_the_song() {
    let (mut doc, made) = song();
    let before = doc.render_area(0, 0, doc.width() as i32, doc.height() as i32, 200, 80).unwrap();
    run(&mut doc, "clip.set", json!({ "id": made.clip, "start": 2 * BAR, "duration": 2 * BAR }));
    assert_ne!(doc.render_area(0, 0, doc.width() as i32, doc.height() as i32, 200, 80).unwrap(), before);
}

#[test]
fn a_song_goes_out_and_comes_in_as_midi() {
    let (mut doc, _) = song();
    run(&mut doc, "song.rename", json!({ "name": "AC/DC: live" }));
    let file = answered(&mut doc, "file.export", json!({ "format": "mid" }));
    assert_eq!(file["name"], "AC-DC- live.mid");
    let bytes = STANDARD.decode(file["base64"].as_str().unwrap()).unwrap();
    assert_eq!(bytes, doc.export("mid", &Value::Null).unwrap());
    assert_eq!(MidiSong::read(&bytes).unwrap().tracks[0].notes.len(), 16);
    let mut other = MusicDocument::create("Other.kmusic", 0, 0).unwrap();
    let added = answered(&mut other, "file.import", json!({ "base64": file["base64"] }));
    assert_eq!((added["tracks"].as_array().unwrap().len(), added["sections"].as_array().unwrap().len()), (1, 1));
    assert_eq!(MidiSong::read(&other.export("mid", &Value::Null).unwrap()).unwrap().tracks[0].notes.len(), 16);
    // One step, taken back whole.
    run(&mut other, "edit.undo", json!({}));
    assert_eq!(other.inspect().unwrap()["tracks"].as_array().unwrap().len(), 1);
}

#[test]
fn what_is_not_midi_is_refused() {
    let (mut doc, _) = song();
    assert!(refused(&mut doc, "file.export", json!({ "format": "ogg" })).contains("mid"));
    assert!(refused(&mut doc, "file.import", json!({ "base64": STANDARD.encode(b"RIFF....WAVE") })).starts_with("unsupported-format"));
    assert!(refused(&mut doc, "file.import", json!({ "base64": "%" })).contains("base64"));
    assert!(refused(&mut doc, "file.import", json!({})).contains("path"));
}
