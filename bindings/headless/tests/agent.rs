//! The kit as an agent uses it: Kition's tools, the real `kition-music` process, files in a folder.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kit_host::{HeadlessKit, LaunchOptions};
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

struct Folder {
    dir: tempfile::TempDir,
    kits: KitManager,
}

impl Folder {
    fn new() -> Folder {
        let dir = tempfile::tempdir().unwrap();
        let definition = KitDefinition::from_manifest_text(kition_music::MANIFEST).unwrap();
        let program = PathBuf::from(env!("CARGO_BIN_EXE_kition-music"));
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(definition, Some(program))]);
        Folder { dir, kits }
    }

    async fn call(&self, tool: &str, input: Value) -> Result<Value, Value> {
        match tools::call_as(&self.kits, tool, &input, CallOptions::default(), "agent-test").await {
            Some(Ok(answer)) => Ok(answer.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("there is no {tool}"),
        }
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, input).await.unwrap_or_else(|error| panic!("{tool}: {error}"))
    }

    fn song(&self, name: &str) -> MusicDocument {
        MusicDocument::open(name, &std::fs::read(self.dir.path().join(name)).unwrap()).unwrap()
    }
}

/// Beats and seconds are written as people say them, `4` a whole note and `2.5` seconds; the engine
/// and the file have whole units.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_writes_a_song_in_quarter_notes() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let steps = json!([
        { "command": "song.setTempo", "params": { "tempos": [{ "start": 0, "bpm": 120 }] } },
        { "command": "track.add", "params": { "name": "Keys", "instrument": { "kind": "electricPiano" } }, "as": "keys" },
        { "command": "pattern.add", "params": { "name": "Rise", "duration": 4, "notes": [
            { "start": 0, "duration": 1, "pitch": 60 }, { "start": 1.5, "duration": 0.5, "pitch": 64 }, { "start": 2, "duration": 2, "pitch": 67 }
        ] }, "as": "rise" },
        { "command": "clip.add", "params": { "track": "$keys", "pattern": "$rise", "start": 0, "duration": 16 } }
    ]);
    folder.ok("music_run", json!({ "path": "Rain.kmusic", "steps": steps })).await;
    let song = folder.song("Rain.kmusic");
    let notes: Vec<i64> = song.model().patterns()[0].notes.iter().map(|note| note.start.units()).collect();
    assert_eq!(notes, [0, 15_120, 20_160]);

    let read = folder.ok("music_inspect", json!({ "path": "Rain.kmusic" })).await["details"].clone();
    // Sixteen quarters at 120 are 8 seconds.
    assert_eq!((&read["end"], &read["duration"], &read["bars"]), (&json!(16), &json!(8), &json!(4)), "{read}");
    assert_eq!((&read["patterns"][0]["duration"], &read["tracks"][0]["clips"][0]["duration"]), (&json!(4), &json!(16)));
    let pattern = read["patterns"][0]["id"].clone();
    let get = json!([{ "command": "pattern.get", "params": { "id": pattern, "start": 1.5 } }]);
    let got = folder.ok("music_run", json!({ "path": "Rain.kmusic", "steps": get })).await;
    let notes = &got["completed"][0]["result"]["notes"];
    assert_eq!((&notes[0]["start"], &notes[0]["duration"], &notes[1]["start"]), (&json!(1.5), &json!(0.5), &json!(2)), "{got}");

    let drawn = folder.ok("music_inspect", json!({ "path": "Rain.kmusic", "preview": true, "target": { "objectId": pattern } })).await;
    assert!(drawn.to_string().contains("png"), "{drawn}");

    // The files beside it: the song as MIDI, read back into a new song.
    folder.ok("music_export", json!({ "path": "Rain.kmusic", "to": "Rain.mid" })).await;
    folder.ok("music_create", json!({ "path": "Again.kmusic" })).await;
    let import = json!([{ "command": "file.import", "params": { "path": "Rain.mid" } }]);
    folder.ok("music_run", json!({ "path": "Again.kmusic", "steps": import })).await;
    assert_eq!(folder.song("Again.kmusic").model().patterns()[0].notes.len(), 12);
    folder.kits.shutdown().await;
}

