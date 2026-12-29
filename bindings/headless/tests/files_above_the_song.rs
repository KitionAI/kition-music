//! The files a command reads are the host's to follow: it counts a path from the song's folder, `../` as far
//! as the workspace (KHP A29). This is the boundary, so most of it is what stays refused: a path that leaves
//! the workspace, by its steps or through a symbolic link, and a hidden file. Nothing of such a file gets
//! into the song, and the refusal does not tell whether it is there.
//!
//! The host is Kition Base's own (`kition_headless::HostFolder`), over a song in a subfolder.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_headless::{Headless, HostFolder};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

/// A tenth of a second of an even level.
fn sound(level: i16) -> Vec<u8> {
    let data: Vec<u8> = level.to_le_bytes().repeat(800);
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(8_000_u32.to_le_bytes());
    file.extend(16_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

/// One note.
const MIDI: &[u8] = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x40\x60\x80\x3c\0\0\xff\x2f\0";

/// `said` without the path it speaks of, however often it was quoted.
fn without(said: &str, path: &str) -> String {
    let once = path.escape_debug().to_string();
    let twice = once.escape_debug().to_string();
    said.replace(&twice, "<path>").replace(&once, "<path>").replace(path, "<path>")
}

/// `workspace/` with a song in `songs/`, sounds beside and above it, and ways out; `outside/` with one
/// that no song may take; beside each sound a MIDI file. Answers the folder with its links followed.
fn plant(root: &Path) -> PathBuf {
    for folder in ["workspace/songs/near", "workspace/takes", "workspace/.kept", "outside"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let root = std::fs::canonicalize(root).unwrap();
    let shown = ["workspace/songs/near/a", "workspace/takes/a", "workspace/top"];
    let kept = ["workspace/.kept/a", "workspace/takes/.kept", "outside/secret"];
    for (level, name) in shown.into_iter().chain(kept).enumerate() {
        std::fs::write(root.join(format!("{name}.wav")), sound(level as i16)).unwrap();
        std::fs::write(root.join(format!("{name}.mid")), MIDI).unwrap();
    }
    std::fs::write(root.join("workspace/songs/Tune.kmusic"), MusicDocument::create("Tune.kmusic", 0, 0).unwrap().save(None).unwrap()).unwrap();
    #[cfg(unix)]
    {
        let link = |to: &str, from: &str| std::os::unix::fs::symlink(root.join(to), root.join("workspace/takes").join(from)).unwrap();
        link("outside", "out");
        for kind in ["wav", "mid"] {
            link(&format!("outside/secret.{kind}"), &format!("way-out.{kind}"));
            link(&format!("outside/nothing.{kind}"), &format!("way-to-nothing.{kind}"));
            link(&format!("workspace/.kept/a.{kind}"), &format!("to-hidden.{kind}"));
        }
    }
    root
}

#[test]
fn a_command_reads_the_workspace_above_the_song_and_no_further() {
    let folder = tempfile::tempdir().unwrap();
    let root = plant(folder.path());
    kition_kit::host::set_hosting(kition_kit::host::Hosting { files_only: true });
    let host = HostFolder::new(&root.join("workspace")).unwrap();
    let mut kit: Headless<MusicDocument> = kition_music::backend(kition_music::info().unwrap());
    kit.set_host(host.host());
    let id = kit.open(OpenRequest { file: &host.file("songs/Tune.kmusic").unwrap(), read_only: false, create: None }).unwrap().id;
    let mut run = |command: &str, path: &str| -> Result<Value, String> {
        let params = if command == "recording.add" { json!({ "name": "Voice", "path": path }) } else { json!({ "path": path }) };
        let done = kit.execute(&id, command, params.as_object().unwrap().clone(), Origin::Agent);
        done.map(|done| done.result.unwrap_or(Value::Null)).map_err(|error| format!("{error:?}"))
    };

    for path in ["near/a", "../takes/a", "../top"] {
        assert_eq!(run("recording.add", &format!("{path}.wav")).unwrap_or_else(|error| panic!("{path}: {error}"))["added"], true, "{path}");
        run("file.import", &format!("{path}.mid")).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    // The same three files by other names of theirs.
    for path in ["./near/a.wav", "../songs/near/a.wav", "../takes/./a.wav"] {
        assert_eq!(run("recording.add", path).unwrap_or_else(|error| panic!("{path}: {error}"))["added"], false, "{path}");
    }
    // Each with one that is not there: both are refused in the same words.
    let mut refused: Vec<(String, String)> = [
        ("../../outside/secret", "../../outside/nothing"),
        ("../../workspace/top", "../../workspace/nothing"),
        ("../.kept/a", "../.kept/nothing"),
        ("../takes/.kept", "../takes/.nothing"),
        ("..\\takes\\a", "..\\takes\\nothing"),
    ]
    .map(|(there, not_there)| (there.to_owned(), not_there.to_owned()))
    .to_vec();
    if cfg!(unix) {
        let ways = [("way-out", "way-to-nothing"), ("out/secret", "out/nothing"), ("to-hidden", "way-to-nothing")];
        refused.extend(ways.map(|(there, not_there)| (format!("../takes/{there}"), format!("../takes/{not_there}"))));
    }
    let outside = |name: &str| root.join("outside").join(name).to_string_lossy().into_owned();
    refused.push((outside("secret"), outside("nothing")));
    for (there, not_there) in refused {
        for (command, kind) in [("recording.add", "wav"), ("file.import", "mid")] {
            let (there, not_there) = (format!("{there}.{kind}"), format!("{not_there}.{kind}"));
            let said = without(&run(command, &there).expect_err(&there), &there);
            assert_eq!(said, without(&run(command, &not_there).expect_err(&not_there), &not_there), "{command} {there}");
        }
    }
    kit.save(&id, None, None).unwrap();
    let song = MusicDocument::open("Tune.kmusic", &std::fs::read(root.join("workspace/songs/Tune.kmusic")).unwrap()).unwrap();
    let kept: Vec<&str> = song.model().recordings.iter().filter_map(|recording| recording.asset.name.as_deref()).collect();
    assert_eq!(kept, ["a.wav", "a.wav", "top.wav"]);
}
