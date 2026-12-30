//! Audio files in a song: where their bytes come from and go, how they sound, and what is said and
//! refused when they are not there.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use kition_kit::KitDocument;
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_media_music::Plan;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

const RATE: usize = 48_000;

fn new() -> MusicDocument {
    MusicDocument::create("Tune.kmusic", 0, 0).unwrap()
}

fn refused(doc: &mut MusicDocument, command: &str, params: Value) -> String {
    let (revision, before) = (doc.revision(), doc.save(None).unwrap());
    let error = doc.execute(command, params).unwrap_err();
    assert!(doc.save(None).unwrap() == before && doc.model().recordings.len() <= 1, "{command} refused and changed the song");
    assert!(doc.revision() - revision <= 2, "{command}");
    error
}

fn codes(doc: &MusicDocument) -> Vec<String> {
    doc.check().into_iter().map(|found| found.code).collect()
}

fn recordings(doc: &MusicDocument) -> Value {
    doc.inspect().unwrap()["recordings"].clone()
}

/// A song with `file` on a track of its own from the second quarter note on, as an agent makes it.
fn sung(file: &[u8]) -> (MusicDocument, Value, Value) {
    let mut doc = new();
    let recording = run(&mut doc, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(file), "mimeType": "audio/wav" }));
    let track = run(&mut doc, "track.add", json!({ "kind": "audio", "name": "Voice" }))["id"].clone();
    let clip = run(&mut doc, "clip.add", json!({ "track": track, "recording": recording["id"], "start": QUARTER }))["id"].clone();
    (doc, clip, recording["id"].clone())
}

/// The samples of an exported file of 32 bits, the two sides in turn.
fn samples(doc: &MusicDocument) -> Vec<f32> {
    let file = doc.export("wav", &json!({ "bitDepth": 32 })).unwrap();
    let size = u32::from_le_bytes(file[40..44].try_into().unwrap()) as usize;
    file[44..44 + size].chunks(4).map(|sample| f32::from_le_bytes(sample.try_into().unwrap())).collect()
}

/// At the song's rate, 0 dB and without effects, a recording comes out sample for sample as it went in;
/// split in two and one half moved beside it, still.
#[test]
fn a_recording_comes_out_as_it_went_in() {
    let own = noise(RATE + 777);
    let (mut doc, clip, _) = sung(&wav(48_000, 2, &own));
    // 120 beats a minute: a quarter note is half a second.
    let first = RATE / 2 * 2;
    let whole = samples(&doc);
    assert!(whole[..first].iter().all(|sample| *sample == 0.0));
    let sounding = &whole[first..first + own.len()];
    let wrong = sounding.iter().zip(&own).position(|(out, own)| out != own);
    assert_eq!(wrong, None, "{:?} {:?}", &sounding[..8], &own[..8]);
    assert!(whole[first + own.len()..].iter().all(|sample| *sample == 0.0));

    run(&mut doc, "clip.split", json!({ "id": clip, "time": 2 * QUARTER + 1_234 }));
    assert_eq!(samples(&doc), whole, "both halves are the whole");
    // Other tempos cut it elsewhere and play it no faster.
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60 }, { "start": 2 * QUARTER, "bpm": 201 }] }));
    let first = RATE * 2;
    let slow = samples(&doc);
    // At 60 the first quarter note of it is a second, and 0.27 more follow at 201.
    assert_eq!(slow[first..first + own.len()], own[..]);
}

/// At another rate it is as long, and mono is on both sides.
#[test]
fn a_file_of_another_rate_is_as_long() {
    let tone: Vec<f32> = (0..22_050).map(|at| (f64::from(at) * 440.0 / 22_050.0 * std::f64::consts::TAU).sin() as f32 * 0.5).collect();
    let (mut doc, ..) = sung(&wav(22_050, 1, &tone));
    assert_eq!(recordings(&doc)[0]["duration"], TICKS_PER_SECOND);
    for rate in [48_000_usize, 44_100] {
        run(&mut doc, "song.set", json!({ "sampleRate": rate }));
        let out = samples(&doc);
        for at in (rate..rate * 3 / 2).step_by(997) {
            let meant = ((at - rate / 2) as f64 * 440.0 / rate as f64 * std::f64::consts::TAU).sin() as f32 * 0.5;
            assert!((out[at * 2] - meant).abs() < 0.01 && out[at * 2] == out[at * 2 + 1], "{rate} {at}: {} {meant}", out[at * 2]);
        }
    }
}

/// What `read_recording` answers: the file, and what it says of it.
fn told(mut read: Vec<u8>) -> (Vec<u8>, Value) {
    let long = u32::from_le_bytes(read.split_off(read.len() - 4).try_into().unwrap()) as usize;
    let told = read.split_off(read.len() - long);
    (read, serde_json::from_slice(&told).unwrap())
}

