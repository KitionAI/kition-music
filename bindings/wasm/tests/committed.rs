//! The songs this repository ships are what the engine writes: they open without a repair and save
//! to the same bytes. `examples/sample.rs` makes them.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use base64::Engine as _;
use kition_kit::KitDocument;
use kition_music_kit::MusicDocument;
use serde_json::json;

fn open(path: &str) -> (Vec<u8>, MusicDocument) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path);
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let song = MusicDocument::open("Song.kmusic", &bytes).unwrap();
    (bytes, song)
}

#[test]
fn committed_songs_are_as_the_engine_writes_them() {
    for path in ["web/public/sample/Sample.kmusic", "conformance/basic.kmusic"] {
        let (bytes, song) = open(path);
        // Written anew, not the bytes it was opened from.
        let mut copy = MusicDocument::open("Song.kmusic", &bytes).unwrap();
        copy.execute("song.rename", json!({ "name": "Other" })).unwrap();
        copy.execute("edit.undo", json!({})).unwrap();
        assert!(copy.save(None).unwrap() == bytes, "{path} is not what the engine writes: make it again with the sample example");
        assert!(!song.dirty(), "{path} was repaired");
    }
}

#[test]
fn the_sample_has_one_of_everything_the_editor_shows() {
    let (_, song) = open("web/public/sample/Sample.kmusic");
    let model = song.model();
    let read = song.inspect().unwrap();
    assert_eq!((read["bars"].as_i64(), model.patterns().len()), (Some(24), 5));
    assert_eq!((read["sections"].as_array().unwrap().len(), read["tracks"].as_array().unwrap().len()), (4, 6));
    assert_eq!(song.summary(), "1:03");
}

/// The pixels of a PNG, with its width.
fn pixels(png: &[u8]) -> (u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    (info.width, pixels)
}

#[test]
fn the_conformance_song_looks_as_expected() {
    let (_, mut song) = open("conformance/basic.kmusic");
    let drawn = song.execute("file.render", json!({})).unwrap();
    let drawn = base64::engine::general_purpose::STANDARD.decode(drawn["png"].as_str().unwrap()).unwrap();
    let expected = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/expected/basic.png")).unwrap();
    assert!(pixels(&drawn) == pixels(&expected), "the picture of conformance/basic.kmusic changed");
}

/// `conformance/edit.json` is a change the conformance song takes.
#[test]
fn the_conformance_edit_changes_the_song() {
    let (_, mut song) = open("conformance/basic.kmusic");
    let edit = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/edit.json")).unwrap();
    let edit: serde_json::Value = serde_json::from_slice(&edit).unwrap();
    let step = &edit["steps"][0];
    song.execute(step["command"].as_str().unwrap(), step["params"].clone()).unwrap();
    assert!(song.dirty());
    assert_eq!(song.model().patterns()[0].notes.len(), 5);
}
