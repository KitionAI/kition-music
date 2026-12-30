//! Kition Base's checks of an engine, on this one.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::time::Duration;

use common::*;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_kit::{CallContext, KitDocument, testing};
use kition_music_kit::{EDITOR_STATE, EXPORTS, MusicDocument, SANDBOXED};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

fn fixture() -> Vec<u8> {
    song().0.save(None).unwrap()
}

#[test]
fn keeps_the_kit_sdk_contract() {
    testing::check_contract::<MusicDocument>(&fixture(), "Tune.kmusic", |doc| {
        doc.execute("section.add", json!({ "name": "Coda", "start": 4 * BAR, "duration": 2 * BAR })).map(|_| ())
    })
    .unwrap();
}

#[test]
fn every_command_is_declared_as_hosts_need_it() {
    let commands = song().0.commands();
    testing::check_commands(&commands, &[]).unwrap();
    testing::check_id_params(&commands, &[]).unwrap();
    testing::check_file_parameters(&commands, MANIFEST, SANDBOXED).unwrap();
}

#[test]
fn every_command_refuses_an_unknown_parameter() {
    if let Err(problems) = testing::check_unknown_params(|| song().0, &[]) {
        panic!("{}", problems.join("\n"));
    }
}

#[test]
fn a_context_is_refused_and_an_empty_one_changes_nothing() {
    let (mut doc, made) = song();
    testing::check_context(&mut doc, &CallContext::default(), EDITOR_STATE).unwrap();
    let context = CallContext { on: vec![made.track], part: None, time: None };
    assert!(doc.set_context(&context).unwrap_err().contains("own parameters"));
}

/// Every damaged variant of a song opens to an error, or to a song that is read and drawn.
#[test]
fn damaged_files_are_refused_without_a_panic_or_a_hang() {
    if let Err(problems) = testing::check_malformed::<MusicDocument>("Tune.kmusic", &[&fixture()], Duration::from_secs(30)) {
        panic!("{problems:#?}");
    }
}

#[test]
fn the_manifest_says_what_the_engine_does() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["engine"]["editorState"], json!(EDITOR_STATE));
    let exports: Vec<&str> = manifest["exports"].as_array().unwrap().iter().map(|export| export["extension"].as_str().unwrap()).collect();
    assert_eq!(exports, EXPORTS);
    assert_eq!(manifest["model"]["schemaVersion"], kition_music_kdm::schema().schema_version);
}

/// A schema with nothing but its members that are times.
fn times(node: &Value) -> Option<Value> {
    let within = |name: &str, value: Value| Some(json!({ "type": node["type"], name: value }));
    match (node["type"].as_str(), node["unit"].as_str()) {
        (_, Some(unit @ ("beat" | "tick"))) => within("unit", json!(unit)),
        (Some("object"), _) => {
            let members: serde_json::Map<String, Value> =
                node["properties"].as_object()?.iter().filter_map(|(name, node)| Some((name.clone(), times(node)?))).collect();
            if members.is_empty() { None } else { within("properties", Value::Object(members)) }
        }
        (Some("array"), _) => within("items", times(&node["items"])?),
        _ => None,
    }
}

/// What an agent inspects is converted to quarter notes and seconds by the manifest's `agent.details`:
/// it names every time that `file.inspect` answers, and nothing else.
#[test]
fn the_manifest_names_every_time_an_agent_inspects() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let inspect = song().0.commands().into_iter().find(|command| command.id == "file.inspect").unwrap().output_schema.unwrap();
    let details = times(&inspect).unwrap();
    assert_eq!(manifest["agent"]["details"], details, "kit.json agent.details should be {details}");
}

#[test]
fn opens_only_kmusic_files_and_names_new_songs_after_their_file() {
    assert!(MusicDocument::open("Tune.mid", &fixture()).is_err());
    assert!(MusicDocument::open("Tune.kmusic", b"MThd").err().unwrap().starts_with("not-music"));
    assert_eq!(MusicDocument::create("songs/Rain.kmusic", 0, 0).unwrap().inspect().unwrap()["name"], "Rain");
}

#[test]
fn a_song_saves_to_the_same_bytes_until_it_changes() {
    let bytes = fixture();
    let mut doc = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
    assert_eq!(doc.save(None).unwrap(), bytes);
    run(&mut doc, "song.rename", json!({ "name": "Other" }));
    assert!(doc.dirty());
    let changed = doc.save(None).unwrap();
    assert_ne!(changed, bytes);
    doc.mark_saved();
    assert!(!doc.dirty());
    assert_eq!(doc.save(None).unwrap(), changed);
}

/// An undo or a redo back to what the file holds leaves nothing to save, and a save that failed is none.
#[test]
fn a_song_that_is_what_its_file_holds_has_nothing_to_save() {
    let (mut doc, _) = song();
    doc.save(None).unwrap();
    doc.mark_saved();
    run(&mut doc, "song.rename", json!({ "name": "Other" }));
    assert!(doc.dirty());
    run(&mut doc, "edit.undo", json!({}));
    assert!(!doc.dirty(), "the file holds the song before");
    run(&mut doc, "edit.redo", json!({}));
    assert!(doc.dirty());
    doc.save(None).unwrap();
    doc.save_dropped();
    assert!(doc.dirty(), "the name is in no file");
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
    run(&mut doc, "edit.undo", json!({}));
    assert!(doc.dirty(), "the file holds the other name");
}