/// An agent brings a file's bytes, or says where it is: the page has them read, its host keep them, and the command
/// name them, so that a draft that is merged into the song leaves no recording behind without its file.
#[test]
fn an_agents_file_is_read_before_its_command_names_it() {
    let mut doc = new();
    let file = wav(48_000, 2, &noise(RATE));
    let before = doc.save(None).unwrap();
    let (bytes, told_of) =
        told(doc.read_recording(&json!({ "name": "Voice", "data": STANDARD.encode(&file), "mimeType": "audio/x-wav" }), 0).unwrap());
    assert!(bytes == file && told_of == json!({ "ref": reference(&file), "mime": "audio/x-wav" }), "{told_of}");
    assert!(doc.asset_bytes(&reference(&file)).is_empty(), "nothing is held until the host has it");
    doc.stage_asset(&reference(&file), bytes).unwrap();
    assert!(doc.asset_bytes(&reference(&file)) == file && doc.save(None).unwrap() == before, "it is held and is not in the song");
    let kept = json!({ "asset": told_of["ref"], "mime": told_of["mime"], "size": file.len() });
    assert_eq!(run(&mut doc, "recording.add", json!({ "name": "Voice", "asset": kept }))["added"], true);
    // What is no sound is refused here, so that no host keeps it.
    for (params, words) in [
        (json!({ "name": "Voice", "data": "%" }), "base64"),
        (json!({ "name": "Voice", "data": STANDARD.encode(b"no sound at all") }), "unsupported-format"),
        (json!({ "name": "Voice", "data": "", "path": "a.wav" }), "one of `path`, `data` and `asset`"),
    ] {
        let error = doc.read_recording(&params, 0).unwrap_err();
        assert!(error.contains(words), "{error}");
    }

    let folder = std::env::temp_dir().join(format!("kition-music-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = wav(48_000, 1, &noise(500));
    std::fs::write(folder.join("Take 2.wav"), &file).unwrap();
    // Files that are too large, alone or with those that were read for the same command, are not read at all.
    std::fs::File::create(folder.join("Large.wav")).unwrap().set_len(500 << 20).unwrap();
    kition_kit::host::set_root(Some(folder.clone()));
    let read = doc.read_recording(&json!({ "name": "Take", "path": "Take 2.wav" }), 0);
    let large = doc.read_recording(&json!({ "name": "Take", "path": "Large.wav" }), 0);
    let gigabyte = 1 << 30;
    let many = [("path", json!("Take 2.wav")), ("data", json!(STANDARD.encode(&file)))].map(|(way, given)| {
        let mut params = json!({ "name": "Take" });
        params[way] = given;
        let error = doc.read_recording(&params, gigabyte - file.len() as u64 + 1).unwrap_err();
        (error, doc.read_recording(&params, gigabyte - file.len() as u64).is_ok())
    });
    kition_kit::host::set_root(None);
    std::fs::remove_dir_all(&folder).unwrap();
    let (bytes, told_of) = told(read.unwrap());
    assert_eq!((bytes == file, &told_of["ref"], &told_of["name"]), (true, &json!(reference(&file)), &json!("Take 2.wav")));
    assert!(large.unwrap_err().contains("larger than 450 MB"));
    assert!(many.iter().all(|(error, fits)| error.contains("1 GB together") && *fits), "{many:?}");
}

/// As the page brings a file in: the host keeps it, the engine has it before the song names it, and one
/// step does all.
#[test]
fn a_page_brings_a_file_in_as_one_step() {
    let mut doc = new();
    let file = wav(48_000, 2, &noise(RATE));
    let add = json!({ "command": "recording.add", "params": { "name": "Voice", "asset": asset(&file) } });
    let steps = json!({ "steps": [
        add,
        { "command": "track.add", "params": { "kind": "audio", "name": "Voice" } },
        { "command": "clip.add", "params": { "track": "$1", "recording": "$0", "start": 0 } },
        { "command": "track.add", "params": { "name": "Keys", "instrument": { "kind": "sampler", "recording": "$0" } } },
    ] });
    let error = doc.execute("edit.steps", steps.clone()).unwrap_err();
    assert!(error.contains("unavailable") && error.contains("`asset`"), "{error}");
    assert_eq!(doc.give_asset(&reference(&file), file.clone()).unwrap(), TICKS_PER_SECOND);
    assert_eq!(doc.held_assets(), json!([]), "the song does not name it yet");
    let results = run(&mut doc, "edit.steps", steps);
    assert_eq!((&results["results"][0]["added"], &results["results"][0]["duration"]), (&json!(true), &json!(TICKS_PER_SECOND)));
    let told = recordings(&doc);
    assert_eq!(told[0]["asset"], asset(&file));
    assert_eq!((&told[0]["clips"], &told[0]["samplers"], told[0].get("missing")), (&json!(1), &json!(1), None));
    assert_eq!(doc.held_assets(), json!([{ "ref": reference(&file), "mime": "audio/wav", "name": "Take 1.wav" }]));
    assert_eq!(doc.asset_bytes(&reference(&file)), file);
    assert!(doc.asset_bytes("kition-asset:00").is_empty());

    run(&mut doc, "edit.undo", json!({}));
    assert!(doc.model().recordings.is_empty() && doc.model().tracks.len() == 1);
    run(&mut doc, "edit.redo", json!({}));
    assert_eq!((doc.missing_assets(), samples(&doc).len() > RATE), (json!([]), true), "its bytes are still there");

    // The host keeps it, so the song's file does not.
    let saved = doc.save(None).unwrap();
    assert!(saved.len() < 5_000, "{}", saved.len());
    let again = run(&mut doc, "recording.add", json!({ "name": "Again", "asset": asset(&file) }));
    assert_eq!((&again["added"], &again["id"]), (&json!(false), &told[0]["id"]));
}

/// A song made without a host that keeps files carries them itself.
#[test]
fn a_file_carries_what_no_host_keeps() {
    let own = noise(RATE / 2);
    let file = wav(48_000, 2, &own);
    let (doc, ..) = sung(&file);
    let saved = doc.save(None).unwrap();
    assert!(saved.len() > own.len(), "the audio file is in it");
    let opened = MusicDocument::open("Tune.kmusic", &saved).unwrap();
    assert_eq!((opened.missing_assets(), recordings(&opened)), (json!([]), recordings(&doc)));
    assert_eq!(samples(&opened), samples(&doc));
    assert_eq!(opened.save(None).unwrap(), saved);
    // Opened with a stored state as well, as a page does it.
    use kition_kit::session::model::KdmStatePort;
    let mut state = MusicDocument::open("Tune.kmusic", &saved).unwrap();
    let state = state.model_export(&[]).unwrap();
    let stored = MusicDocument::open_with_kdm_state("Tune.kmusic", &saved, &state, &[]).unwrap();
    assert_eq!(stored.missing_assets(), json!([]));
    // The state alone names it.
    let alone = MusicDocument::open_with_kdm_state("Tune.kmusic", &[], &state, &[]).unwrap();
    assert_eq!(alone.missing_assets(), json!([reference(&file)]));
}

/// A song whose file somebody changed is open with one taken in from elsewhere.
#[test]
fn a_file_changed_elsewhere_brings_its_recordings() {
    let bytes = new().save(None).unwrap();
    let mut here = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
    let mut there = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
    let file = wav(48_000, 2, &noise(1_000));
    run(&mut there, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(&file) }));
    let fresh = MusicDocument::open("Tune.kmusic", &there.save(None).unwrap()).unwrap();
    assert!(here.reconcile_reread(&fresh).unwrap());
    assert_eq!((here.missing_assets(), here.asset_bytes(&reference(&file))), (json!([]), file));
}

