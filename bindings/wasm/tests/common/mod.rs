#![allow(dead_code)]

use kition_kit::KitDocument;
use kition_kit::kdm::asset::AssetRef;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

pub const QUARTER: i64 = 10_080;
pub const BAR: i64 = 4 * QUARTER;

pub fn run(doc: &mut MusicDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// The ids of what [`song`] makes.
pub struct Made {
    pub track: Value,
    pub pattern: Value,
    pub clip: Value,
    pub section: Value,
}

/// A song of one section and one track that plays one pattern four times.
pub fn song() -> (MusicDocument, Made) {
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    let track = run(&mut doc, "track.add", json!({ "name": "Keys", "instrument": { "kind": "electricPiano" } }))["id"].clone();
    let notes: Vec<Value> =
        [60, 64, 67, 72].iter().zip(0..).map(|(pitch, at)| json!({ "start": at * QUARTER, "duration": QUARTER, "pitch": pitch })).collect();
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "Rise", "duration": BAR, "notes": notes }))["id"].clone();
    let clip = run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0, "duration": 4 * BAR }))["id"].clone();
    let section = run(&mut doc, "section.add", json!({ "name": "Verse", "start": 0, "duration": 4 * BAR }))["id"].clone();
    (doc, Made { track, pattern, clip, section })
}

/// Gives the engine the recordings of the instruments that play some of their own, as the page does: their kinds.
pub fn give_instruments() -> Vec<String> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/instruments");
    let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let mut kinds = Vec::new();
    for zones in files.filter(|file| file.extension().is_some_and(|end| end == "json")) {
        let kind = zones.file_stem().unwrap().to_string_lossy().into_owned();
        let sound = std::fs::read(zones.with_extension("opus")).unwrap();
        kition_music_kit::give_instrument(&kind, &std::fs::read_to_string(&zones).unwrap(), sound).unwrap();
        kinds.push(kind);
    }
    kinds.sort();
    kinds
}

/// Sound for a file: the two sides in turn, each sample one that 16 bits hold, never the same for long.
pub fn noise(frames: usize) -> Vec<f32> {
    let mut state = 0x2545_f491_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        f32::from((state >> 16) as i16 / 2) / 32_768.0
    };
    (0..frames * 2).map(|_| next()).collect()
}

/// A WAV file of 16 bits: the samples of all channels in turn.
pub fn wav(rate: u32, channels: u16, samples: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|sample| ((sample * 32_768.0) as i16).to_le_bytes()).collect();
    let block = channels * 2;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(block)).to_le_bytes());
    file.extend(block.to_le_bytes());
    file.extend(16_u16.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

/// How the host names a file it keeps.
pub fn asset(bytes: &[u8]) -> Value {
    json!(AssetRef::of_bytes(bytes, "audio/wav").with_name("Take 1.wav"))
}

/// The reference in it.
pub fn reference(bytes: &[u8]) -> String {
    AssetRef::of_bytes(bytes, "audio/wav").asset
}