/// Undo is by whose step it is: an agent's takes back only its own.
#[test]
fn undo_keeps_to_its_scope() {
    let (mut doc, _) = song();
    let agent = Origin::agent("agent:test");
    run(&mut doc, "song.set", json!({ "swing": 0.5 }));
    doc.execute_as("song.set", json!({ "sampleRate": 44_100 }), &agent).unwrap();
    assert_eq!(doc.execute_as("edit.undo", json!({}), &agent).unwrap()["done"], true);
    let song = doc.inspect().unwrap();
    assert_eq!((&song["sampleRate"], &song["swing"]), (&json!(48_000), &json!(0.5)));
    assert_eq!(doc.execute_as("edit.undo", json!({}), &agent).unwrap()["done"], false);
    assert_eq!(run(&mut doc, "edit.undo", json!({}))["done"], true);
    assert_eq!(doc.inspect().unwrap()["swing"], 0.0);
}

/// What the editor offers the person is their own: a step of an agent lights neither `canUndo` nor `canRedo`,
/// while `edit.undo` and `edit.redo` are enabled for whoever has one (platform rules E6 and E14a).
#[test]
fn only_their_own_steps_are_offered_to_the_person() {
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    let agent = Origin::agent("agent:test");
    let offered = |doc: &MusicDocument| {
        let song = doc.inspect().unwrap();
        let off = doc.disabled_commands();
        let enabled = |id: &str| {
            let enabled = doc.commands().iter().find(|command| command.id == id).unwrap().enabled;
            assert_eq!(enabled, !off.iter().any(|off| off == id), "{id}");
            enabled
        };
        [song["canUndo"] == true, song["canRedo"] == true, enabled("edit.undo"), enabled("edit.redo")]
    };
    assert_eq!(offered(&doc), [false, false, false, false]);
    doc.execute_as("song.set", json!({ "swing": 0.5 }), &agent).unwrap();
    assert_eq!(offered(&doc), [false, false, true, false], "only an agent has changed the song");
    assert_eq!(run(&mut doc, "edit.undo", json!({}))["done"], false, "so there is nothing to take back for the person");
    doc.execute_as("edit.undo", json!({}), &agent).unwrap();
    assert_eq!(offered(&doc), [false, false, false, true]);
    run(&mut doc, "song.rename", json!({ "name": "Mine" }));
    assert_eq!(offered(&doc)[..3], [true, false, true], "the person has changed it too");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(offered(&doc)[..2], [false, true]);
}

/// A file saved elsewhere is taken into the open song; its undo stays, and another song's file is not taken.
#[test]
fn a_file_changed_elsewhere_is_taken_in() {
    let bytes = fixture();
    let mut here = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
    let mut there = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
    run(&mut there, "song.rename", json!({ "name": "Changed there" }));
    let fresh = MusicDocument::open("Tune.kmusic", &there.save(None).unwrap()).unwrap();
    assert!(here.reconcile_reread(&fresh).unwrap());
    assert_eq!(here.model().name, "Changed there");
    assert!(!here.reconcile_reread(&song().0).unwrap());
}

/// A copy opened from the stored state alone follows the changes of the first.
#[test]
fn a_copy_of_a_song_follows_it() {
    use kition_kit::session::model::KdmStatePort;
    let (mut one, made) = song();
    let mut two = MusicDocument::model_open_kdm_state("Tune.kmusic", &one.model_export(&[]).unwrap(), &[]).unwrap();
    assert_eq!(two.doc_id(), one.doc_id());
    run(&mut one, "track.set", json!({ "id": made.track, "volume": -3 }));
    run(&mut one, "pattern.rename", json!({ "id": made.pattern, "name": "Fall" }));
    assert_ne!(one.model().tracks, two.model().tracks);
    let revision = two.revision();
    two.model_import(&one.model_export(&[]).unwrap()).unwrap();
    assert!(two.revision() > revision);
    assert_eq!((one.model().song(), one.model().patterns()), (two.model().song(), two.model().patterns()));
    assert!(two.add_blobs(b"bytes").is_err(), "a song's changes carry no blobs");
}

/// A batch of the object model that breaks a rule of the song leaves it repaired.
#[test]
fn a_batch_leaves_a_song_whose_rules_hold() {
    let settle = song().0.batch_settler().unwrap();
    let (mut doc, made) = song();
    let section = kition_music_model::params::bare(made.section.as_str().unwrap());
    doc.session_mut()
        .execute(&Origin::agent("agent:test"), |_, tx| {
            // Not on a bar line.
            tx.set(&section, "start", json!(1))?;
            settle(tx).map_err(kition_kit::session::KitError::new)
        })
        .unwrap();
    doc.batch_applied();
    let bytes = doc.save(None).unwrap();
    assert_eq!(doc.model().sections[0].start.units(), 0);
    assert!(!kition_music_kdm::file::open_file(&bytes, kition_kit::kdm::ActorId::random()).unwrap().repaired);
}