/// A song without the bytes of a recording says so, and is neither measured nor exported as if it were
/// whole; given the file again, it is as it was.
#[test]
fn a_missing_file_is_told_and_brought_back() {
    let file = wav(48_000, 2, &noise(RATE));
    let mut doc = new();
    doc.give_asset(&reference(&file), file.clone()).unwrap();
    let recording = run(&mut doc, "recording.add", json!({ "name": "Voice", "asset": asset(&file) }))["id"].clone();
    let track = run(&mut doc, "track.add", json!({ "kind": "audio", "name": "Voice" }))["id"].clone();
    let clip = run(&mut doc, "clip.add", json!({ "track": track, "recording": recording, "start": 0 }))["id"].clone();
    let whole = samples(&doc);
    let mut open = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
    assert_eq!(recordings(&open)[0]["missing"], true);
    assert_eq!(run(&mut open, "file.inspect", json!({}))["recordings"][0]["missing"], true);
    assert_eq!((open.missing_assets(), open.held_assets(), open.play_sounds()), (json!([reference(&file)]), json!([]), json!([])));
    assert_eq!(codes(&open), ["music.missing-recording"]);
    let found = open.check();
    assert_eq!(serde_json::to_value(&found[0].target).unwrap()["objectId"], clip);
    let id = recording.as_str().unwrap();
    for (command, params) in
        [("song.measure", json!({})), ("file.export", json!({ "format": "wav" })), ("file.export", json!({ "format": "wav", "stems": true }))]
    {
        let error = refused(&mut open, command, params);
        assert!(error.starts_with("unavailable") && error.contains("\"Voice\"") && error.contains(id), "{error}");
    }
    assert!(open.export_start(&json!({ "format": "wav" })).unwrap_err().contains("unavailable"));
    assert!(open.sound_part(id, 0, 10).unwrap_err().contains("unavailable") && open.sound_peaks(id).is_err());
    // What does not play it goes on.
    run(&mut open, "track.set", json!({ "id": track, "muted": true }));
    assert!(open.export("wav", &json!({})).is_ok());
    run(&mut open, "track.set", json!({ "id": track, "muted": false }));

    let mut wrong = file.clone();
    wrong[100] ^= 1;
    let error = open.give_asset(&reference(&file), wrong).unwrap_err();
    assert!(error.contains("not those of") && open.missing_assets() == json!([reference(&file)]), "{error}");
    assert_eq!(open.give_asset(&reference(&file), file.clone()).unwrap(), TICKS_PER_SECOND);
    assert!(samples(&open) == whole && !codes(&open).contains(&"music.missing-recording".to_owned()), "{:?}", codes(&open));

    // Without a page: the same file added again, which the song's file then carries.
    let mut open = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
    assert!(!open.dirty());
    let answer = run(&mut open, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(&file) }));
    assert_eq!((&answer["added"], &answer["id"], open.dirty()), (&json!(false), &recording, true));
    assert_eq!(MusicDocument::open("Tune.kmusic", &open.save(None).unwrap()).unwrap().missing_assets(), json!([]));
}

/// A file given again is unsaved until a save wrote it, also when an undo makes the song what its file holds.
#[test]
fn a_file_brought_back_is_unsaved_until_a_save_wrote_it() {
    let file = wav(48_000, 2, &noise(RATE));
    let mut doc = new();
    doc.give_asset(&reference(&file), file.clone()).unwrap();
    run(&mut doc, "recording.add", json!({ "name": "Voice", "asset": asset(&file) }));
    let mut open = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
    open.save(None).unwrap();
    run(&mut open, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(&file) }));
    open.mark_saved();
    assert!(open.dirty(), "the save was before it");
    run(&mut open, "track.add", json!({ "kind": "audio", "name": "Voice" }));
    run(&mut open, "edit.undo", json!({}));
    assert!(open.dirty(), "its file lacks the audio file");
    open.save(None).unwrap();
    open.save_dropped();
    assert!(open.dirty());
    open.save(None).unwrap();
    open.mark_saved();
    assert!(!open.dirty());
}

/// The song as a file that says of its first recording that it sounds for `seconds`, whatever the audio
/// file it carries does; without the audio files when they are not `carried`.
fn saying(doc: &MusicDocument, seconds: f64, carried: bool) -> Vec<u8> {
    use kition_kit::kdm::{ActorId, Origin};
    use kition_music_kdm::file::{Assets, open_file, save_package};
    let opened = open_file(&doc.save(None).unwrap(), ActorId::random()).unwrap();
    let mut state = opened.kdm_state;
    let recording = state.list(&kition_music_kdm::root_id(), "recordings").unwrap()[0].clone();
    let duration = (seconds * TICKS_PER_SECOND as f64) as i64;
    state.transact(&Origin::system("test"), |tx| tx.set(&recording, "duration", json!(duration))).unwrap();
    save_package(&state, None, &if carried { opened.assets } else { Assets::new() }).unwrap().bytes
}

/// A song that says a file is shorter than it is would have more decoded than there is room for. A file
/// of another length is not the one the recording names, whichever way it comes: it is told, and silent.
#[test]
fn a_file_of_another_length_is_not_the_one_a_recording_names() {
    let file = wav(48_000, 2, &noise(RATE));
    let (doc, _, id) = sung(&file);
    let id = id.as_str().unwrap();
    let lost = |doc: &mut MusicDocument, how: &str| {
        assert_eq!(codes(doc), ["music.missing-recording"], "{how}");
        assert_eq!(recordings(doc)[0]["missing"], true, "{how}");
        assert_eq!((doc.play_sounds(), doc.missing_assets()), (json!([]), json!([])), "{how}: nobody fetches the same file again");
        for (command, params) in [("song.measure", json!({})), ("file.export", json!({ "format": "wav" }))] {
            let error = refused(doc, command, params);
            assert!(error.starts_with("unavailable") && error.contains("\"Voice\"") && error.contains(id), "{how}: {error}");
        }
        assert!(doc.sound_part(id, 0, 10).unwrap_err().contains("unavailable") && doc.sound_peaks(id).is_err(), "{how}");
        for file in [json!({ "name": "Again", "data": STANDARD.encode(&file) }), json!({ "name": "Again", "asset": asset(&file) })] {
            let error = refused(doc, "recording.add", file);
            assert!(error.contains("\"Voice\"") && error.contains("says"), "{how}: {error}");
        }
    };
    for seconds in [0.25, 0.8, 1.2, 100.0] {
        let mut open = MusicDocument::open("Tune.kmusic", &saying(&doc, seconds, true)).unwrap();
        lost(&mut open, &format!("carried, {seconds}"));
        let mut open = MusicDocument::open("Tune.kmusic", &saying(&doc, seconds, false)).unwrap();
        assert_eq!(open.missing_assets(), json!([reference(&file)]));
        let error = open.give_asset(&reference(&file), file.clone()).unwrap_err();
        assert!(error.starts_with("invalid-params") && error.contains("\"Voice\"") && error.contains("says"), "{error}");
        lost(&mut open, &format!("handed over, {seconds}"));
    }
    // What it says takes long to read, so a check leaves that to a measurement, which finds it out.
    let mut open = MusicDocument::open("Tune.kmusic", &saying(&doc, 1_200.0, true)).unwrap();
    assert_eq!(codes(&open), ["music.measure-pending"]);
    assert!(refused(&mut open, "song.measure", json!({})).starts_with("unavailable"));
    lost(&mut open, "carried, 20 minutes");
    // A hair more or less is how two readers of one file count its first and its last samples.
    for seconds in [0.95, 1.05] {
        let open = MusicDocument::open("Tune.kmusic", &saying(&doc, seconds, true)).unwrap();
        assert_eq!(samples(&open).len(), samples(&doc).len());
        assert!(!codes(&open).contains(&"music.missing-recording".to_owned()));
    }
}

