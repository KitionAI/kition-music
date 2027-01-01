//! One way per thing (the agent interface standard, kition-base `docs/standards/agent-interface.md`):
//! what an agent is offered is exactly what the kit takes, through Kition's tools and the real
//! `kition-music` process.
//!
//! - T1 Each member a command lists is taken; one it does not list is refused by its name.
//! - T2 What is read and written back unchanged changes nothing.
//! - T3 The guide's examples run as written: `guide.rs`.
//! - T4 No command is kept for a person's editor, so none is refused for that.
//! - T5 Two runs of two steps with `basis` are taken by every song in `conformance/`.
//! - T6 A song of `conformance/` opened and saved without a change is the same file.
//! - T7 A write with `basis` is refused when another changed what it is about, and taken when they
//!   changed something else.
//! - T8 Each command is offered to agents or one of the shared ones that are not.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kition_kit::KitDocument;
use kition_kit::kdm::asset::AssetRef;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_music_kit::MusicDocument;
use serde_json::{Map, Value, json};

const QUARTER: i64 = 10_080;

/// What an agent writes with.
const WRITES: [&str; 42] = [
    "automation.set",
    "clip.add",
    "clip.makeUnique",
    "clip.move",
    "clip.set",
    "clip.split",
    "edit.delete",
    "edit.duplicate",
    "edit.redo",
    "edit.undo",
    "effect.apply",
    "effect.move",
    "effect.set",
    "file.import",
    "file.properties",
    "instrument.change",
    "instrument.set",
    "note.add",
    "note.humanize",
    "note.move",
    "note.quantize",
    "note.set",
    "pattern.add",
    "pattern.rename",
    "pattern.set",
    "recording.add",
    "recording.rename",
    "section.add",
    "section.move",
    "section.rename",
    "section.set",
    "send.add",
    "send.set",
    "song.fit",
    "song.rename",
    "song.set",
    "song.setMeter",
    "song.setTempo",
    "track.add",
    "track.move",
    "track.rename",
    "track.set",
];
/// What it reads with.
const READS: [&str; 3] = ["pattern.get", "preset.list", "song.measure"];
/// Kition's tools do these for an agent (`music_inspect`, `music_export`).
const SHARED: [&str; 3] = ["file.inspect", "file.render", "file.export"];
/// What is kept for the editor, with the tool an agent uses instead.
const EDITOR: [(&str, &str); 1] = [("edit.steps", "music_run")];

fn offered() -> BTreeSet<&'static str> {
    WRITES.into_iter().chain(READS).collect()
}

struct Folder {
    dir: tempfile::TempDir,
    kits: KitManager,
    songs: std::cell::Cell<usize>,
}

