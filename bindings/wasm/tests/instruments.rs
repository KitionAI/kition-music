//! The instruments that play recordings of their own: a song names only the instrument, and a page hands
//! the engine its recordings. Those of an instrument are the same for all songs, so each test has its own.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{run, song, wav};
use kition_kit::KitDocument;
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_media_music::Plan;
use kition_music_kit::{MusicDocument, give_instrument};
use serde_json::{Value, json};

/// Two recordings of a second each, a tone on the pitch 60 for soft notes and one an octave higher for hard ones.
const ZONES: &str = r#"{"zones": [
    {"root": 60, "velocity": 0.5, "start": 0, "end": 48000, "loop": [24000, 43200], "gain": 1},
    {"root": 60, "velocity": 1, "start": 48000, "end": 96000, "gain": 0.5}
]}"#;

fn tones() -> Vec<f32> {
    let tone = |hertz: f64| (0..48_000).map(move |at| (f64::from(at) * hertz / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.4);
    tone(261.625_565).chain(tone(523.251_131)).collect()
}

/// The song of the tests, played by `kind`.
fn played_by(kind: &str) -> MusicDocument {
    let (mut doc, made) = song();
    run(&mut doc, "instrument.change", json!({ "id": made.track, "kind": kind }));
    doc
}

fn codes(doc: &MusicDocument) -> Vec<String> {
    doc.check().into_iter().map(|found| found.code).collect()
}

fn refused(doc: &mut MusicDocument, command: &str) -> String {
    doc.execute(command, if command == "file.export" { json!({ "format": "wav" }) } else { json!({}) }).unwrap_err()
}

#[test]
fn a_song_without_its_recordings_says_so() {
    let mut doc = played_by("zither");
    assert_eq!(doc.missing_instruments(), json!(["zither"]));
    assert_eq!(doc.play_sounds(), json!([]));
    for command in ["file.export", "song.measure"] {
        let why = refused(&mut doc, command);
        assert!(why.contains("unavailable") && why.contains("zither"), "{why}");
    }
    // Nothing is said of a sound nobody has heard: least of all that it is silent.
    assert!(codes(&doc).iter().all(|code| !code.contains("silent") && !code.contains("loud")), "{:?}", codes(&doc));
    assert!(doc.sound_part("zither", 0, 100).unwrap_err().contains("unavailable"));

    let (other, _) = song();
    assert_eq!(other.missing_instruments(), json!([]), "one that makes its own sound lacks nothing");
}

#[test]
fn a_page_hands_over_the_recordings_of_an_instrument() {
    let mut doc = played_by("strings");
    let saved = doc.save(None).unwrap();
    give_instrument("strings", ZONES, wav(48_000, 1, &tones())).unwrap();
    doc.heard_anew();
    assert_eq!(doc.missing_instruments(), json!([]));
    assert!(run(&mut doc, "song.measure", json!({}))["loudness"].as_f64().unwrap() > -40.0);

    // The player is told where the recordings are in the sound, and gets all of it.
    let plan = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap();
    let sounds = doc.play_sounds();
    assert_eq!(sounds.as_array().unwrap().len(), 1);
    let half = |at: usize| sounds[0]["key"][at].as_u64().unwrap();
    assert_eq!(plan.score.parts.iter().find_map(|part| part.sound), Some(half(0) | half(1) << 32));
    assert_eq!((&sounds[0]["instrument"], &sounds[0]["frames"], sounds[0].get("recording")), (&json!("strings"), &json!(96_000), None));
    let zones: Vec<f64> = sounds[0]["zones"].as_array().unwrap().iter().map(|number| number.as_f64().unwrap()).collect();
    let soft = [60.0, 0.5, 0.0, 48_000.0, 24_000.0, 43_200.0, 1.0, -1.0];
    assert_eq!(zones, [soft, [60.0, 1.0, 48_000.0, 96_000.0, 0.0, 0.0, 0.5, -1.0]].concat());
    let part = doc.sound_part("strings", 47_000, 2_000).unwrap();
    let floats: Vec<f32> = part.chunks(4).map(|sample| f32::from_le_bytes(sample.try_into().unwrap())).collect();
    let own: Vec<f32> =
        tones()[47_000..49_000].iter().map(|sample| ((sample * 32_768.0) as i16).into()).map(|sample: f32| sample / 32_768.0).collect();
    assert_eq!(floats, [own.clone(), own].concat(), "one channel is on both sides");

    // At another rate the places are others, and the song sounds as it did.
    run(&mut doc, "song.set", json!({ "sampleRate": 44_100 }));
    let other = doc.play_sounds();
    assert_ne!(other[0]["key"], sounds[0]["key"]);
    assert_eq!((&other[0]["frames"], &other[0]["zones"][3]), (&json!(88_200), &json!(44_100.0)));
    assert!(run(&mut doc, "song.measure", json!({}))["loudness"].as_f64().unwrap() > -40.0);

    // They are the kit's and in no song.
    assert!(saved.len() < 60_000 && doc.save(None).unwrap().len() < 60_000);
    assert_eq!(doc.held_assets(), json!([]));
}

#[test]
fn soft_and_hard_notes_play_their_own_recording() {
    give_instrument("piano", ZONES, wav(48_000, 1, &tones())).unwrap();
    let bands = |velocity: f64| {
        let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
        let track = run(&mut doc, "track.add", json!({ "name": "Piano", "instrument": { "kind": "piano" } }))["id"].clone();
        let note = json!({ "start": 0, "duration": common::QUARTER, "pitch": 60, "velocity": velocity });
        let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": common::BAR, "notes": [note] }))["id"].clone();
        run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0, "duration": common::BAR }));
        let measured = run(&mut doc, "song.measure", json!({ "duration": TICKS_PER_SECOND / 2 }));
        measured["bands"]["low"].as_f64().unwrap()
    };
    let (soft, hard) = (bands(0.4), bands(0.9));
    assert!(soft > hard, "an octave lower: {soft} {hard}");
}

#[test]
fn what_is_no_instrument_or_no_recording_is_refused() {
    let sound = || wav(48_000, 1, &tones());
    for (kind, zones) in [("bass", ZONES), ("tuba", ZONES), ("flute", "{}"), ("flute", r#"{"zones": []}"#), ("flute", r#"{"zones": [{"root": 60}]}"#)]
    {
        let why = give_instrument(kind, zones, sound()).unwrap_err();
        assert!(why.starts_with("invalid-params") && why.contains(kind), "{why}");
    }
    let mut doc = played_by("flute");
    assert_eq!(doc.missing_instruments(), json!(["flute"]));
    // A file that is damaged, or shorter than what is said of it, is told when it is to be heard.
    let shorter = ZONES.replace("96000", "96100");
    for (zones, bytes) in [(ZONES, b"no sound".to_vec()), (shorter.as_str(), sound())] {
        give_instrument("flute", zones, bytes).unwrap();
        let why = refused(&mut doc, "file.export");
        assert!(why.contains("unavailable") && why.contains("flute"), "{why}");
        assert_eq!(doc.play_sounds(), Value::Array(Vec::new()));
    }
}