/// Two recordings may name one file and say different lengths of it, as a file written by hand can. Each is
/// looked at by itself: the plan names two sounds, the player is given one, and the song is not exported while
/// the wrong one is heard.
#[test]
fn a_wrong_length_silences_only_the_recording_that_says_it() {
    use kition_kit::kdm::{ActorId, Origin};
    use kition_music_kdm::file::{open_file, save_package};
    let (mut doc, first, right) = sung(&wav(48_000, 2, &noise(RATE)));
    let track = run(&mut doc, "track.add", json!({ "kind": "audio", "name": "Second" }))["id"].clone();
    let second = run(&mut doc, "clip.add", json!({ "track": track, "recording": right, "start": 0 }))["id"].clone();
    let opened = open_file(&doc.save(None).unwrap(), ActorId::random()).unwrap();
    let mut state = opened.kdm_state;
    let root = kition_music_kdm::root_id();
    let one = state.list(&root, "recordings").unwrap()[0].clone();
    let asset = state.get(&one, "asset").unwrap();
    state
        .transact(&Origin::system("test"), |tx| {
            let fields = kition_music_kdm::fields(json!({ "name": "Wrong", "asset": asset, "duration": 3 * TICKS_PER_SECOND }));
            let wrong = tx.create("Recording", fields)?;
            tx.list_insert(&root, "recordings", 1, &wrong)?;
            tx.set(&kition_music_model::params::bare(second.as_str().unwrap()), "recording", json!(wrong.as_str()))
        })
        .unwrap();
    let mut doc = MusicDocument::open("Tune.kmusic", &save_package(&state, None, &opened.assets).unwrap().bytes).unwrap();
    let plan = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap();
    let named: std::collections::BTreeSet<u64> = plan.score.parts.iter().flat_map(|part| &part.takes).map(|take| take.sound).collect();
    let given = doc.play_sounds();
    assert_eq!((named.len(), given.as_array().unwrap().len(), &given[0]["recording"]), (2, 1, &right), "{given}");
    let error = doc.export("wav", &json!({})).unwrap_err();
    assert!(error.starts_with("unavailable") && error.contains("\"Wrong\""), "{error}");
    assert!(doc.execute("song.measure", json!({})).unwrap_err().contains("\"Wrong\""));
    let found: Vec<_> = doc.check().into_iter().filter(|found| found.code == "music.missing-recording").collect();
    assert!(found.len() == 1 && found[0].message.contains("\"Wrong\""), "{found:?}");
    assert_eq!(recordings(&doc).as_array().unwrap().iter().map(|told| told["missing"] == true).collect::<Vec<_>>(), [false, true]);
    // Without it the other is heard as before.
    run(&mut doc, "clip.set", json!({ "id": second, "muted": true }));
    let alone = samples(&doc);
    assert!(alone.iter().any(|sample| sample.abs() > 0.1));
    run(&mut doc, "clip.set", json!({ "id": first, "muted": true }));
    assert!(samples(&doc).iter().all(|sample| *sample == 0.0));
}

/// A recording that is not there and that nobody would hear does not keep the song from being measured, and
/// nobody is told it does. What is sent before the fader of a muted track is heard.
#[test]
fn a_missing_file_nobody_hears_is_told_as_that() {
    let (doc, clip, _) = sung(&wav(48_000, 2, &noise(RATE)));
    let mut open = MusicDocument::open("Tune.kmusic", &saying(&doc, 1.0, false)).unwrap();
    let track = open.inspect().unwrap()["tracks"][0]["id"].clone();
    let told = |doc: &MusicDocument| {
        let found: Vec<_> = doc.check().into_iter().filter(|found| found.code == "music.missing-recording").collect();
        assert_eq!(found.len(), 1);
        found[0].message.clone()
    };
    let is_measured = |doc: &mut MusicDocument| {
        let is_measured = doc.execute("song.measure", json!({})).is_ok();
        assert_eq!(doc.export("wav", &json!({})).is_ok(), is_measured);
        let said = told(doc);
        assert_eq!(
            (said.contains("cannot be measured or exported"), said.contains("measured and exported without it")),
            (!is_measured, is_measured),
            "{said}"
        );
        is_measured
    };
    assert!(!is_measured(&mut open));
    run(&mut open, "track.set", json!({ "id": track, "muted": true }));
    assert!(is_measured(&mut open), "a muted track");
    let room = run(&mut open, "track.add", json!({ "name": "Room", "kind": "submix" }))["id"].clone();
    let send = run(&mut open, "send.add", json!({ "track": track, "submix": room, "level": -6, "preFader": true }))["id"].clone();
    assert!(!is_measured(&mut open), "sent before the fader");
    run(&mut open, "send.set", json!({ "id": send, "preFader": false }));
    assert!(is_measured(&mut open), "sent after it");
    run(&mut open, "track.set", json!({ "id": track, "muted": false }));
    run(&mut open, "clip.set", json!({ "id": clip, "muted": true }));
    assert!(is_measured(&mut open), "a muted clip");
    // Beside a track that is solo, one is heard that is solo itself: muted too, in what it sends before its fader.
    run(&mut open, "clip.set", json!({ "id": clip, "muted": false }));
    run(&mut open, "send.set", json!({ "id": send, "preFader": true }));
    let other = run(&mut open, "track.add", json!({ "name": "Keys", "instrument": { "kind": "subtractive" } }))["id"].clone();
    run(&mut open, "track.set", json!({ "id": other, "solo": true }));
    run(&mut open, "track.set", json!({ "id": track, "muted": true }));
    assert!(is_measured(&mut open), "another is solo");
    run(&mut open, "track.set", json!({ "id": track, "solo": true }));
    assert!(!is_measured(&mut open), "muted, solo and sent before the fader");
    run(&mut open, "track.set", json!({ "id": room, "muted": true }));
    assert!(is_measured(&mut open), "sent to what is muted");
}