/// The tools cut an answer that is too long and say so (`truncated`): none of these is.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_every_sound_there_is() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let list = async |params: Value| {
        let ran = folder.ok("music_run", json!({ "path": "Rain.kmusic", "steps": [{ "command": "preset.list", "params": params }] })).await;
        assert!(ran["completed"][0].get("truncated").is_none(), "{params}: {ran}");
        ran["completed"][0]["result"].clone()
    };
    let all = list(json!({})).await;
    let kinds: Vec<&Value> =
        ["instruments", "effects"].iter().flat_map(|family| all[family].as_array().unwrap()).map(|sound| &sound["kind"]).collect();
    assert!(kinds.len() >= 15 && kinds.contains(&&json!("reverb")), "{kinds:?}");
    for kind in kinds {
        let one = list(json!({ "kind": kind })).await;
        assert!(one.to_string().contains("\"default\""), "{one}");
    }
    folder.kits.shutdown().await;
}

/// An agent cannot listen, so it reads numbers; and what it writes for a film is a WAV file, or one
/// for each track.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_measures_a_song_and_exports_its_sound() {
    let folder = Folder::new();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/public/sample/Sample.kmusic");
    std::fs::copy(sample, folder.dir.path().join("Lights.kmusic")).unwrap();
    let measure = json!([{ "command": "song.measure", "params": { "start": 8, "duration": 4 } }]);
    let ran = folder.ok("music_run", json!({ "path": "Lights.kmusic", "steps": measure })).await;
    let told = &ran["completed"][0]["result"];
    assert_eq!((&told["start"], &told["duration"]), (&json!(8), &json!(4)), "seconds: {told}");
    assert!(
        (-40.0..-10.0).contains(&told["loudness"].as_f64().unwrap()) && told["tracks"].as_array().is_some_and(|tracks| tracks.len() == 5),
        "{told}"
    );

    let bits = |name: &str| std::fs::read(folder.dir.path().join(name)).unwrap()[34];
    folder.ok("music_export", json!({ "path": "Lights.kmusic", "to": "Lights.wav" })).await;
    folder.ok("music_export", json!({ "path": "Lights.kmusic", "to": "Small.wav", "options": { "bitDepth": 16 } })).await;
    assert_eq!((bits("Lights.wav"), bits("Small.wav")), (24, 16));
    // The same files the engine makes by itself and the page's dialog writes (`conformance/expected`).
    let expected = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/expected/sound.json");
    let expected: Value = serde_json::from_slice(&std::fs::read(expected).unwrap()).unwrap();
    for (name, depth) in [("Lights.wav", "24"), ("Small.wav", "16")] {
        let bytes = std::fs::read(folder.dir.path().join(name)).unwrap();
        let digest = bytes.iter().fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193));
        assert_eq!(json!({ "bytes": bytes.len(), "fnv1a": format!("{digest:08x}") }), expected["Sample.kmusic"][depth], "{name}");
    }
    let stems = folder.ok("music_export", json!({ "path": "Lights.kmusic", "to": "Stems.wav", "options": { "stems": true } })).await;
    let files = stems["files"].as_array().unwrap();
    assert_eq!(files.len(), 5, "{stems}");
    for (file, track) in files.iter().zip(["Drums", "Bass", "Keys", "Lead", "Room"]) {
        let path = file["path"].as_str().unwrap();
        assert!(path.contains(track) && path.ends_with(".wav") && bits(path) == 24, "{stems}");
    }
    folder.kits.shutdown().await;
}

