//! The `.kmusic` file: what is saved is what is read, to the byte; other bytes are refused by name.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_kit::kdm::ActorId;
use kition_kit::kdm::asset::sha256_hex;
use kition_music_kdm::file::{Assets, MAX_FILE, MAX_FILES, open_file, replace_kdm_state, save_file, save_package};
use kition_music_kdm::{KIT, SongModel, schema, schema_json, types};
use kition_music_kmusic::{MAX_ENTRY_BYTES, MAX_TOTAL_BYTES};
use serde_json::json;

#[test]
fn the_schema_names_the_kit_and_describes_every_value() {
    let schema = schema();
    assert_eq!((schema.kit.as_str(), schema.schema_version, schema.root.as_str()), (KIT, 1, types::SONG));
    assert!(schema.undescribed().is_empty(), "{:?}", schema.undescribed());
    assert!(schema_json().ends_with("}\n"));
}

#[test]
fn a_song_saves_and_opens_as_itself() {
    let state = song();
    let saved = save_file(&state, None).unwrap();
    let opened = open_file(&saved.bytes, ActorId::random()).unwrap();
    assert!(!opened.repaired);
    assert_eq!(opened.kdm_state.doc_id(), state.doc_id());
    assert_eq!(SongModel::read(&opened.kdm_state).unwrap().song(), SongModel::read(&state).unwrap().song());
    assert_eq!(save_file(&opened.kdm_state, Some(&opened.base)).unwrap().bytes, saved.bytes, "the same song, the same bytes");
}

#[test]
fn a_file_that_breaks_a_rule_opens_repaired() {
    let mut state = song();
    write(&mut state, |tx| tx.set(&id("c2"), "start", json!(BAR)).unwrap());
    let opened = open_file(&save_file(&state, None).unwrap().bytes, ActorId::random()).unwrap();
    assert!(opened.repaired);
}

#[test]
fn what_is_no_song_is_refused_by_name() {
    let bytes = save_file(&song(), None).unwrap().bytes;
    let refused = |bytes: &[u8]| open_file(bytes, ActorId::random()).err().unwrap().to_string();
    assert!(refused(b"MThd").starts_with("not-music"), "{}", refused(b"MThd"));
    for cut in (0..bytes.len()).step_by(97) {
        let said = refused(&bytes[..cut]);
        assert!(said.starts_with("not-music") || said.starts_with("damaged"), "{cut}: {said}");
    }
}

#[test]
fn content_follows_the_schema() {
    kition_kit::kdm::testing::conformance(&song()).unwrap();
}

fn carrying(files: &[&[u8]]) -> Assets {
    files.iter().map(|file| (sha256_hex(file), std::sync::Arc::new(file.to_vec()))).collect()
}

/// A song's file carries the audio files its recordings name, and no others.
#[test]
fn a_file_carries_its_recordings() {
    let state = recorded(b"sound");
    let saved = save_package(&state, None, &carrying(&[b"sound", b"other"])).unwrap();
    let opened = open_file(&saved.bytes, ActorId::random()).unwrap();
    assert!(!opened.repaired);
    assert_eq!(opened.assets, carrying(&[b"sound"]));
    assert_eq!(save_package(&opened.kdm_state, Some(&opened.base), &opened.assets).unwrap().bytes, saved.bytes, "the same song, the same bytes");
    // Without them it is the song alone, and nothing of them is left behind as a part nobody knows.
    let bare = save_file(&opened.kdm_state, Some(&opened.base)).unwrap();
    assert_eq!(bare.bytes, save_file(&state, None).unwrap().bytes);
    assert!(open_file(&bare.bytes, ActorId::random()).unwrap().assets.is_empty());
    // Another document in the same file, as a copy of it is made.
    let other = kition_kit::kdm::KdmState::content_snapshot(&opened.kdm_state).unwrap();
    assert_eq!(open_file(&replace_kdm_state(&saved.bytes, &other).unwrap(), ActorId::random()).unwrap().assets, opened.assets);
}

/// An audio file that is packed already, as an MP3 is, is written as it is; a WAV file is compressed.
#[test]
fn a_packed_recording_is_not_packed_once_more() {
    for (start, compressed) in [(&b"ID3\x04\0"[..], 0), (b"fLaC\0\0\0\x22", 0), (b"RIFF\x24\0\0\0WAVEfmt ", 1)] {
        let sound = [start, &b"the same few samples ".repeat(500)].concat();
        let saved = save_package(&recorded(&sound), None, &carrying(&[&sound])).unwrap();
        assert_eq!(saved.base.compressed(), Some(compressed), "{start:?}");
        assert_eq!(saved.bytes.len() > sound.len(), compressed == 0, "{start:?}");
        assert_eq!(open_file(&saved.bytes, ActorId::random()).unwrap().assets, carrying(&[&sound]));
    }
}

/// From one save to the next only what the next can use stays in memory: of an MP3 nothing, of a WAV file
/// the packed bytes, once.
#[test]
fn a_save_keeps_in_memory_only_the_recordings_it_compressed() {
    // Half of each byte is always 0, so it is packed to about half.
    let wav: Vec<u8> =
        b"RIFF\x24\0\0\0WAVEfmt ".iter().copied().chain((0..200_000u32).map(|at| (at.wrapping_mul(0x9e37_79b9) >> 28) as u8)).collect();
    let mp3 = [&b"ID3\x04\0"[..], &wav].concat();
    let saved = save_package(&recorded(&mp3), None, &carrying(&[&mp3])).unwrap();
    assert_eq!((saved.base.kept(), saved.base.compressed()), (0, Some(0)), "an MP3");
    let state = recorded(&wav);
    let saved = save_package(&state, None, &carrying(&[&wav])).unwrap();
    let kept = saved.base.kept();
    assert!(kept > 1_000 && kept < 150_000 && kept <= saved.bytes.len() + 1_000, "{kept} of {}", saved.bytes.len());
    let again = save_package(&state, Some(&saved.base), &carrying(&[&wav])).unwrap();
    assert_eq!((again.bytes == saved.bytes, again.base.kept(), again.base.compressed()), (true, kept, Some(0)));
    // The song is saved without it: nothing is left.
    assert_eq!(save_file(&state, Some(&again.base)).unwrap().base.kept(), 0);
}

