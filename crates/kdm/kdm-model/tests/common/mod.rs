//! Songs written straight into a KDM state, past the commands that would refuse them.
#![allow(dead_code)]

use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin, Tx};
use kition_music_kdm::{BEATS_PER_QUARTER, create_kdm_state, fields, file, root_id};
use serde_json::{Value, json};

pub const QUARTER: i64 = BEATS_PER_QUARTER;
pub const BAR: i64 = 4 * QUARTER;

pub fn id(text: &str) -> ObjectId {
    ObjectId::from_string(text)
}

/// Creates an object in a list of another.
pub fn add(tx: &mut Tx<'_>, owner: &str, field: &str, ty: &str, name: &str, value: Value) {
    tx.create_with_id(ty, &id(name), fields(value)).unwrap();
    let at = tx.list_items(&id(owner), field).unwrap().len();
    tx.list_insert(&id(owner), field, at, &id(name)).unwrap();
}

pub fn track(kind: &str) -> Value {
    json!({ "name": kind, "kind": kind, "volume": -6, "pan": 0 })
}

pub fn clip(start: i64, duration: i64, pattern: &str) -> Value {
    json!({ "start": start, "duration": duration, "pattern": pattern, "sourceIn": 0 })
}

pub fn note(start: i64, pitch: u8) -> Value {
    json!({ "start": start, "duration": QUARTER, "pitch": pitch, "velocity": 0.8 })
}

pub fn write(state: &mut KdmState, write: impl FnOnce(&mut Tx<'_>)) {
    state
        .transact(&Origin::person("person:test"), |tx| {
            write(tx);
            Ok(())
        })
        .unwrap();
}

/// A healthy song: lead and bass into the submix `room`, each with an instrument, an effect with an
/// automation, a send, two sections and a pattern both tracks play.
pub fn song() -> KdmState {
    let mut state = create_kdm_state("Test", ActorId::random(), &Origin::system("create")).unwrap();
    write(&mut state, |tx| {
        for (name, kind) in [("lead", "instrument"), ("bass", "instrument"), ("room", "submix")] {
            tx.create_with_id("Track", &id(name), fields(track(kind))).unwrap();
            let at = tx.list_items(&root_id(), "tracks").unwrap().len() - 1;
            tx.list_insert(&root_id(), "tracks", at, &id(name)).unwrap();
        }
        for name in ["lead", "bass"] {
            let instrument = format!("{name}-sound");
            tx.create_with_id("Instrument", &id(&instrument), fields(json!({ "kind": "subtractive" }))).unwrap();
            tx.map_set(&id(&instrument), "params", "cutoff", json!(800)).unwrap();
            tx.set(&id(name), "instrument", json!(instrument)).unwrap();
        }
        tx.set(&id("bass"), "output", json!("room")).unwrap();
        add(tx, "lead", "effects", "Effect", "echo", json!({ "kind": "delay", "enabled": true, "mix": 0.3 }));
        add(
            tx,
            "echo",
            "automations",
            "Automation",
            "swell",
            json!({ "param": "mix", "keys": [{ "time": 0, "value": 0 }, { "time": BAR, "value": 1, "easing": "hold" }] }),
        );
        add(tx, "lead", "sends", "Send", "to-room", json!({ "submix": "room", "level": -12 }));
        add(tx, "song", "sections", "Section", "intro", json!({ "name": "Intro", "start": 0, "duration": 2 * BAR, "fit": "fixed" }));
        add(
            tx,
            "song",
            "sections",
            "Section",
            "main",
            json!({ "name": "Main", "start": 2 * BAR, "duration": 4 * BAR, "fit": "repeat", "phrase": BAR }),
        );
        add(tx, "song", "patterns", "Pattern", "riff", json!({ "name": "Riff", "duration": BAR }));
        for (at, pitch) in [(0, 60), (1, 64), (2, 67)] {
            add(tx, "riff", "notes", "Note", &format!("n{at}"), note(at * QUARTER, pitch));
        }
        add(tx, "lead", "clips", "Clip", "c1", clip(0, 2 * BAR, "riff"));
        add(tx, "lead", "clips", "Clip", "c2", clip(2 * BAR, BAR, "riff"));
        add(tx, "bass", "clips", "Clip", "c3", clip(0, 6 * BAR, "riff"));
    });
    state
}

/// Repairs `state`, and checks that the repair leaves nothing to repair.
pub fn repaired(mut state: KdmState) -> KdmState {
    assert!(file::repair_once(&mut state).unwrap(), "there is something to repair");
    assert!(!file::repair_once(&mut state).unwrap(), "a repaired song is healthy");
    state
}

/// Puts a recording into a song: `file` is the audio file it names.
pub fn record(tx: &mut Tx<'_>, name: &str, file: &[u8]) {
    let asset = AssetRef::of_bytes(file, "audio/wav").with_name("Take 1.wav");
    add(tx, "song", "recordings", "Recording", name, json!({ "name": "Take 1", "asset": asset, "duration": SECOND }));
}

/// How many ticks a second has.
pub const SECOND: i64 = 254_016_000_000;

/// The song with a track `voice` of kind audio, whose clip `sung` plays the recording `take`.
pub fn recorded(file: &[u8]) -> KdmState {
    let mut state = song();
    write(&mut state, |tx| {
        record(tx, "take", file);
        tx.create_with_id("Track", &id("voice"), fields(track("audio"))).unwrap();
        tx.list_insert(&root_id(), "tracks", 3, &id("voice")).unwrap();
        add(tx, "voice", "clips", "Clip", "sung", json!({ "start": 0, "duration": BAR, "recording": "take", "sourceIn": 0 }));
    });
    state
}