#[test]
fn what_is_no_sound_is_refused() {
    let mut doc = new();
    let add = |data: &[u8]| json!({ "name": "Voice", "data": STANDARD.encode(data) });
    for (params, words) in [
        (add(b"no sound at all"), vec!["unsupported-format"]),
        (add(&wav(48_000, 2, &[])), vec!["audio file"]),
        (json!({ "name": "Voice", "data": "%" }), vec!["`data`", "base64"]),
        (json!({ "name": "Voice" }), vec!["one of `path`, `data` and `asset`"]),
        (json!({ "name": "Voice", "path": "a.wav", "data": "" }), vec!["one of `path`, `data` and `asset`"]),
        (json!({ "name": "Voice", "asset": { "asset": "https://example.com/a.wav", "mime": "audio/wav" } }), vec!["`asset`"]),
        (json!({ "name": "Voice", "asset": asset(b"x"), "mimeType": "audio/wav" }), vec!["`mimeType`"]),
        (json!({ "name": "Voice", "asset": { "asset": reference(b"x"), "mime": "audio/wav", "hash": "x" } }), vec!["`asset.hash`", "not known"]),
        (json!({ "data": STANDARD.encode(wav(48_000, 1, &[0.5; 100])) }), vec!["`name`"]),
    ] {
        let error = refused(&mut doc, "recording.add", params);
        assert!(words.iter().all(|word| error.contains(word)), "{error}");
    }
    let broken = b"no sound at all".to_vec();
    assert!(doc.give_asset(&reference(&broken), broken.clone()).unwrap_err().contains("unsupported-format"));
    assert!(doc.give_asset("kition-asset:00", broken).unwrap_err().contains("kition-asset:"));
    // Half an hour and a second, in a small file.
    let long = vec![0.0; 8_000 * 1_801];
    let error = refused(&mut doc, "recording.add", add(&wav(8_000, 1, &long)));
    assert!(error.contains("longer than 30 minutes"), "{error}");
}

/// A file that says what no file can is told to be damaged, whatever reads it.
#[test]
fn a_damaged_file_is_told_as_one() {
    let mut doc = new();
    let whole = wav(48_000, 2, &[0.5; 200]);
    // No samples a second, and no channels: where a WAV file says how many there are.
    for (at, count, why) in [(24, 4, "samples a second"), (22, 2, "channel")] {
        let mut file = whole.clone();
        file[at..at + count].fill(0);
        let error = refused(&mut doc, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(&file) }));
        assert!(error.starts_with("unsupported-format: the audio file is damaged") && error.contains(why), "{error}");
        assert!(error.contains("save it again") && !error.contains("the media"), "{error}");
        assert_eq!(doc.give_asset(&reference(&file), file).unwrap_err(), error);
    }
}

/// The player is handed the sounds the plan names, a piece at a time.
#[test]
fn the_player_is_given_the_sounds_of_the_plan() {
    let own = noise(1_000);
    let (mut doc, _, recording) = sung(&wav(48_000, 2, &own));
    let plan = Plan::from_bytes(&doc.play_plan().unwrap()).unwrap();
    let take = plan.score.parts.iter().find_map(|part| part.takes.first()).unwrap();
    let sounds = doc.play_sounds();
    assert_eq!(sounds.as_array().unwrap().len(), 1);
    let half = |at: usize| sounds[0]["key"][at].as_u64().unwrap();
    assert_eq!((half(0) | half(1) << 32, &sounds[0]["recording"], &sounds[0]["frames"]), (take.sound, &recording, &json!(1_000)));

    let id = recording.as_str().unwrap();
    let floats = |bytes: Vec<u8>| -> Vec<f32> { bytes.chunks(4).map(|sample| f32::from_le_bytes(sample.try_into().unwrap())).collect() };
    let side = |side: usize, from: usize, to: usize| -> Vec<f32> { (from..to).map(|at| own[at * 2 + side]).collect() };
    assert_eq!(floats(doc.sound_part(id, 0, 600).unwrap()), [side(0, 0, 600), side(1, 0, 600)].concat());
    assert_eq!(floats(doc.sound_part(id, 600, 600).unwrap()), [side(0, 600, 1_000), side(1, 600, 1_000)].concat());
    assert!(doc.sound_part(id, 1_000, 600).unwrap().is_empty());
    let peaks = floats(doc.sound_peaks(id).unwrap());
    assert_eq!(peaks.len(), 8, "a pair for each 256 samples, and one for the rest");
    let of =
        |from: usize, to: usize| own[from * 2..to * 2].iter().fold((0.0_f32, 0.0_f32), |(low, high), sample| (low.min(*sample), high.max(*sample)));
    assert_eq!([(peaks[0], peaks[1]), (peaks[6], peaks[7])], [of(0, 256), of(768, 1_000)]);
    assert!(doc.sound_peaks("recording:gone").unwrap_err().contains("not-found"));

    // Its key stays through edits; at another rate it is another sound.
    run(&mut doc, "recording.rename", json!({ "id": recording, "name": "Other" }));
    assert_eq!(doc.play_sounds(), sounds);
    run(&mut doc, "song.set", json!({ "sampleRate": 44_100 }));
    let other = doc.play_sounds();
    assert_ne!(other[0]["key"], sounds[0]["key"]);
    assert_eq!(other[0]["frames"], 919);
    // What nothing plays is not handed over.
    run(&mut doc, "track.add", json!({ "name": "Keys", "instrument": { "kind": "sampler", "recording": recording } }));
    let clip = doc.inspect().unwrap()["tracks"][0]["clips"][0]["id"].clone();
    run(&mut doc, "clip.set", json!({ "id": clip, "muted": true }));
    assert_eq!(doc.play_sounds().as_array().unwrap().len(), 1, "a sampler still does");
}