/// Of a song with very many tracks an answer is cut and says so; the rest is read by naming them.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_measures_every_track_of_a_large_song() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Large.kmusic" })).await;
    let mut steps = vec![
        json!({ "command": "pattern.add", "params": { "name": "Hit", "duration": 1, "notes": [{ "start": 0, "duration": 0.5, "pitch": 60 }] }, "as": "hit" }),
    ];
    for at in 0..60 {
        let name = format!("t{at}");
        steps.push(
            json!({ "command": "track.add", "params": { "name": format!("Track {at}"), "instrument": { "kind": "electricPiano" } }, "as": name }),
        );
        steps.push(json!({ "command": "clip.add", "params": { "track": format!("${name}"), "pattern": "$hit", "start": 0, "duration": 1 } }));
    }
    // A run takes at most 50 steps.
    let (first, rest) = steps.split_at(1 + 2 * 24);
    for steps in std::iter::once(first).chain(rest.chunks(2 * 24)) {
        let mut steps = steps.to_vec();
        if steps[0]["command"] == "track.add" {
            let pattern = folder.song("Large.kmusic").model().patterns()[0].id.as_str().to_owned();
            steps
                .iter_mut()
                .filter(|step| step["command"] == "clip.add")
                .for_each(|step| step["params"]["pattern"] = json!(format!("pattern:{pattern}")));
        }
        folder.ok("music_run", json!({ "path": "Large.kmusic", "steps": steps })).await;
    }
    let ids: Vec<String> =
        folder.song("Large.kmusic").model().tracks.iter().skip(40).take(20).map(|track| format!("track:{}", track.id.as_str())).collect();
    let measure = async |params: Value| {
        let ran = folder.ok("music_run", json!({ "path": "Large.kmusic", "steps": [{ "command": "song.measure", "params": params }] })).await;
        ran["completed"][0].clone()
    };
    assert!(measure(json!({})).await.get("truncated").is_some(), "sixty tracks are more than one answer holds");
    let some = measure(json!({ "ids": ids })).await;
    assert!(some.get("truncated").is_none(), "{some}");
    let told: Vec<&str> = some["result"]["tracks"].as_array().unwrap().iter().map(|track| track["id"].as_str().unwrap()).collect();
    assert_eq!(told, ids);
    folder.kits.shutdown().await;
}

/// An audio file: half a second of a tone and as much silence.
fn tone() -> Vec<u8> {
    tone_of(440.0)
}