impl Folder {
    fn new() -> Folder {
        let dir = tempfile::tempdir().unwrap();
        let definition = KitDefinition::from_manifest_text(kition_music::MANIFEST).unwrap();
        let program = PathBuf::from(env!("CARGO_BIN_EXE_kition-music"));
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(definition, Some(program))]);
        std::fs::write(dir.path().join("Sound.wav"), sound(4)).unwrap();
        Folder { dir, kits, songs: std::cell::Cell::new(0) }
    }

    async fn call(&self, tool: &str, input: Value) -> Result<Value, Value> {
        match tools::call_as(&self.kits, tool, &input, CallOptions::default(), "agent-one-way").await {
            Some(Ok(answer)) => Ok(answer.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("there is no {tool}"),
        }
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, input.clone()).await.unwrap_or_else(|error| panic!("{tool} {input}: {error}"))
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The song as a new file of the folder.
    fn put(&self, bytes: &[u8]) -> String {
        self.songs.set(self.songs.get() + 1);
        let name = format!("Song {}.kmusic", self.songs.get());
        std::fs::write(self.at(&name), bytes).unwrap();
        name
    }

    async fn step(&self, path: &str, command: &str, params: &Value) -> Result<Value, Value> {
        self.call("music_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await
    }

    fn open(&self, name: &str) -> MusicDocument {
        MusicDocument::open(name, &std::fs::read(self.at(name)).unwrap()).unwrap()
    }
}

/// An audio file: a tenth of a second at one level, another file for each `level`.
fn sound(level: i16) -> Vec<u8> {
    let data = level.to_le_bytes().repeat(4_800);
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(48_000_u32.to_le_bytes());
    file.extend(96_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

/// A song with two of everything, and what each is called here.
struct Made {
    bytes: Vec<u8>,
    ids: BTreeMap<&'static str, Value>,
}

fn made() -> Made {
    let mut doc = MusicDocument::create("Song.kmusic", 0, 0).unwrap();
    let mut ids = BTreeMap::new();
    let mut add = |name: &'static str, command: &str, params: Value| {
        let id = doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))["id"].clone();
        ids.insert(name, id.clone());
        id
    };
    let bar = 4 * QUARTER;
    let room = add("room", "track.add", json!({ "name": "Room", "kind": "submix" }));
    add("hall", "track.add", json!({ "name": "Hall", "kind": "submix" }));
    let keys = add("keys", "track.add", json!({ "name": "Keys", "instrument": { "kind": "electricPiano" } }));
    let far = add("far", "track.add", json!({ "name": "Far", "instrument": { "kind": "bass" } }));
    add("reverb", "effect.apply", json!({ "id": keys, "effect": { "kind": "reverb" } }));
    add("delay", "effect.apply", json!({ "id": keys, "effect": { "kind": "delay" } }));
    add("send", "send.add", json!({ "track": keys, "submix": room, "level": -12 }));
    let notes = json!([{ "start": 0, "duration": QUARTER, "pitch": 60 }, { "start": QUARTER, "duration": QUARTER, "pitch": 64 }]);
    let rise = add("rise", "pattern.add", json!({ "name": "Rise", "duration": bar, "notes": notes }));
    let low = add("low", "pattern.add", json!({ "name": "Low", "duration": bar, "notes": [{ "start": 0, "duration": QUARTER, "pitch": 40 }] }));
    add("clip", "clip.add", json!({ "track": keys, "pattern": rise, "start": 0, "duration": 2 * bar }));
    add("other", "clip.add", json!({ "track": keys, "pattern": rise, "start": 4 * bar, "duration": bar }));
    add("deep", "clip.add", json!({ "track": far, "pattern": low, "start": 0, "duration": 4 * bar }));
    let voice = add("voice", "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(sound(1)), "mimeType": "audio/wav" }));
    add("again", "recording.add", json!({ "name": "Again", "data": STANDARD.encode(sound(2)), "mimeType": "audio/wav" }));
    let sung = add("sung", "track.add", json!({ "name": "Sung", "kind": "audio" }));
    add("line", "clip.add", json!({ "track": sung, "recording": voice, "start": 0, "duration": QUARTER }));
    add("chops", "track.add", json!({ "name": "Chops", "instrument": { "kind": "sampler", "recording": voice } }));
    add("verse", "section.add", json!({ "name": "Verse", "start": 0, "duration": 4 * bar, "fit": "repeat", "phrase": 2 * bar }));
    add("end", "section.add", json!({ "name": "End", "start": 4 * bar, "duration": bar }));
    doc.execute("automation.set", json!({ "id": keys, "param": "volume", "keys": [{ "time": 0, "value": -12 }, { "time": bar, "value": 0 }] }))
        .unwrap();
    let read = doc.execute("pattern.get", json!({ "id": rise })).unwrap();
    let bass = doc.model().song().tracks.iter().find(|track| track.name == "Far").and_then(|track| track.instrument.as_ref()).unwrap();
    ids.insert("bass", json!(format!("instrument:{}", bass.id.as_str())));
    ids.insert("first", read["notes"][0]["id"].clone());
    ids.insert("second", read["notes"][1]["id"].clone());
    Made { bytes: doc.save(None).unwrap(), ids }
}

/// The commands with each parameter they list, several calls where some exclude others.
fn calls(ids: &BTreeMap<&'static str, Value>) -> Vec<(&'static str, Value)> {
    let id = |name: &str| ids[name].clone();
    let color = json!({ "rgb": "#C24B2A" });
    let note = json!({ "start": 1.5, "duration": 0.5, "pitch": 67, "velocity": 0.7, "muted": false });
    let clip = json!({ "start": 8, "duration": 4, "sourceIn": 1, "gain": -2, "fadeIn": 0.5, "fadeOut": 1, "muted": false });
    let and = |base: &Value, more: Value| {
        let mut all = base.clone();
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        all
    };
    let kept = AssetRef::of_bytes(&sound(1), "audio/wav").with_name("Voice.wav");
    vec![
        (
            "automation.set",
            json!({ "id": id("keys"), "param": "pan", "keys": [{ "time": 0, "value": -0.5, "easing": "hold" }, { "time": 4, "value": 0.5 }] }),
        ),
        ("clip.add", and(&clip, json!({ "track": id("keys"), "pattern": id("rise") }))),
        ("clip.add", and(&clip, json!({ "track": id("sung"), "recording": id("again") }))),
        ("clip.add", json!({ "track": id("far"), "pattern": id("rise"), "start": 20 })),
        ("clip.add", json!({ "track": id("sung"), "recording": id("again"), "start": 8 })),
        ("clip.makeUnique", json!({ "id": id("clip") })),
        ("clip.move", json!({ "ids": [id("other")], "startBy": 4, "track": id("far") })),
        ("clip.move", json!({ "ids": [id("line")], "startBy": 4 })),
        ("clip.set", and(&clip, json!({ "id": id("clip"), "pattern": id("low") }))),
        ("clip.set", json!({ "id": id("line"), "recording": id("again") })),
        ("clip.set", json!({ "id": id("line"), "start": 8 })),
        ("clip.split", json!({ "id": id("clip"), "time": 4 })),
        ("edit.delete", json!({ "ids": [id("send")] })),
        ("edit.duplicate", json!({ "ids": [id("reverb")] })),
        ("edit.duplicate", json!({ "ids": [id("clip")] })),
        ("edit.duplicate", json!({ "ids": [id("line")] })),
        ("edit.duplicate", json!({ "ids": [id("first")] })),
        ("edit.duplicate", json!({ "ids": [id("rise")] })),
        ("edit.duplicate", json!({ "ids": [id("keys")] })),
        ("edit.duplicate", json!({ "ids": [id("verse")] })),
        (
            "effect.apply",
            json!({ "id": id("keys"), "before": id("delay"), "effect": { "kind": "delay", "enabled": true, "mix": 0.5, "params": { "time": 300 } } }),
        ),
        ("effect.move", json!({ "id": id("delay"), "before": id("reverb") })),
        ("effect.set", json!({ "id": id("delay"), "enabled": false, "mix": 0.5, "params": { "time": 300 } })),
        ("file.properties", json!({ "set": { "name": "Named" } })),
        ("instrument.change", json!({ "id": id("far"), "kind": "subtractive", "preset": "warmPad", "params": { "cutoff": 900 } })),
        ("instrument.change", json!({ "id": id("far"), "kind": "sampler", "recording": id("voice") })),
        ("instrument.set", json!({ "id": id("far"), "params": { "cutoff": 900 } })),
        ("instrument.set", json!({ "id": id("chops"), "recording": id("again") })),
        ("note.add", json!({ "pattern": id("rise"), "notes": [note] })),
        ("note.humanize", json!({ "pattern": id("rise"), "time": 0.05, "velocity": 0.2, "seed": 7 })),
        ("note.humanize", json!({ "ids": [id("first")], "seed": 7 })),
        ("note.move", json!({ "ids": [id("first")], "startBy": 0.5, "pitchBy": 12 })),
        ("note.quantize", json!({ "pattern": id("rise"), "grid": 0.5, "strength": 0.5, "ends": true })),
        ("note.quantize", json!({ "ids": [id("first")] })),
        ("note.set", json!({ "notes": [and(&note, json!({ "id": id("first") }))] })),
        ("pattern.add", json!({ "name": "New", "duration": 4, "swing": 0.5, "notes": [note] })),
        ("pattern.get", json!({ "id": id("rise"), "start": 0, "duration": 4, "offset": 0, "limit": 10 })),
        ("pattern.rename", json!({ "id": id("rise"), "name": "Named" })),
        ("pattern.set", json!({ "id": id("rise"), "duration": 8, "swing": 0.5 })),
        ("preset.list", json!({ "family": "effect", "kind": "reverb" })),
        ("recording.add", json!({ "name": "New", "data": STANDARD.encode(sound(3)), "mimeType": "audio/wav" })),
        ("recording.add", json!({ "name": "New", "path": "Sound.wav" })),
        // The song has this file already, as its host keeps it.
        ("recording.add", json!({ "name": "New", "asset": kept })),
        ("recording.rename", json!({ "id": id("voice"), "name": "Named" })),
        ("section.add", json!({ "name": "New", "start": 20, "duration": 8, "color": color, "fit": "repeat", "phrase": 4 })),
        ("section.move", json!({ "id": id("end"), "before": id("verse") })),
        ("section.rename", json!({ "id": id("end"), "name": "Named" })),
        ("section.set", json!({ "id": id("end"), "start": 20, "duration": 8, "color": color, "fit": "repeat", "phrase": 4 })),
        ("send.add", json!({ "track": id("far"), "submix": id("room"), "level": -6, "preFader": true })),
        ("send.set", json!({ "id": id("send"), "submix": id("hall"), "level": -6, "preFader": true })),
        ("song.fit", json!({ "duration": 14, "tempoChange": 0.03, "tolerance": 0.05, "ids": [id("verse")] })),
        ("song.measure", json!({ "start": 1, "duration": 1, "ids": [id("keys"), id("verse")] })),
        ("song.rename", json!({ "name": "Named" })),
        ("song.set", json!({ "tonic": "c", "scale": "major", "swing": 0.5, "swingGrid": "sixteenth", "sampleRate": 44_100 })),
        ("song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 4, "denominator": 4 }] })),
        ("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 100, "ramp": true }, { "start": 8, "bpm": 120 }] })),
        (
            "track.add",
            json!({ "name": "New", "kind": "instrument", "instrument": { "kind": "drums", "preset": "deepKit", "params": { "drive": 0.25 } }, "before": id("keys"), "output": id("room"), "volume": -3, "pan": 0.25, "color": color }),
        ),
        ("track.add", json!({ "name": "New", "instrument": { "kind": "sampler", "recording": id("voice") } })),
        ("track.move", json!({ "id": id("far"), "before": id("keys") })),
        ("track.rename", json!({ "id": id("far"), "name": "Named" })),
        ("track.set", json!({ "id": id("far"), "volume": -3, "pan": 0.25, "muted": false, "solo": true, "color": color, "output": id("room") })),
    ]
}

/// The members a schema lists, as paths: `notes.start`. Parameters of a sound are its own
/// (`params`), and a value's variants are the shared type's.
fn listed(schema: &Map<String, Value>, at: &str, out: &mut BTreeSet<String>) {
    for (name, node) in schema {
        let path = if at.is_empty() { name.clone() } else { format!("{at}.{name}") };
        let node = node.get("items").unwrap_or(node);
        if let Some(properties) = node.get("properties").and_then(Value::as_object) {
            listed(properties, &path, out);
        }
        out.insert(path);
    }
}

/// The members a call writes, as the same paths.
fn written(value: &Value, at: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(members) => {
            for (name, value) in members {
                let path = if at.is_empty() { name.clone() } else { format!("{at}.{name}") };
                written(value, &path, out);
                out.insert(path);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| written(item, at, out)),
        _ => {}
    }
}

/// `value` with a member no command has, once in each of its objects.
fn with_another(value: &Value) -> Vec<Value> {
    let mut all = Vec::new();
    match value {
        Value::Object(members) => {
            let mut one = members.clone();
            one.insert("nonsense".into(), json!(1));
            all.push(Value::Object(one));
            for (name, inner) in members {
                for changed in with_another(inner) {
                    let mut one = members.clone();
                    one.insert(name.clone(), changed);
                    all.push(Value::Object(one));
                }
            }
        }
        Value::Array(items) => {
            for changed in items.first().map(with_another).unwrap_or_default() {
                let mut one = items.clone();
                one[0] = changed;
                all.push(Value::Array(one));
            }
        }
        _ => {}
    }
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn each_member_listed_is_taken_and_another_is_refused_by_name() {
    let folder = Folder::new();
    let Made { bytes, ids } = made();
    let calls = calls(&ids);
    let commands = MusicDocument::create("Song.kmusic", 0, 0).unwrap().commands();
    // These take nothing from an agent, or a file: `agent.rs` imports one.
    let elsewhere = ["edit.undo", "edit.redo", "file.import"];
    for command in commands.iter().filter(|command| offered().contains(command.id.as_str()) && !elsewhere.contains(&command.id.as_str())) {
        let (mut has, mut given) = (BTreeSet::new(), BTreeSet::new());
        listed(command.schema.as_ref().unwrap().as_object().unwrap(), "", &mut has);
        calls.iter().filter(|(id, _)| *id == command.id).for_each(|(_, params)| written(params, "", &mut given));
        let left: Vec<&String> = has.difference(&given).collect();
        assert!(left.is_empty(), "{} lists what this test does not write: {left:?}", command.id);
    }
    for (command, params) in &calls {
        let path = folder.put(&bytes);
        let ran = folder.step(&path, command, params).await.unwrap_or_else(|error| panic!("{command} {params}: {error}"));
        assert_eq!(ran["completed"].as_array().map(Vec::len), Some(1), "{command}: {ran}");
        let path = folder.put(&bytes);
        for wrong in with_another(params) {
            let Err(refused) = folder.step(&path, command, &wrong).await else { panic!("{command} takes {wrong}") };
            assert!(refused.to_string().contains("nonsense"), "{command} {wrong}: {refused}");
        }
        assert!(std::fs::read(folder.at(&path)).unwrap() == bytes, "{command}: nothing was written");
    }
    folder.kits.shutdown().await;
}

fn pick(from: &Value, names: &[&str]) -> Map<String, Value> {
    names.iter().filter_map(|name| from.get(*name).map(|value| ((*name).to_owned(), value.clone()))).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_read_and_written_back_changes_nothing() {
    let folder = Folder::new();
    let path = folder.put(&made().bytes);
    let song = || (folder.open(&path).model().song().clone(), folder.open(&path).model().patterns().to_vec());
    let before = song();
    let read = folder.ok("music_inspect", json!({ "path": path })).await["details"].clone();
    let list = |of: &Value, name: &str| of[name].as_array().cloned().unwrap_or_default();
    let mut steps = vec![
        json!({ "command": "song.setTempo", "params": { "tempos": read["tempos"] } }),
        json!({ "command": "song.setMeter", "params": { "meters": read["meters"] } }),
        json!({ "command": "song.rename", "params": pick(&read, &["name"]) }),
        json!({ "command": "song.set", "params": pick(&read, &["tonic", "scale", "swing", "swingGrid", "sampleRate"]) }),
    ];
    for section in list(&read, "sections") {
        steps.push(json!({ "command": "section.set", "params": pick(&section, &["id", "start", "duration", "color", "fit", "phrase"]) }));
    }
    for track in list(&read, "tracks") {
        steps.push(json!({ "command": "track.set", "params": pick(&track, &["id", "volume", "pan", "muted", "solo", "color", "output"]) }));
        if let Some(params) = track["instrument"].get("params") {
            steps.push(json!({ "command": "instrument.set", "params": { "id": track["id"], "params": params } }));
        }
        if let Some(recording) = track["instrument"].get("recording") {
            steps.push(json!({ "command": "instrument.set", "params": { "id": track["id"], "recording": recording } }));
        }
        for effect in list(&track, "effects") {
            steps.push(json!({ "command": "effect.set", "params": pick(&effect, &["id", "enabled", "mix", "params"]) }));
        }
        for send in list(&track, "sends") {
            steps.push(json!({ "command": "send.set", "params": pick(&send, &["id", "level", "preFader", "submix"]) }));
        }
        for clip in list(&track, "clips") {
            let names = ["id", "start", "duration", "pattern", "recording", "sourceIn", "gain", "fadeIn", "fadeOut", "muted"];
            steps.push(json!({ "command": "clip.set", "params": pick(&clip, &names) }));
        }
        for automation in list(&track, "automations") {
            steps.push(
                json!({ "command": "automation.set", "params": { "id": track["id"], "param": automation["param"], "keys": automation["keys"] } }),
            );
        }
    }
    for pattern in list(&read, "patterns") {
        steps.push(json!({ "command": "pattern.set", "params": pick(&pattern, &["id", "duration", "swing"]) }));
        let get = folder.step(&path, "pattern.get", &json!({ "id": pattern["id"] })).await.unwrap();
        steps.push(json!({ "command": "note.set", "params": { "notes": get["completed"][0]["result"]["notes"] } }));
    }
    for recording in list(&read, "recordings") {
        steps.push(json!({ "command": "recording.rename", "params": pick(&recording, &["id", "name"]) }));
    }
    let written = steps.iter().map(|step| step["command"].as_str().unwrap()).collect::<BTreeSet<_>>();
    for command in ["section.set", "effect.set", "send.set", "clip.set", "automation.set", "note.set", "recording.rename"] {
        assert!(written.contains(command), "the read tells what {command} writes: {read}");
    }
    folder.ok("music_run", json!({ "path": path, "steps": steps })).await;
    assert_eq!(song(), before);
    folder.kits.shutdown().await;
}

fn corpus() -> Vec<(String, Vec<u8>)> {
    let conformance = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let entries = std::fs::read_dir(conformance).unwrap().map(|entry| entry.unwrap().path());
    let songs: Vec<_> = entries
        .filter(|path| path.extension().is_some_and(|extension| extension == "kmusic"))
        .map(|path| (path.file_name().unwrap().to_str().unwrap().to_owned(), std::fs::read(&path).unwrap()))
        .collect();
    assert!(songs.len() >= 23, "{}", songs.len());
    songs
}

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_a_basis_are_taken_by_every_song() {
    let folder = Folder::new();
    for (name, bytes) in corpus() {
        std::fs::write(folder.at(&name), &bytes).unwrap();
        let mut revision = folder.ok("music_inspect", json!({ "path": name })).await["revision"].clone();
        for round in 0..2 {
            let steps = json!([
                { "command": "track.add", "params": { "name": format!("New {round}"), "instrument": { "kind": "bass" } }, "as": "new" },
                { "command": "track.set", "params": { "id": "$new", "volume": -6 } }
            ]);
            let ran = folder.ok("music_run", json!({ "path": name, "basis": revision, "steps": steps })).await;
            assert_eq!(ran["completed"].as_array().map(Vec::len), Some(2), "{name}, round {round}: {ran}");
            revision = ran["revision"].clone();
        }
    }
    folder.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_saved_without_a_change_is_the_same_file() {
    let folder = Folder::new();
    for (name, bytes) in corpus() {
        std::fs::write(folder.at(&name), &bytes).unwrap();
        folder.step(&name, "file.properties", &json!({})).await.unwrap();
        let measured = folder.step(&name, "song.measure", &json!({ "duration": 0.5 })).await;
        let silent = ["check-unplayable-song.kmusic", "check-missing-recording.kmusic"];
        assert_eq!(measured.is_ok(), !silent.contains(&name.as_str()), "{name}: {measured:?}");
        assert!(std::fs::read(folder.at(&name)).unwrap() == bytes, "{name}");
    }
    folder.kits.shutdown().await;
}

type Theirs = (&'static str, Value);

/// What another did to the song since it was read, that a write is about: for each call of a command in
/// [`calls`], in that order, what it is about. The commands that are left out make something new out of
/// nothing there.
fn against(ids: &BTreeMap<&'static str, Value>) -> BTreeMap<&'static str, Vec<Vec<Theirs>>> {
    let id = |name: &str| ids[name].clone();
    let bar = 4 * QUARTER;
    let gone = |name: &str| ("edit.delete", json!({ "ids": [ids[name].clone()] }));
    let one = |command: &'static str, params: Value| vec![vec![(command, params)]];
    let tempo = || ("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 121 }] }));
    let longer = || ("pattern.set", json!({ "id": id("rise"), "duration": 2 * bar }));
    let clip = |name: &str, field: &str, value: Value| ("clip.set", json!({ "id": id(name), field: value }));
    let note = |name: &str, field: &str, value: Value| ("note.set", json!({ "notes": [{ "id": id(name), field: value }] }));
    BTreeMap::from([
        ("automation.set", one("automation.set", json!({ "id": id("keys"), "param": "pan", "keys": [{ "time": 0, "value": 1 }] }))),
        ("clip.add", vec![vec![gone("keys")], vec![gone("sung"), gone("again")], vec![longer(), gone("far")], vec![tempo(), gone("again")]]),
        ("clip.makeUnique", vec![vec![clip("clip", "pattern", id("low"))]]),
        ("clip.move", vec![vec![clip("other", "start", json!(6 * bar)), gone("far")], vec![tempo(), clip("line", "start", json!(QUARTER))]]),
        (
            "clip.set",
            vec![
                vec![clip("clip", "duration", json!(bar))],
                vec![gone("again"), clip("line", "gain", json!(-3))],
                vec![tempo(), clip("line", "sourceIn", json!(QUARTER))],
            ],
        ),
        ("clip.split", vec![vec![clip("clip", "start", json!(QUARTER)), longer()]]),
        ("edit.delete", one("send.set", json!({ "id": id("send"), "level": -3 }))),
        (
            "edit.duplicate",
            vec![
                vec![("effect.set", json!({ "id": id("reverb"), "mix": 0.25 }))],
                vec![clip("clip", "gain", json!(-3))],
                vec![tempo(), clip("line", "gain", json!(-3))],
                vec![note("first", "pitch", json!(72))],
                vec![note("first", "pitch", json!(72)), longer()],
                vec![clip("clip", "gain", json!(-3)), ("effect.set", json!({ "id": id("delay"), "mix": 0.25 })), gone("send")],
                vec![
                    tempo(),
                    longer(),
                    clip("deep", "gain", json!(-3)),
                    ("section.set", json!({ "id": id("end"), "start": 6 * bar })),
                    ("section.add", json!({ "name": "Theirs", "start": 8 * bar, "duration": bar })),
                    ("automation.set", json!({ "id": id("keys"), "param": "volume", "keys": [{ "time": 0, "value": -6 }] })),
                ],
            ],
        ),
        ("effect.apply", vec![vec![gone("keys")]]),
        ("effect.move", vec![vec![gone("reverb")]]),
        ("effect.set", one("effect.set", json!({ "id": id("delay"), "mix": 0.25 }))),
        ("file.properties", one("song.rename", json!({ "name": "Theirs" }))),
        (
            "instrument.change",
            vec![
                vec![("instrument.change", json!({ "id": id("far"), "kind": "drums" }))],
                vec![("instrument.set", json!({ "id": id("far"), "params": { "cutoff": 300 } }))],
            ],
        ),
        (
            "instrument.set",
            vec![
                vec![("instrument.set", json!({ "id": id("far"), "params": { "cutoff": 300 } }))],
                vec![gone("again"), ("instrument.set", json!({ "id": id("chops"), "params": { "root": 48 } }))],
            ],
        ),
        ("note.add", vec![vec![gone("rise")]]),
        (
            "note.humanize",
            vec![
                vec![note("first", "velocity", json!(0.3))],
                vec![longer(), note("second", "pitch", json!(60)), note("first", "velocity", json!(0.3))],
            ],
        ),
        ("note.move", vec![vec![note("first", "start", json!(2 * QUARTER))]]),
        ("note.quantize", vec![vec![note("first", "start", json!(100))], vec![longer(), note("first", "start", json!(100))]]),
        ("note.set", vec![vec![note("first", "pitch", json!(72))]]),
        ("pattern.rename", one("pattern.rename", json!({ "id": id("rise"), "name": "Theirs" }))),
        ("pattern.set", vec![vec![longer()]]),
        ("recording.rename", one("recording.rename", json!({ "id": id("voice"), "name": "Theirs" }))),
        ("section.move", one("section.set", json!({ "id": id("end"), "duration": 2 * bar }))),
        ("section.rename", one("section.rename", json!({ "id": id("end"), "name": "Theirs" }))),
        ("section.set", one("section.set", json!({ "id": id("end"), "duration": 3 * bar }))),
        ("send.add", vec![vec![gone("room")]]),
        ("send.set", one("send.set", json!({ "id": id("send"), "level": -3 }))),
        ("song.fit", vec![vec![tempo()]]),
        ("song.rename", one("song.rename", json!({ "name": "Theirs" }))),
        ("song.set", one("song.set", json!({ "swing": 0.25 }))),
        ("song.setMeter", one("song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 2, "denominator": 2 }] }))),
        ("song.setTempo", one("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 90 }] }))),
        ("track.move", vec![vec![gone("keys")]]),
        ("track.rename", one("track.rename", json!({ "id": id("far"), "name": "Theirs" }))),
        ("track.set", one("track.set", json!({ "id": id("far"), "volume": -20 }))),
    ])
}

/// Another writes to the file as it lies in the folder.
fn meanwhile(folder: &Folder, path: &str, (command, params): &(&str, Value)) {
    let mut doc = folder.open(path);
    if *command == "edit.delete" && params["ids"][0].as_str().unwrap().starts_with("pattern:") {
        // A pattern goes only when nothing plays it.
        let plays = |clip: &&kition_music_kdm::Clip| clip.pattern.as_ref().is_some_and(|pattern| params["ids"][0] == format!("pattern:{pattern}"));
        let clips: Vec<String> =
            doc.model().song().tracks.iter().flat_map(|track| &track.clips).filter(plays).map(|clip| format!("clip:{}", clip.id)).collect();
        doc.execute("edit.delete", json!({ "ids": clips })).unwrap();
    }
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"));
    std::fs::write(folder.at(path), doc.save(None).unwrap()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_with_a_basis_gives_way_to_what_another_changed() {
    let folder = Folder::new();
    let Made { bytes, ids } = made();
    let against = against(&ids);
    let new_only: BTreeSet<&str> = ["edit.undo", "edit.redo", "file.import", "pattern.add", "recording.add", "section.add", "track.add"].into();
    let covered: BTreeSet<&str> = against.keys().copied().chain(new_only).collect();
    assert_eq!(covered, WRITES.into());
    for (command, theirs) in &against {
        assert_eq!(calls(&ids).iter().filter(|(called, _)| called == command).count(), theirs.len(), "{command}: each of its calls has its own");
        assert!(theirs.iter().all(|form| !form.is_empty()), "{command}: a call that nothing is tried against");
    }
    let mut wrong = Vec::new();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (command, params) in calls(&ids).into_iter().filter(|(command, _)| !READS.contains(command)) {
        let form = seen.entry(command).or_default();
        *form += 1;
        let run = |path: &str, basis: &Value| json!({ "path": path, "basis": basis, "steps": [{ "command": command, "params": params }] });
        for theirs in against.get(command).and_then(|forms| forms.get(*form - 1)).into_iter().flatten() {
            let path = folder.put(&bytes);
            let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
            meanwhile(&folder, &path, theirs);
            let held = std::fs::read(folder.at(&path)).unwrap();
            match folder.call("music_run", run(&path, &basis)).await {
                Ok(ran) => wrong.push(format!("{command} {params} runs over {theirs:?}: {ran}")),
                Err(refused) if !refused.to_string().contains("conflict") => wrong.push(format!("{command} {params} against {theirs:?}: {refused}")),
                Err(_) if std::fs::read(folder.at(&path)).unwrap() != held => wrong.push(format!("{command} {params}: the file changed")),
                Err(_) => {}
            }
        }
        // Something else, on a track and a pattern the call does not name.
        let path = folder.put(&bytes);
        let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
        meanwhile(&folder, &path, &("track.rename", json!({ "id": ids["hall"], "name": "Theirs" })));
        match folder.call("music_run", run(&path, &basis)).await {
            Ok(_) if folder.open(&path).model().song().tracks.iter().any(|track| track.name == "Theirs") => {}
            Ok(ran) => wrong.push(format!("{command} {params} takes their change back: {ran}")),
            Err(refused) => wrong.push(format!("{command} {params} beside their change: {refused}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    folder.kits.shutdown().await;
}

/// A write rests on what it needs and no more: one that leaves the starts where they are does not mind how long
/// a pattern is or how fast the song goes, and says no conflict.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_goes_through_beside_what_it_does_not_need() {
    let folder = Folder::new();
    let Made { bytes, ids } = made();
    let id = |name: &str| ids[name].clone();
    let longer = || ("pattern.set", json!({ "id": id("rise"), "duration": 8 * QUARTER, "swing": 0.5 }));
    let higher = || ("note.set", json!({ "notes": [{ "id": id("second"), "pitch": 65 }] }));
    let faster = || ("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 150 }] }));
    let louder = |mut params: Value| {
        params.as_object_mut().unwrap().extend(json!({ "time": 0, "velocity": 0.5, "seed": 7 }).as_object().unwrap().clone());
        ("note.humanize", params)
    };
    // Each with whether it goes through beside what another did meanwhile.
    let cases = [
        (louder(json!({ "ids": [id("first")] })), vec![longer(), higher()], true),
        (louder(json!({ "ids": [id("second")] })), vec![higher()], false),
        (louder(json!({ "pattern": id("rise") })), vec![longer(), ("pattern.rename", json!({ "id": id("rise"), "name": "Theirs" }))], true),
        (louder(json!({ "pattern": id("rise") })), vec![("note.set", json!({ "notes": [{ "id": id("second"), "velocity": 0.2 }] }))], false),
        (("clip.set", json!({ "id": id("line"), "start": 0, "gain": -3 })), vec![faster()], true),
        (("clip.set", json!({ "id": id("line"), "start": 1, "gain": -3 })), vec![faster()], false),
        (("clip.move", json!({ "ids": [id("line")], "startBy": 0 })), vec![faster()], true),
        (("clip.move", json!({ "ids": [id("line")], "startBy": 1 })), vec![faster()], false),
    ];
    for ((command, params), theirs, goes) in &cases {
        for theirs in theirs {
            let path = folder.put(&bytes);
            let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
            meanwhile(&folder, &path, theirs);
            let run = json!({ "path": path, "basis": basis, "steps": [{ "command": command, "params": params }] });
            match folder.call("music_run", run).await {
                Ok(_) => assert!(goes, "{command} {params} runs over {theirs:?}"),
                Err(refused) => assert!(!goes && refused.to_string().contains("conflict"), "{command} {params} beside {theirs:?}: {refused}"),
            }
        }
    }
    folder.kits.shutdown().await;
}

/// What moves all the music rewrites each clip and each automation, or drops it: whatever another did
/// to one of them meanwhile, or put beside them, is not written over.
#[tokio::test(flavor = "multi_thread")]
async fn moving_the_music_gives_way_to_what_another_did_to_it() {
    let folder = Folder::new();
    let Made { bytes, ids } = made();
    let bar = 4 * QUARTER;
    let id = |name: &str| ids[name].clone();
    // More beside it than is looked through for what holds what.
    let mut doc = MusicDocument::open("Many.kmusic", &bytes).unwrap();
    let mut spare = Value::Null;
    for n in 0..220 {
        spare = doc.execute("pattern.add", json!({ "name": format!("Spare {n}"), "duration": bar })).unwrap()["id"].clone();
    }
    let bytes = doc.save(None).unwrap();
    let moves = [("song.fit", json!({ "duration": 6, "tempoChange": 0.03 })), ("section.move", json!({ "id": id("end"), "before": id("verse") }))];
    let theirs = [
        ("clip.set", json!({ "id": id("clip"), "gain": -3 })),
        ("clip.set", json!({ "id": id("deep"), "muted": true })),
        ("clip.add", json!({ "track": id("far"), "pattern": id("rise"), "start": 4 * bar, "duration": bar })),
        ("edit.delete", json!({ "ids": [id("other")] })),
        ("automation.set", json!({ "id": id("keys"), "param": "volume", "keys": [{ "time": 0, "value": -6 }] })),
        ("automation.set", json!({ "id": id("delay"), "param": "mix", "keys": [{ "time": bar, "value": 0.5 }] })),
        ("automation.set", json!({ "id": id("bass"), "param": "cutoff", "keys": [{ "time": bar, "value": 500 }] })),
        ("pattern.set", json!({ "id": id("rise"), "duration": 2 * bar })),
        ("track.add", json!({ "name": "Theirs", "instrument": { "kind": "drums" } })),
    ];
    let mut wrong = Vec::new();
    for (command, params) in &moves {
        for theirs in &theirs {
            let path = folder.put(&bytes);
            let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
            meanwhile(&folder, &path, theirs);
            let held = std::fs::read(folder.at(&path)).unwrap();
            let run = json!({ "path": path, "basis": basis, "steps": [{ "command": command, "params": params }] });
            match folder.call("music_run", run).await {
                Ok(_) => wrong.push(format!("{command} runs over {theirs:?}")),
                Err(refused) if !refused.to_string().contains("conflict") => wrong.push(format!("{command} against {theirs:?}: {refused}")),
                Err(_) if std::fs::read(folder.at(&path)).unwrap() != held => wrong.push(format!("{command}: the file changed")),
                Err(_) => {}
            }
        }
        // A pattern nothing plays is not moved.
        let path = folder.put(&bytes);
        let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
        meanwhile(&folder, &path, &("pattern.set", json!({ "id": spare, "duration": 2 * bar })));
        let run = json!({ "path": path, "basis": basis, "steps": [{ "command": command, "params": params }] });
        if let Err(refused) = folder.call("music_run", run).await {
            wrong.push(format!("{command} beside a pattern nothing plays: {refused}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    folder.kits.shutdown().await;
}

/// The agent's own last step, with a basis: taken back unless another wrote over it.
#[tokio::test(flavor = "multi_thread")]
async fn an_undo_with_a_basis_gives_way_too() {
    let folder = Folder::new();
    let Made { bytes, ids } = made();
    for (name, taken) in [("hall", true), ("far", false)] {
        let path = folder.put(&bytes);
        folder.step(&path, "track.set", &json!({ "id": ids["far"], "volume": -9 })).await.unwrap();
        let basis = folder.ok("music_inspect", json!({ "path": path })).await["revision"].clone();
        meanwhile(&folder, &path, &("track.set", json!({ "id": ids[name], "volume": -20 })));
        let undone = folder.call("music_run", json!({ "path": path, "basis": basis, "steps": [{ "command": "edit.undo" }] })).await;
        assert_eq!(undone.is_ok(), taken, "{name}: {undone:?}");
        let volume = folder.open(&path).model().song().tracks.iter().find(|track| track.name == "Far").unwrap().volume;
        assert_eq!(volume, if taken { 0.0 } else { -20.0 }, "{name}");
        if let Err(refused) = undone {
            assert!(refused.to_string().contains("conflict"), "{refused}");
        }
    }
    folder.kits.shutdown().await;
}

#[test]
fn each_command_is_offered_or_a_shared_one_that_is_not() {
    let doc = MusicDocument::create("Song.kmusic", 0, 0).unwrap();
    let has: BTreeSet<String> = doc.commands().into_iter().map(|command| command.id).collect();
    let editor = EDITOR.map(|(command, _)| command);
    assert_eq!(has, offered().into_iter().chain(SHARED).chain(editor).map(str::to_owned).collect(), "a new command is put in one of the lists above");
    let manifest: Value = serde_json::from_str(kition_music::MANIFEST).unwrap();
    let kept: Vec<&String> = manifest["agent"]["editorOnly"].as_object().unwrap().keys().collect();
    assert_eq!(kept, editor, "what is kept for the editor is tested here (T4)");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_kept_for_the_editor_names_what_an_agent_uses() {
    let folder = Folder::new();
    let path = folder.put(&made().bytes);
    let held = std::fs::read(folder.at(&path)).unwrap();
    for (command, tool) in EDITOR {
        let steps = json!({ "steps": [{ "command": "song.rename", "params": { "name": "Other" } }] });
        let refused = folder.step(&path, command, &steps).await.unwrap_err();
        assert!(refused.to_string().contains(tool), "{command}: {refused}");
        assert_eq!(std::fs::read(folder.at(&path)).unwrap(), held, "{command}: the file changed");
    }
    folder.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_command_names_the_tool_that_does_it() {
    let folder = Folder::new();
    let path = folder.put(&made().bytes);
    for (command, tool) in [("file.inspect", "music_inspect"), ("file.render", "music_inspect"), ("file.export", "music_export")] {
        let refused = folder.step(&path, command, &json!({})).await.unwrap_err();
        assert!(refused.to_string().contains(tool), "{command}: {refused}");
    }
    folder.kits.shutdown().await;
}

/// regressions/issue-create-takes-no-size: a song has no size of its own, so `music_create` lists no
/// `size` and refuses one (`agent.createSize: false`); it took one and made the same file.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_song_takes_no_size() {
    let folder = Folder::new();
    let create = tools::offered(&folder.kits).into_iter().find(|tool| tool.name == "music_create").unwrap();
    assert!(create.input_schema["properties"].get("size").is_none(), "{}", create.input_schema);
    let refused = folder.call("music_create", json!({ "path": "Wide.kmusic", "size": { "width": 1280, "height": 720 } })).await.unwrap_err();
    let said = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("no size of their own") && said.contains("Nothing was created"), "{refused}");
    assert!(!folder.at("Wide.kmusic").exists());
    folder.ok("music_create", json!({ "path": "Wide.kmusic" })).await;
    folder.kits.shutdown().await;
}