/// A batch of the object model holds a song to as many notes and clips as the commands do. What is beyond the
/// most already stays, and is changed and deleted as before.
#[test]
fn a_batch_adds_no_more_notes_and_clips_than_there_may_be() {
    use kition_kit::kdm::{ActorId, ObjectId, Tx};
    use kition_kit::session::KitError;
    use kition_music_kdm::{create_kdm_state, fields, file::save_file, root_id};
    let id = |name: &str| ObjectId::from_string(name);
    let note = |tx: &mut Tx<'_>, at: usize| {
        let made = tx.create("Note", fields(json!({ "start": at, "duration": 1, "pitch": 60, "velocity": 0.5 })))?;
        let count = tx.list_items(&id("riff"), "notes")?.len();
        tx.list_insert(&id("riff"), "notes", count, &made)
    };
    let clip = |tx: &mut Tx<'_>, at: usize| {
        let made = tx.create("Clip", fields(json!({ "start": 1_000_000 + at, "duration": 1, "pattern": "riff", "sourceIn": 0 })))?;
        let count = tx.list_items(&id("lead"), "clips")?.len();
        tx.list_insert(&id("lead"), "clips", count, &made)
    };
    let full = |notes: usize, clips: usize| {
        let mut state = create_kdm_state("Full", ActorId::random(), &Origin::system("create")).unwrap();
        let fill = |tx: &mut Tx<'_>| {
            tx.create_with_id("Track", &id("lead"), fields(json!({ "name": "Lead", "kind": "instrument", "volume": 0, "pan": 0 })))?;
            tx.list_insert(&root_id(), "tracks", 0, &id("lead"))?;
            for (pattern, name) in ["riff", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10"].into_iter().enumerate() {
                tx.create_with_id("Pattern", &id(name), fields(json!({ "name": name, "duration": BAR })))?;
                tx.list_insert(&root_id(), "patterns", pattern, &id(name))?;
                for at in 0..if pattern == 0 { notes } else { 19_990 } {
                    let made = tx.create("Note", fields(json!({ "start": at, "duration": 1, "pitch": 60, "velocity": 0.5 })))?;
                    tx.list_insert(&id(name), "notes", at, &made)?;
                }
            }
            for at in 0..clips {
                let made = tx.create("Clip", fields(json!({ "start": at, "duration": 1, "pattern": "riff", "sourceIn": 0 })))?;
                tx.list_insert(&id("lead"), "clips", at, &made)?;
            }
            Ok(())
        };
        state.transact(&Origin::system("fill"), fill).unwrap();
        MusicDocument::open("Full.kmusic", &save_file(&state, None).unwrap().bytes).unwrap()
    };
    type Write<'a> = &'a dyn Fn(&mut Tx<'_>) -> Result<(), kition_kit::kdm::KdmError>;
    let batch = |doc: &mut MusicDocument, write: Write<'_>| {
        let settle = doc.batch_settler().unwrap();
        let done = doc.session_mut().execute(&Origin::agent("agent:test"), |_, tx| {
            write(tx)?;
            settle(tx).map_err(KitError::new)
        });
        doc.batch_applied();
        done.map(|_| ()).map_err(|error| error.to_string())
    };
    let gone = |tx: &mut Tx<'_>, owner: &str, field: &str| {
        let first = tx.list_items(&id(owner), field)?.remove(0);
        tx.list_remove(&id(owner), field, 0)?;
        tx.delete(&first)
    };
    // Room for one of each.
    let mut doc = full(99, 19_999);
    let error = batch(&mut doc, &|tx| (0..2).try_for_each(|at| note(tx, 200 + at))).unwrap_err();
    assert!(error.contains("200001 notes") && error.contains("200000 is the most"), "{error}");
    let error = batch(&mut doc, &|tx| (0..2).try_for_each(|at| clip(tx, at))).unwrap_err();
    assert!(error.contains("20000 clips"), "{error}");
    batch(&mut doc, &|tx| note(tx, 200).and_then(|()| clip(tx, 0))).unwrap();
    assert!(batch(&mut doc, &|tx| note(tx, 201)).is_err() && batch(&mut doc, &|tx| clip(tx, 1)).is_err());
    batch(&mut doc, &|tx| gone(tx, "riff", "notes").and_then(|()| note(tx, 201))).unwrap();
    // More than the most of both, as when two people added at once.
    let mut doc = full(103, 20_003);
    batch(&mut doc, &|tx| tx.set(&root_id(), "name", json!("Other"))).unwrap();
    assert!(batch(&mut doc, &|tx| note(tx, 201)).is_err() && batch(&mut doc, &|tx| clip(tx, 1)).is_err());
    batch(&mut doc, &|tx| gone(tx, "riff", "notes").and_then(|()| gone(tx, "lead", "clips"))).unwrap();
    assert!(batch(&mut doc, &|tx| note(tx, 201)).unwrap_err().contains("200003 notes"));
    let counts = kition_music_model::counts::Counts::of(doc.model());
    assert_eq!((counts.notes, counts.clips), (200_002, 20_002));
}