fn tone_of(hertz: f64) -> Vec<u8> {
    let sample = |at: u32| if at < 24_000 { (12_000.0 * (f64::from(at) * hertz / 48_000.0 * std::f64::consts::TAU).sin()) as i16 } else { 0 };
    let data: Vec<u8> = (0..48_000).flat_map(|at| sample(at).to_le_bytes()).collect();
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

/// An audio file beside the song goes into it: the song's file carries it, so it is heard wherever that
/// goes, and without it the check says so.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_brings_in_an_audio_file() {
    let folder = Folder::new();
    std::fs::write(folder.dir.path().join("Voice.wav"), tone()).unwrap();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let steps = json!([
        { "command": "recording.add", "params": { "name": "Voice", "path": "Voice.wav" }, "as": "voice" },
        { "command": "track.add", "params": { "name": "Voice", "kind": "audio" }, "as": "sung" },
        { "command": "clip.add", "params": { "track": "$sung", "recording": "$voice", "start": 2 } },
        { "command": "track.add", "params": { "name": "Chops", "instrument": { "kind": "sampler", "recording": "$voice", "params": { "root": 69 } } }, "as": "chops" },
        { "command": "pattern.add", "params": { "name": "Two", "duration": 4, "notes": [{ "start": 0, "duration": 0.5, "pitch": 69 }, { "start": 2, "duration": 0.5, "pitch": 76 }] }, "as": "two" },
        { "command": "clip.add", "params": { "track": "$chops", "pattern": "$two", "start": 4 } },
        { "command": "song.measure" }
    ]);
    let ran = folder.ok("music_run", json!({ "path": "Rain.kmusic", "steps": steps })).await;
    let results: Vec<&Value> = ran["completed"].as_array().unwrap().iter().map(|step| &step["result"]).collect();
    assert_eq!((&results[0]["duration"], &results[0]["added"]), (&json!(1), &json!(true)), "seconds: {ran}");
    let measured = results[6];
    let loud = |at: usize| measured["tracks"][at]["loudness"].as_f64().unwrap_or(-99.0);
    assert!(loud(0) > -30.0 && loud(1) > -40.0, "{measured}");

    let read = folder.ok("music_inspect", json!({ "path": "Rain.kmusic" })).await["details"].clone();
    let recording = &read["recordings"][0];
    assert_eq!(
        (&recording["name"], &recording["duration"], &recording["clips"], &recording["samplers"]),
        (&json!("Voice"), &json!(1), &json!(1), &json!(1))
    );
    assert_eq!((&recording["asset"]["mime"], &recording["asset"]["name"]), (&json!("audio/wav"), &json!("Voice.wav")), "{recording}");
    assert!(recording.get("missing").is_none());
    // At 120 beats a minute a second is two quarter notes.
    let clip = read["tracks"].as_array().unwrap().iter().find(|track| track["name"] == "Voice").unwrap()["clips"][0].clone();
    assert_eq!((&clip["start"], &clip["duration"], &clip["recording"]), (&json!(2), &json!(2), &recording["id"]));

    // Elsewhere, without the file it came from.
    std::fs::remove_file(folder.dir.path().join("Voice.wav")).unwrap();
    std::fs::rename(folder.dir.path().join("Rain.kmusic"), folder.dir.path().join("Moved.kmusic")).unwrap();
    folder.ok("music_export", json!({ "path": "Moved.kmusic", "to": "Moved.wav" })).await;
    let errors = async |path: &str| {
        let found = folder.ok("music_check", json!({ "path": path })).await["diagnostics"].clone();
        found.as_array().unwrap().iter().filter(|found| found["severity"] == "error").cloned().collect::<Vec<_>>()
    };
    assert!(errors("Moved.kmusic").await.is_empty());
    let missing = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/check-missing-recording.kmusic");
    std::fs::copy(missing, folder.dir.path().join("Missing.kmusic")).unwrap();
    assert_eq!(errors("Missing.kmusic").await[0]["code"], "music.missing-recording");
    let refused = folder.call("music_export", json!({ "path": "Missing.kmusic", "to": "Missing.wav" })).await.unwrap_err();
    assert!(refused.to_string().contains("Voice") && refused.to_string().contains("recording.add"), "{refused}");
    let notes = folder.ok("music_export", json!({ "path": "Missing.kmusic", "to": "Missing.mid" })).await;
    let warned = notes["warnings"].to_string();
    assert!(warned.contains("notes only") && warned.contains("Voice"), "an agent is told what a MIDI file leaves out: {notes}");
    folder.kits.shutdown().await;
}