/// Two people change a song at once: each adds the same file, one cuts the clip the other makes softer,
/// and what one of them alone brought is missing for the other until the host hands it over.
#[test]
fn two_people_add_and_cut_recordings() {
    use kition_kit::kdm::Origin;
    use kition_kit::session::KitSessionDocument;
    use kition_kit::session::model::KdmStatePort;
    let own = noise(RATE);
    let file = wav(48_000, 2, &own);
    let (mut one, clip, _) = sung(&file);
    let since = one.version();
    let mut two = MusicDocument::model_open_kdm_state("Tune.kmusic", &one.model_export(&[]).unwrap(), &[]).unwrap();
    two.give_asset(&reference(&file), file.clone()).unwrap();
    let (more, theirs) = (wav(48_000, 2, &noise(500)), wav(48_000, 2, &noise(600)));
    for doc in [&mut one, &mut two] {
        run(doc, "recording.add", json!({ "name": "More", "data": STANDARD.encode(&more) }));
    }
    run(&mut two, "recording.add", json!({ "name": "Theirs", "data": STANDARD.encode(&theirs) }));
    run(&mut one, "clip.split", json!({ "id": clip, "time": 2 * QUARTER }));
    run(&mut two, "clip.set", json!({ "id": clip, "gain": -96 }));
    one.merge_changes(&two.session().export_changes(&since).unwrap(), &Origin::person("person:two")).unwrap();
    // At one place in a list, what was there comes before what is merged.
    assert_eq!(one.model().recordings.iter().map(|own| own.name.as_str()).collect::<Vec<_>>(), ["Voice", "More", "More", "Theirs"]);
    assert_eq!(one.held_assets().as_array().unwrap().len(), 2, "the file both added is told once");
    assert_eq!(one.missing_assets(), json!([reference(&theirs)]));
    one.give_asset(&reference(&theirs), theirs).unwrap();
    assert_eq!(one.missing_assets(), json!([]));
    // The first half is silent until the level goes to that of the second, five thousandths of a second
    // before it, and the second is as it was.
    let (out, half) = (samples(&one), RATE);
    let ramp = RATE / 2 / 96 * 2;
    assert!(out[..2 * half - ramp].iter().all(|sample| *sample == 0.0));
    assert_eq!(out[2 * half..][..half], own[half..]);
}

/// One person deletes a recording nothing plays while another puts it on a track and into a sampler: both
/// stay and are silent, the check names them, and undoing the deletion brings the sound back.
#[test]
fn a_recording_is_deleted_while_another_person_plays_it() {
    use kition_kit::kdm::Origin;
    use kition_kit::session::KitSessionDocument;
    use kition_kit::session::model::KdmStatePort;
    let own = noise(RATE);
    let file = wav(48_000, 2, &own);
    for deleter_merges in [true, false] {
        let mut one = new();
        let recording = run(&mut one, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(&file) }))["id"].clone();
        let track = run(&mut one, "track.add", json!({ "kind": "audio", "name": "Voice" }))["id"].clone();
        let since = one.version();
        let mut two = MusicDocument::model_open_kdm_state("Tune.kmusic", &one.model_export(&[]).unwrap(), &[]).unwrap();
        two.give_asset(&reference(&file), file.clone()).unwrap();
        run(&mut one, "edit.delete", json!({ "ids": [recording] }));
        run(&mut two, "clip.add", json!({ "track": track, "recording": recording, "start": 0 }));
        run(&mut two, "track.add", json!({ "name": "Keys", "instrument": { "kind": "sampler", "recording": recording } }));
        let (mut merged, other) = if deleter_merges { (one, two) } else { (two, one) };
        merged.merge_changes(&other.session().export_changes(&since).unwrap(), &Origin::system("another person")).unwrap();
        let song = merged.inspect().unwrap();
        assert!(song.get("recordings").and_then(Value::as_array).is_none_or(Vec::is_empty), "{song}");
        assert_eq!(song["tracks"][0]["clips"][0]["recording"], recording);
        assert_eq!(song["tracks"][1]["instrument"]["recording"], recording);
        assert_eq!(codes(&merged).iter().filter(|code| *code == "music.missing-recording").count(), 2, "{:?}", codes(&merged));
        assert!(samples(&merged).iter().all(|sample| *sample == 0.0));
        if deleter_merges {
            run(&mut merged, "edit.undo", json!({}));
            assert!(!codes(&merged).contains(&"music.missing-recording".to_owned()), "{:?}", codes(&merged));
            assert_eq!(samples(&merged)[..own.len()], own);
        }
    }
}

/// A MIDI file has none of them, and the answer says so; a picture shows them.
#[test]
fn a_midi_file_says_what_it_leaves_out() {
    let (mut doc, _) = song();
    let answer = run(&mut doc, "file.export", json!({ "format": "mid" }));
    assert!(answer.get("warnings").is_none(), "{answer}");
    let recording = run(&mut doc, "recording.add", json!({ "name": "Voice", "data": STANDARD.encode(wav(48_000, 2, &noise(RATE))) }))["id"].clone();
    let track = run(&mut doc, "track.add", json!({ "kind": "audio", "name": "Lead voice" }))["id"].clone();
    run(&mut doc, "clip.add", json!({ "track": track, "recording": recording, "start": 0 }));
    let answer = run(&mut doc, "file.export", json!({ "format": "mid" }));
    let output = doc.commands().into_iter().find(|known| known.id == "file.export").unwrap().output_schema.unwrap();
    kition_kit::schema::check_params(&json!({ "answer": output }), json!({ "answer": answer }).as_object().unwrap()).unwrap();
    let warnings = answer["warnings"].as_array().unwrap();
    assert!(warnings.len() == 1 && warnings[0].as_str().unwrap().contains("\"Lead voice\""), "{warnings:?}");
    let drawn = run(&mut doc, "file.render", json!({ "target": { "objectId": track } }));
    assert_eq!(drawn["tracks"], json!([track]));
    let facts = run(&mut doc, "file.properties", json!({}))["facts"].clone();
    assert!(facts.as_array().unwrap().contains(&json!({ "label": "Recordings", "value": "1" })), "{facts}");
}