/// Bytes that are not those of their name are not the recording's: they are left out, and the song opens.
#[test]
fn a_damaged_recording_is_a_missing_one() {
    let bytes = save_package(&recorded(b"sound"), None, &carrying(&[b"sound"])).unwrap().bytes;
    let mut parts = kition_music_kmusic::read(&bytes).unwrap();
    assert_eq!(parts.extra.len(), 1);
    assert_eq!(parts.extra[0].0, format!("assets/{}", sha256_hex(b"sound")));
    parts.extra[0].1[0] ^= 1;
    parts.extra.push(("assets/notes.txt".into(), b"kept".to_vec()));
    let opened = open_file(&kition_music_kmusic::write(&parts).unwrap(), ActorId::random()).unwrap();
    assert!(opened.assets.is_empty() && !opened.repaired);
    let again = kition_music_kmusic::read(&save_file(&opened.kdm_state, Some(&opened.base)).unwrap().bytes).unwrap();
    assert_eq!(again.extra, [("assets/notes.txt".to_owned(), b"kept".to_vec())], "what is no audio file by its name is kept");
}

/// A store that answers other bytes for a recording than those it is named after is refused, and no file is
/// made. One that does not hold it makes the file without it, which names the recording and its audio file, as
/// where a host keeps them.
#[test]
fn a_store_with_other_bytes_for_a_recording_is_refused() {
    use kition_kit::session::{BlobSink, BlobSource, KitModel, MemoryBlobs};
    /// Answers the same bytes for whatever it is asked for.
    struct Always(&'static [u8]);
    impl BlobSource for Always {
        fn get(&self, _hash: &str) -> Option<std::sync::Arc<[u8]>> {
            Some(self.0.into())
        }
    }
    let state = recorded(b"sound");
    let model = SongModel::read(&state).unwrap();
    let error = model.export(&state, "Song.kmusic", &Always(b"other")).unwrap_err().to_string();
    assert!(error.starts_with("damaged") && error.contains(&sha256_hex(b"sound")) && error.contains(&sha256_hex(b"other")), "{error}");
    let carries = |blobs: &dyn BlobSource| {
        let bytes = model.export(&state, "Song.kmusic", blobs).unwrap();
        let opened = open_file(&bytes, ActorId::random()).unwrap();
        let song = SongModel::read(&opened.kdm_state).unwrap();
        assert_eq!(song.recordings.iter().map(|own| own.asset.hash()).collect::<Vec<_>>(), [Some(sha256_hex(b"sound").as_str())]);
        opened.assets
    };
    let mut blobs = MemoryBlobs::default();
    assert!(carries(&blobs).is_empty());
    blobs.put(b"sound", "audio/wav");
    assert_eq!(carries(&blobs), carrying(&[b"sound"]));
}

/// Packed data that is broken is another thing than a file that is not the one it is named after: such a
/// file was cut or overwritten, and nothing of it is trusted.
#[test]
fn a_file_whose_packed_data_is_broken_is_refused() {
    let sound = b"the same few samples ".repeat(500);
    let saved = save_package(&recorded(&sound), None, &carrying(&[&sound])).unwrap().bytes;
    assert_eq!(open_file(&saved, ActorId::random()).unwrap().assets.len(), 1);
    let name = format!("assets/{}", sha256_hex(&sound));
    let data = saved.windows(name.len()).position(|part| part == name.as_bytes()).unwrap() + name.len();
    for at in [data, data + 10, data + 30] {
        let mut broken = saved.clone();
        broken[at] ^= 0xff;
        let error = open_file(&broken, ActorId::random()).err().map(|error| error.to_string());
        assert!(error.as_ref().is_some_and(|error| error.starts_with("damaged") && error.contains(&name)), "{at}: {error:?}");
    }
}

/// The largest audio files a song takes are written into entries that are read again, however little they
/// are made smaller: worked out here for files that nobody has to write.
#[test]
fn the_largest_files_a_song_takes_can_be_read_again() {
    // What DEFLATE makes of a file at most: a writer that finds nothing to pack adds a few bytes to each
    // block, far fewer than a tenth.
    let packed = |bytes: u64| bytes + bytes / 10 + 128;
    let mut state = 0x9e37_79b9_u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 24) as u8
    })
    .take(3 << 20)
    .collect();
    let song = recorded(&noise);
    let bare = save_package(&song, None, &Assets::new()).unwrap().bytes.len() as u64;
    let whole = save_package(&song, None, &carrying(&[&noise])).unwrap().bytes.len() as u64;
    let own = noise.len() as u64;
    assert!(whole - bare > own, "nothing of it is packed");
    assert!(whole - bare < packed(own), "{} for {own}", whole - bare);

    assert!(packed(MAX_FILE) <= MAX_ENTRY_BYTES, "one file");
    // All of them, and the content beside them as large as an entry may be; no ZIP64 either.
    assert!(packed(MAX_FILES) + MAX_ENTRY_BYTES <= MAX_TOTAL_BYTES && MAX_TOTAL_BYTES < u64::from(u32::MAX), "all together");
}

#[test]
fn recordings_follow_the_schema() {
    kition_kit::kdm::testing::conformance(&recorded(b"sound")).unwrap();
}