/// An agent names a file from the workspace, whatever folder the song is in, as it names the song; a file of
/// the workspace by its whole path is that file too. What is refused says the same rule.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_names_a_file_from_the_workspace() {
    let folder = Folder::new();
    for name in ["sub/deep", "other"] {
        std::fs::create_dir_all(folder.dir.path().join(name)).unwrap();
    }
    for (name, hertz) in [("top.wav", 300.0), ("sub/in.wav", 400.0), ("other/far.wav", 500.0), ("sub/deep/low.wav", 600.0), ("whole.wav", 700.0)] {
        std::fs::write(folder.dir.path().join(name), tone_of(hertz)).unwrap();
    }
    let whole = folder.dir.path().join("whole.wav").to_string_lossy().into_owned();
    for song in ["a.kmusic", "sub/b.kmusic", "sub/deep/c.kmusic"] {
        folder.ok("music_create", json!({ "path": song })).await;
        let given = ["top.wav", "sub/in.wav", "other/far.wav", "sub/deep/low.wav", &whole];
        let steps: Vec<Value> = given.iter().map(|path| json!({ "command": "recording.add", "params": { "name": "Voice", "path": path } })).collect();
        let ran = folder.ok("music_run", json!({ "path": song, "steps": steps })).await;
        assert!(ran["completed"].as_array().unwrap().iter().all(|step| step["result"]["added"] == true), "{song}: {ran}");
        let model = folder.song(song);
        let names: Vec<&str> = model.model().recordings.iter().filter_map(|recording| recording.asset.name.as_deref()).collect();
        assert_eq!(names, ["top.wav", "in.wav", "far.wav", "low.wav", "whole.wav"], "{song}");

        folder.ok("music_run", json!({ "path": song, "steps": [
            { "command": "track.add", "params": { "name": "Keys", "instrument": { "kind": "piano" } }, "as": "keys" },
            { "command": "pattern.add", "params": { "name": "One", "duration": 4, "notes": [{ "start": 0, "duration": 1, "pitch": 60 }] }, "as": "one" },
            { "command": "clip.add", "params": { "track": "$keys", "pattern": "$one", "start": 0 } }
        ] })).await;
        folder.ok("music_export", json!({ "path": song, "to": "other/Tune.mid", "options": {} })).await;
        let import = json!([{ "command": "file.import", "params": { "path": "other/Tune.mid" } }]);
        folder.ok("music_run", json!({ "path": song, "steps": import })).await;

        let refused = async |path: &str| {
            let steps = json!([{ "command": "recording.add", "params": { "name": "Voice", "path": path } }]);
            folder.call("music_run", json!({ "path": song, "steps": steps })).await.unwrap_err().to_string()
        };
        let missing = refused("other/none.wav").await;
        assert!(missing.contains("other/none.wav") && !missing.contains("../"), "{song}: {missing}");
        for path in ["../top.wav", "sub/../top.wav", ".kept/a.wav", "/etc/hosts.wav"] {
            let said = refused(path).await;
            assert!(said.contains("not-allowed") && said.contains("give a path inside the workspace, relative to it"), "{song}, {path}: {said}");
        }
    }
    folder.kits.shutdown().await;
}

/// What the check finds, the agent runs the fix of, and looks at by the target it was given.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_checks_a_song_and_mends_it() {
    let folder = Folder::new();
    let broken = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/check-missing-route.kmusic");
    std::fs::copy(broken, folder.dir.path().join("Rain.kmusic")).unwrap();
    let found = folder.ok("music_check", json!({ "path": "Rain.kmusic" })).await["diagnostics"].clone();
    assert_eq!((found.as_array().map(Vec::len), &found[0]["code"]), (Some(1), &json!("music.missing-route")), "{found}");
    folder.ok("music_inspect", json!({ "path": "Rain.kmusic", "preview": true, "target": found[0]["target"] })).await;
    folder.ok("music_run", json!({ "path": "Rain.kmusic", "steps": [found[0]["fix"]] })).await;
    assert_eq!(folder.ok("music_check", json!({ "path": "Rain.kmusic" })).await["diagnostics"], json!([]));
    folder.kits.shutdown().await;
}

/// What an instrument has is changed by the instrument's id. A track's own id is refused and the refusal says
/// whose it is; the id is in what `track.add` answers, and a step that chooses the sound names it within a run.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_moves_the_sound_of_a_track() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let run = |steps: Value| json!({ "path": "Rain.kmusic", "steps": steps });
    let track = json!({ "command": "track.add", "params": { "name": "Strings", "instrument": { "kind": "subtractive" } }, "as": "strings" });
    let open = |id: &str| json!({ "command": "automation.set", "params": { "id": id, "param": "cutoff", "keys": [{ "time": 0, "value": 400 }, { "time": 8, "value": 4000 }] } });

    let refused = folder.call("music_run", run(json!([track, open("$strings")]))).await.unwrap_err().to_string();
    assert!(refused.contains("the track's instrument, instrument:"), "{refused}");
    assert!(!folder.song("Rain.kmusic").model().tracks.iter().any(|track| track.name == "Strings"), "nothing of the run stays");

    let ran = folder.ok("music_run", run(json!([track]))).await;
    let instrument = ran["completed"][0]["result"]["instrument"].as_str().unwrap_or_else(|| panic!("{ran}")).to_owned();
    folder.ok("music_run", run(json!([open(&instrument)]))).await;

    let choose = json!({ "command": "instrument.change", "params": { "id": "$strings", "kind": "subtractive", "preset": "warmPad" }, "as": "sound" });
    folder.ok("music_run", run(json!([track, choose, open("$sound")]))).await;
    let read = folder.ok("music_inspect", json!({ "path": "Rain.kmusic" })).await["details"]["tracks"].clone();
    let moved = |track: &&Value| track["name"] == "Strings" && track["instrument"]["automations"][0]["param"] == "cutoff";
    assert_eq!(read.as_array().unwrap().iter().filter(moved).count(), 2, "{read}");
    folder.kits.shutdown().await;
}