/// A sampler plays its recording at the pitch of its notes: an octave up it is over in half the time.
#[test]
fn a_sampler_plays_at_the_pitch_of_its_notes() {
    let tone: Vec<f32> = (0..RATE).map(|at| (at as f64 * 220.0 / RATE as f64 * std::f64::consts::TAU).sin() as f32 * 0.5).collect();
    let mut doc = new();
    let recording = run(&mut doc, "recording.add", json!({ "name": "Tone", "data": STANDARD.encode(wav(48_000, 1, &tone)) }))["id"].clone();
    let sampler = json!({ "kind": "sampler", "preset": "oneShot", "recording": recording, "params": { "root": 60 } });
    let track = run(&mut doc, "track.add", json!({ "name": "Tone", "instrument": sampler }))["id"].clone();
    let notes = json!([{ "start": 0, "duration": BAR, "pitch": 60 }, { "start": BAR, "duration": BAR, "pitch": 72 }]);
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "Two", "duration": 2 * BAR, "notes": notes }))["id"].clone();
    run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0 }));
    let out = samples(&doc);
    // How often the left side goes through 0 upwards between two samples.
    let turns = |from: usize, to: usize| (from..to).filter(|at| out[at * 2] < 0.0 && out[at * 2 + 2] >= 0.0).count() as i64;
    let quarter = RATE / 4;
    assert!((turns(quarter, 3 * quarter) - 110).abs() <= 1, "{}", turns(quarter, 3 * quarter));
    assert!((turns(2 * RATE + 4_800, 2 * RATE + 14_400) - 88).abs() <= 1, "{}", turns(2 * RATE + 4_800, 2 * RATE + 14_400));
    let loud = |second: f64| out[(second * RATE as f64) as usize * 2..][..2_000].iter().fold(0.0_f32, |most, sample| most.max(sample.abs()));
    assert!(loud(0.8) > 0.05 && loud(1.3) < 1e-3 && loud(2.4) > 0.05 && loud(2.7) < 1e-3);
}

/// A one-shot plays to the end of its recording however short its note is; other samplers stop with it.
#[test]
fn a_one_shot_goes_on_after_its_note() {
    let tone: Vec<f32> = (0..RATE).map(|at| (at as f64 * 220.0 / RATE as f64 * std::f64::consts::TAU).sin() as f32 * 0.5).collect();
    let loud = |preset: &str| {
        let mut doc = new();
        let recording = run(&mut doc, "recording.add", json!({ "name": "Tone", "data": STANDARD.encode(wav(48_000, 1, &tone)) }))["id"].clone();
        let sampler = json!({ "kind": "sampler", "preset": preset, "recording": recording, "params": { "root": 60 } });
        let track = run(&mut doc, "track.add", json!({ "name": "Tone", "instrument": sampler }))["id"].clone();
        // Two seconds of music with a note of a sixteenth, an eighth of a second, at its start.
        let notes = json!([{ "start": 0, "duration": QUARTER / 4, "pitch": 60 }]);
        let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": BAR, "notes": notes }))["id"].clone();
        run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0 }));
        let out = samples(&doc);
        let at = |second: f64| out[(second * RATE as f64) as usize * 2..][..2_000].iter().fold(0.0_f32, |most, sample| most.max(sample.abs()));
        [at(0.05), at(0.5), at(0.9), at(1.1)]
    };
    let [note, middle, late, after] = loud("oneShot");
    assert!(note > 0.05 && middle > 0.9 * note && late > 0.5 * note && after < 1e-3, "{note} {middle} {late} {after}");
    let [note, middle, late, _] = loud("keys");
    assert!(note > 0.05 && middle < 0.1 * note && late < 0.1 * note, "{note} {middle} {late}");
}

/// Of a file with 3 to 8 channels each but the low one is heard: the two in front on their sides, the others
/// softer on theirs or on both. With 4 the last two are the ones behind, each on its side and 3 dB softer.
#[test]
fn every_channel_of_a_file_is_heard() {
    let frames = RATE / 10;
    // Which channel is the low one, in the order a WAV file has them.
    for (channels, low) in [(3, None), (4, None), (5, None), (6, Some(3)), (7, Some(3)), (8, Some(3))] {
        for channel in 0..channels {
            let mut all = vec![0.0; frames * channels];
            for (at, frame) in all.chunks_mut(channels).enumerate() {
                frame[channel] = (at as f64 * 440.0 / RATE as f64 * std::f64::consts::TAU).sin() as f32 * 0.5;
            }
            let (doc, _, _) = sung(&wav(48_000, channels as u16, &all));
            let out = samples(&doc);
            let side = |side: usize| out.iter().skip(side).step_by(2).fold(0.0_f32, |most, sample| most.max(sample.abs()));
            let (left, right) = (side(0), side(1));
            let what = format!("channel {channel} of {channels}: {left} {right}");
            if low == Some(channel) {
                assert!(left < 1e-3 && right < 1e-3, "{what}");
            } else {
                assert!(left.max(right) > 0.3, "{what}");
            }
            if channel < 2 {
                assert!([left, right][channel] > 0.45 && [right, left][channel] < 1e-3, "{what}");
            } else if channels == 4 {
                let own = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
                assert!(([left, right][channel - 2] - own).abs() < 0.01 && [right, left][channel - 2] < 1e-3, "{what}");
            }
        }
    }
}

/// A sound that is silent for a while is heard to its end, also when the song is over long before.
#[test]
fn a_one_shot_is_exported_to_its_end() {
    let tone = |at: usize| (at as f64 * 220.0 / RATE as f64 * std::f64::consts::TAU).sin() as f32 * 0.5;
    let second = |at: usize| at as f64 / RATE as f64;
    // Two tenths of a second, silence, and two tenths again from the fourth second on.
    let own: Vec<f32> = (0..RATE * 42 / 10).map(|at| if second(at) < 0.2 || second(at) >= 4.0 { tone(at) } else { 0.0 }).collect();
    let mut doc = new();
    let recording = run(&mut doc, "recording.add", json!({ "name": "Twice", "data": STANDARD.encode(wav(48_000, 1, &own)) }))["id"].clone();
    let sampler = json!({ "kind": "sampler", "preset": "oneShot", "recording": recording, "params": { "root": 60 } });
    let track = run(&mut doc, "track.add", json!({ "name": "Twice", "instrument": sampler }))["id"].clone();
    let notes = json!([{ "start": 0, "duration": QUARTER / 4, "pitch": 60 }]);
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": BAR, "notes": notes }))["id"].clone();
    // The song is two seconds long.
    run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0 }));
    let out = samples(&doc);
    assert!(out.len() / 2 >= RATE * 41 / 10, "{} seconds", second(out.len() / 2));
    let loud = |second: f64| out[(second * RATE as f64) as usize * 2..][..2_000].iter().fold(0.0_f32, |most, sample| most.max(sample.abs()));
    assert!(loud(0.05) > 0.05 && loud(2.0) < 1e-3 && loud(4.05) > 0.05, "{} {} {}", loud(0.05), loud(2.0), loud(4.05));
}