/// Each step of a run is a command that is undone by itself, as the writing format says.
#[tokio::test(flavor = "multi_thread")]
async fn an_undo_takes_back_one_command_of_a_run() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let run = |steps: Value| json!({ "path": "Rain.kmusic", "steps": steps });
    let set = |params: Value| json!({ "command": "song.set", "params": params });
    let now = || {
        let song = folder.song("Rain.kmusic");
        (song.model().song().swing, song.model().song().sample_rate)
    };
    let before = now();
    folder.ok("music_run", run(json!([set(json!({ "swing": 0.5 })), set(json!({ "sampleRate": 44_100 }))]))).await;
    assert_eq!(now(), (0.5, 44_100));
    folder.ok("music_run", run(json!([{ "command": "edit.undo" }]))).await;
    assert_eq!(now(), (0.5, before.1), "the last command alone");
    folder.ok("music_run", run(json!([{ "command": "edit.undo" }]))).await;
    assert_eq!(now(), before, "then the one before it");
    folder.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_fails_leaves_the_file_as_it_was() {
    let folder = Folder::new();
    folder.ok("music_create", json!({ "path": "Rain.kmusic" })).await;
    let before = std::fs::read(folder.dir.path().join("Rain.kmusic")).unwrap();
    let steps = json!([
        { "command": "song.rename", "params": { "name": "Storm" } },
        { "command": "clip.add", "params": { "track": "track:none", "pattern": "pattern:none", "start": 0, "duration": 4 } }
    ]);
    let error = folder.call("music_run", json!({ "path": "Rain.kmusic", "steps": steps })).await.unwrap_err();
    assert!(error.to_string().contains("track:none"), "{error}");
    assert_eq!(std::fs::read(folder.dir.path().join("Rain.kmusic")).unwrap(), before);
    folder.kits.shutdown().await;
}

/// A `.kmusic` file carries its document's identity; a fork is another document with the same music.
#[tokio::test]
async fn a_song_tells_its_identity_and_forks_into_another() {
    const LIMIT: Duration = Duration::from_secs(30);
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let mut song = MusicDocument::create("Rain.kmusic", 0, 0).unwrap();
    song.execute("song.set", json!({ "swing": 0.25 })).unwrap();
    std::fs::write(root.join("Rain.kmusic"), song.save(None).unwrap()).unwrap();
    let mut options = LaunchOptions::new(env!("CARGO_BIN_EXE_kition-music"));
    options.workspace = Some(root.clone());
    let kit = HeadlessKit::launch(options).await.unwrap();
    assert_eq!(kit.identity("Rain.kmusic", LIMIT).await.unwrap().doc_id, Some(song.doc_id()));
    let fork = kit.fork("Rain.kmusic", "Copy.kmusic", LIMIT).await.unwrap().doc_id.unwrap();
    assert_ne!(fork, song.doc_id());
    let copy = MusicDocument::open("Copy.kmusic", &std::fs::read(root.join("Copy.kmusic")).unwrap()).unwrap();
    assert_eq!((copy.doc_id(), copy.model().song()), (fork, song.model().song()));
    std::fs::write(root.join("Text.kmusic"), b"words").unwrap();
    assert_eq!(kit.identity("Text.kmusic", LIMIT).await.unwrap_err().reason(), Some("unsupported_format"));
    kit.shutdown(Duration::from_secs(5)).await;
}