/// A one-shot that plays on for longer than an export waits is told, also where it is silent just then.
#[test]
fn a_one_shot_cut_at_the_end_is_told() {
    let rate = 8_000;
    let cut = |seconds: usize| {
        // It sounds for the first and the last fifth of a second.
        let tone = |at: usize| if at.min(rate * seconds - at) < rate / 5 { (at as f32 * 0.17).sin() * 0.3 } else { 0.0 };
        let own: Vec<f32> = (0..rate * seconds).map(tone).collect();
        let mut doc = new();
        let recording = run(&mut doc, "recording.add", json!({ "name": "Rain", "data": STANDARD.encode(wav(rate as u32, 1, &own)) }))["id"].clone();
        let sampler = json!({ "kind": "sampler", "preset": "oneShot", "recording": recording, "params": { "root": 60 } });
        let track = run(&mut doc, "track.add", json!({ "name": "Rain", "instrument": sampler }))["id"].clone();
        let notes = json!([{ "start": 0, "duration": QUARTER, "pitch": 60 }]);
        let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": BAR, "notes": notes }))["id"].clone();
        // Two seconds of music.
        run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0 }));
        let seconds = samples(&doc).len() as f64 / 2.0 / RATE as f64;
        // The export says it itself, at once and in steps.
        let warned = run(&mut doc, "file.export", json!({ "format": "wav" }))["warnings"][0].clone();
        let job = doc.export_start(&json!({ "format": "wav" })).unwrap();
        let last = std::iter::repeat_with(|| doc.export_step(job).unwrap()).find(|report| report["finished"] == true).unwrap();
        let told = doc.check().into_iter().find(|found| found.code == "music.tail-cut").map(|found| found.message);
        assert_eq!((warned.as_str(), &last["cut"], &last["over"]), (told.as_deref(), &json!(told.is_some()), &json!(0.0)));
        (seconds, doc.check().into_iter().find(|found| found.code == "music.tail-cut").map(|found| found.message))
    };
    let (seconds, told) = cut(31);
    assert!((seconds - 31.0).abs() < 0.1 && told.is_none(), "{seconds} {told:?}");
    // It is 2 + 30 seconds in, in the silence of the recording.
    let (_, told) = cut(40);
    let told = told.unwrap();
    assert!(told.contains("a sampler still plays its recording") && told.contains("30 seconds") && told.contains("`oneShot`"), "{told}");
}

/// What the player waits for at the end of a song is what an export waits for: the rest of a recording a sampler
/// plays to its end, and the next echo.
#[test]
fn the_player_waits_as_an_export_does() {
    let mut doc = new();
    let tail = |doc: &MusicDocument| {
        let tail = doc.play_tail().unwrap();
        (tail["rings"].as_u64().unwrap(), tail["echo"].as_u64().unwrap())
    };
    assert_eq!(tail(&doc), (0, 0));
    let own = noise(RATE * 3);
    let recording = run(&mut doc, "recording.add", json!({ "name": "Rain", "data": STANDARD.encode(wav(48_000, 2, &own)) }))["id"].clone();
    let sampler = json!({ "kind": "sampler", "preset": "oneShot", "recording": recording, "params": { "root": 60 } });
    let made = run(&mut doc, "track.add", json!({ "name": "Rain", "instrument": sampler }));
    let (track, instrument) = (made["id"].clone(), made["instrument"].clone());
    let notes = json!([{ "start": QUARTER, "duration": QUARTER / 4, "pitch": 60 }]);
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": BAR, "notes": notes }));
    run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern["id"], "start": 0 }));
    // From half a second on, for as long as the recording is at its own pitch.
    let second = RATE as u64;
    assert_eq!(tail(&doc), (second / 2 + 3 * second, 0));
    run(&mut doc, "note.set", json!({ "notes": [{ "id": pattern["notes"][0], "pitch": 48 }] }));
    assert_eq!(tail(&doc), (second / 2 + 6 * second, 0), "an octave lower it takes twice as long");
    run(&mut doc, "note.set", json!({ "notes": [{ "id": pattern["notes"][0], "pitch": 36 }] }));
    run(&mut doc, "instrument.set", json!({ "id": track, "params": { "start": 2_900 } }));
    assert_eq!(tail(&doc), (second / 2 + 4 * second / 10, 0), "of a recording that begins late only the end is played");
    run(&mut doc, "instrument.set", json!({ "id": track, "params": { "start": 3_100 } }));
    assert_eq!(tail(&doc), (0, 0), "and nothing from behind its end");
    run(&mut doc, "instrument.set", json!({ "id": track, "params": { "start": 0 } }));
    run(&mut doc, "note.set", json!({ "notes": [{ "id": pattern["notes"][0], "pitch": 60 }] }));
    // As it is tuned while the note sounds, not before.
    for (at, rings) in [(QUARTER / 2, 3), (4 * QUARTER, 6)] {
        let keys = json!([{ "time": 0, "value": -12, "easing": "hold" }, { "time": at, "value": 0 }]);
        run(&mut doc, "automation.set", json!({ "id": instrument, "param": "tune", "keys": keys }));
        assert_eq!(tail(&doc), (second / 2 + rings * second, 0), "tuned until {at}");
    }
    // A curve that goes below both its keys, to 12 semitones down or nearly: no less is waited for.
    let keys = json!([{ "time": 0, "value": 0, "easing": [0.5, -6, 0.5, -6] }, { "time": 4 * QUARTER, "value": 6 }]);
    run(&mut doc, "automation.set", json!({ "id": instrument, "param": "tune", "keys": keys }));
    assert_eq!(tail(&doc), (second / 2 + 6 * second, 0), "tuned by a curve, within the limits of the parameter");
    run(&mut doc, "automation.set", json!({ "id": instrument, "param": "tune", "keys": [] }));
    run(&mut doc, "track.set", json!({ "id": track, "muted": true }));
    assert_eq!(tail(&doc), (0, 0), "nobody hears it");
    run(&mut doc, "track.set", json!({ "id": track, "muted": false }));
    run(&mut doc, "instrument.set", json!({ "id": track, "params": { "oneShot": 0 } }));
    assert_eq!(tail(&doc), (0, 0), "it stops with its note");
    let effect = run(&mut doc, "effect.apply", json!({ "id": track, "effect": { "kind": "delay" } }))["id"].clone();
    let (rings, echo) = tail(&doc);
    assert!(rings == 0 && echo > second / 20 && echo < 10 * second, "{echo}");
    run(&mut doc, "effect.set", json!({ "id": effect, "enabled": false }));
    assert_eq!(tail(&doc), (0, 0), "an effect that is off");
}
