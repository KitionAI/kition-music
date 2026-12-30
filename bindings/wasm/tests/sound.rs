//! A song as it sounds: what `song.measure` says of it, and the WAV files it is exported to.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{BAR, QUARTER, give_instruments, run, song};
use kition_kit::KitDocument;
use kition_kit::kdm::tick::{TICKS_PER_SECOND, Tick};
use kition_media_source::music::MusicTag;
use kition_music_kit::MusicDocument;
use serde_json::{Value, json};

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| panic!("{value} is no number"))
}

fn near(one: &Value, other: f64, by: f64) {
    assert!((number(one) - other).abs() <= by, "{one} is not {other}");
}

struct Bytes(Vec<u8>);

impl kition_media_source::ByteReader for Bytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&self, at: u64, out: &mut [u8]) -> std::io::Result<()> {
        out.copy_from_slice(&self.0[at as usize..][..out.len()]);
        Ok(())
    }
}

/// The files of an export, taken a piece at a time as a host does.
fn exported(doc: &mut MusicDocument, params: Value) -> Vec<(String, Vec<u8>)> {
    let answer = run(doc, "file.export", params);
    taken(doc, &answer)
}

fn taken(doc: &mut MusicDocument, answer: &Value) -> Vec<(String, Vec<u8>)> {
    let outputs = answer["outputs"].as_array().unwrap();
    outputs
        .iter()
        .map(|output| {
            let (mut bytes, size) = (Vec::new(), output["size"].as_u64().unwrap() as usize);
            while bytes.len() < size {
                bytes.extend(doc.take_output(output["id"].as_str().unwrap(), Some(100_000)).unwrap());
            }
            assert_eq!((bytes.len(), output["mime"].as_str()), (size, Some("audio/wav")));
            (output["suggestedName"].as_str().unwrap().to_owned(), bytes)
        })
        .collect()
}

/// The left side of a file of 24 bits.
fn left(file: &[u8]) -> Vec<f64> {
    let size = u32::from_le_bytes(file[40..44].try_into().unwrap()) as usize;
    file[44..44 + size].chunks(6).map(|frame| f64::from(i32::from_le_bytes([0, frame[0], frame[1], frame[2]])) / 2_147_483_648.0).collect()
}

/// The keys play the pattern of `song` from the start, a bass from the third bar on.
fn two() -> (MusicDocument, Value) {
    let (mut doc, _) = song();
    let bass = json!({ "kind": "bass", "preset": "deepSub" });
    let bass = run(&mut doc, "track.add", json!({ "name": "Low", "instrument": bass, "volume": -6 }))["id"].clone();
    let notes = json!([{ "start": 0, "duration": BAR, "pitch": 36, "velocity": 1 }]);
    let low = run(&mut doc, "pattern.add", json!({ "name": "Low", "duration": BAR, "notes": notes }))["id"].clone();
    run(&mut doc, "clip.add", json!({ "track": bass, "pattern": low, "start": 2 * BAR, "duration": 2 * BAR }));
    run(&mut doc, "section.add", json!({ "name": "Coda", "start": 4 * BAR, "duration": 2 * BAR }));
    (doc, bass)
}

#[test]
fn a_song_is_measured_whole_and_in_parts() {
    let (mut doc, bass) = two();
    let all = run(&mut doc, "song.measure", json!({}));
    // Six bars of 120 a minute are 12 seconds; the last notes are over 4 before that.
    assert_eq!((all["start"].as_i64(), all["tail"].as_i64()), (Some(0), Some(0)));
    near(&all["duration"], 12.0 * TICKS_PER_SECOND as f64, TICKS_PER_SECOND as f64 / 1_000.0);
    let silences = all["silences"].as_array().unwrap();
    assert_eq!(silences.len(), 1, "{all}");
    assert!(number(&silences[0]["start"]) >= 8.0 * TICKS_PER_SECOND as f64);
    let bands = &all["bands"];
    near(&bands["low"], 1.0 - number(&bands["middle"]) - number(&bands["high"]), 0.011);

    let sections = all["sections"].as_array().unwrap();
    assert_eq!(sections.iter().map(|section| section["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Verse", "Coda"]);
    assert!(number(&sections[0]["loudness"]) > number(&sections[1]["loudness"]) + 6.0, "only what rings on is in the second");

    let tracks = all["tracks"].as_array().unwrap();
    assert_eq!(tracks.iter().map(|track| track["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Keys", "Low"]);
    assert_eq!(tracks[1]["id"], bass);
    near(&tracks[0]["energyShare"], 1.0 - number(&tracks[1]["energyShare"]), 0.011);
    assert!(number(&tracks[1]["bands"]["low"]) > 0.9 && number(&tracks[0]["bands"]["low"]) < 0.5);
    assert_eq!((tracks[0]["voicesStolen"].as_i64(), tracks[1]["voicesStolen"].as_i64()), (Some(0), Some(0)));

    // Six decibels less are six less of everything but the balance.
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": -6 }));
    let less = run(&mut doc, "song.measure", json!({}));
    near(&less["loudness"], number(&all["loudness"]) - 6.0, 0.11);
    near(&less["truePeak"], number(&all["truePeak"]) - 6.0, 0.11);
    assert_eq!((&less["bands"], &less["tracks"]), (&all["bands"], &all["tracks"]), "tracks are told before the master");
}

#[test]
fn a_stretch_is_measured_by_the_clock() {
    let (mut doc, _) = two();
    let second = TICKS_PER_SECOND;
    let first = run(&mut doc, "song.measure", json!({ "duration": 4 * second }));
    assert_eq!((first["duration"].as_i64(), first["sections"].as_array().unwrap().len()), (Some(4 * second), 1));
    assert!(first["tracks"][1].get("loudness").is_none(), "the bass has not begun: {first}");
    assert_eq!(first["tracks"][1]["energyShare"], json!(0.0));
    assert_eq!((first["tracks"][0]["voices"].as_i64() > Some(0), first["tracks"][1]["voices"].as_i64()), (true, Some(0)), "nor played a note");
    let last = run(&mut doc, "song.measure", json!({ "start": 8 * second }));
    assert_eq!((last["start"].as_i64(), last["sections"][0]["name"].as_str()), (Some(8 * second), Some("Coda")));
    assert_eq!(last["duration"].as_i64().map(|ticks| (ticks as f64 / second as f64).round()), Some(4.0));
    for (params, word) in
        [(json!({ "start": 100 * second }), "end of the song"), (json!({ "start": -1 }), "start"), (json!({ "duration": 0 }), "duration")]
    {
        assert!(doc.execute("song.measure", params.clone()).unwrap_err().contains(word), "{params}");
    }
}

#[test]
fn some_tracks_and_sections_are_measured_by_name() {
    let (mut doc, bass) = two();
    let all = run(&mut doc, "song.measure", json!({}));
    let coda = all["sections"][1]["id"].clone();
    let some = run(&mut doc, "song.measure", json!({ "ids": [bass, coda] }));
    assert_eq!((&some["tracks"], &some["sections"]), (&json!([all["tracks"][1]]), &json!([all["sections"][1]])), "with the numbers they had");
    assert_eq!(some["loudness"], all["loudness"], "the song is told whole");
    let other_kind = json!([bass.as_str().unwrap().replace("track:", "section:")]);
    for wrong in [other_kind, json!(["track:nothing"]), json!([made_up()]), json!("track:master"), json!([4])] {
        assert!(doc.execute("song.measure", json!({ "ids": wrong })).unwrap_err().contains("ids"), "{wrong}");
    }
}

fn made_up() -> Value {
    json!("pattern:none")
}

/// Every instrument with every preset is heard on the track that has it.
#[test]
fn every_preset_is_heard() {
    let (mut doc, made) = song();
    // What a sampler plays: a tone of two seconds.
    let tone: Vec<f32> = (0..96_000).map(|at| (f64::from(at) * 440.0 / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.2).collect();
    let recording = json!({ "name": "Tone", "data": STANDARD.encode(common::wav(48_000, 1, &tone)) });
    let recording = run(&mut doc, "recording.add", recording)["id"].clone();
    let there = run(&mut doc, "preset.list", json!({ "family": "instrument" }));
    let mut own: Vec<&str> = Vec::new();
    let recorded = give_instruments();
    let notes: Vec<String> = doc.model().patterns()[0].notes.iter().map(|note| format!("note:{}", note.id.as_str())).collect();
    let mut heard = Vec::new();
    for sound in there["instruments"].as_array().unwrap() {
        own.extend(sound["kind"].as_str().filter(|_| sound["recorded"] == true));
        // Of a real drum kit there are no recordings on the pitches of the pattern, and there are two octaves lower.
        let drums = sound["kind"] == "acousticDrums";
        let octaves = |doc: &mut MusicDocument, by: i64| run(doc, "note.move", json!({ "ids": notes, "pitchBy": 12 * by }));
        if drums {
            octaves(&mut doc, -2);
        }
        for preset in sound["presets"].as_array().unwrap() {
            let mut change = json!({ "id": made.track, "kind": sound["kind"], "preset": preset["preset"] });
            if sound["kind"] == "sampler" {
                change["recording"] = recording.clone();
            }
            run(&mut doc, "instrument.change", change);
            let all = run(&mut doc, "song.measure", json!({ "duration": 2 * TICKS_PER_SECOND }));
            let loudness = all["loudness"].as_f64().unwrap_or_else(|| panic!("{preset} is silent"));
            assert!((-45.0..-8.0).contains(&loudness), "{preset}: {loudness}");
            heard.push(all["truePeak"].to_string() + &all["bands"].to_string() + &loudness.to_string());
        }
        if drums {
            octaves(&mut doc, 2);
        }
    }
    own.sort_unstable();
    assert_eq!(own, recorded, "each that plays recordings has them");
    let count = heard.len();
    heard.sort();
    heard.dedup();
    assert!(count >= 21 && heard.len() == count, "each its own");
}

/// How long after its start a note of a file of 24 bits has half the loudness it holds in its second half, in
/// seconds: `notes` notes of a second and a half, one every four seconds, the first at two. Of all of them
/// together: two voices a little out of tune swell and fade, each note's in its own time.
fn heard_after(file: &[u8], notes: usize) -> f64 {
    const RATE: usize = 48_000;
    let size = u32::from_le_bytes(file[40..44].try_into().unwrap()) as usize;
    let sample = |bytes: &[u8]| f64::from(i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]])) / 2_147_483_648.0;
    // Of both sides together: a section of strings is not the same on the left as on the right.
    let powers: Vec<f64> = file[44..44 + size].chunks(6).map(|frame| sample(&frame[..3]).powi(2) + sample(&frame[3..]).powi(2)).collect();
    let level = |from: usize| powers[from..from + RATE / 100].iter().sum::<f64>().sqrt();
    let mut together = vec![0.0; 1_500];
    for at in 0..notes {
        let begins = (2 + 4 * at) * RATE - RATE / 100;
        let levels: Vec<f64> = (0..together.len()).map(|ms| level(begins + ms * RATE / 1_000)).collect();
        let held = &levels[levels.len() / 2..];
        let holds = held.iter().sum::<f64>() / held.len() as f64;
        for (all, one) in together.iter_mut().zip(&levels) {
            *all += one / holds / notes as f64;
        }
    }
    together.iter().position(|level| *level >= 0.5).unwrap() as f64 / 1_000.0
}

/// `preset.list` tells of each preset when its notes are heard, and of one that says nothing they are at once.
#[test]
fn a_preset_says_when_it_is_heard() {
    give_instruments();
    let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
    let there = run(&mut doc, "preset.list", json!({ "family": "instrument" }));
    let mut told = 0;
    for sound in there["instruments"].as_array().unwrap().iter() {
        // A sampler is as quick as its recording, and a drum is struck.
        if sound["kind"] == "sampler" || sound["lowest"].is_null() {
            continue;
        }
        let (low, high) = (sound["lowest"].as_i64().unwrap(), sound["highest"].as_i64().unwrap());
        let whole = run(&mut doc, "preset.list", json!({ "kind": sound["kind"] }))["instruments"][0].clone();
        // A second is two quarter notes, at 120 a minute.
        let note = |part: i64| json!({ "start": (8 * part - 4) * QUARTER, "duration": 3 * QUARTER, "pitch": low + (high - low) * (part + 1) / 8, "velocity": 0.7 });
        for preset in whole["presets"].as_array().unwrap() {
            let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
            let track =
                run(&mut doc, "track.add", json!({ "name": "One", "instrument": { "kind": sound["kind"], "preset": preset["preset"] } }))["id"]
                    .clone();
            let notes: Vec<Value> = (1..=5).map(note).collect();
            let pattern = run(&mut doc, "pattern.add", json!({ "name": "One", "duration": 40 * QUARTER, "notes": notes }))["id"].clone();
            run(&mut doc, "clip.add", json!({ "track": track, "pattern": pattern, "start": 0, "duration": 40 * QUARTER }));
            let files = exported(&mut doc, json!({ "format": "wav", "bitDepth": 24 }));
            let measured = heard_after(&files[0].1, 5);
            match preset["heardAfter"].as_i64() {
                Some(ticks) => {
                    let said = ticks as f64 / TICKS_PER_SECOND as f64;
                    // No two notes of a player or of a synthesizer with several voices are quite alike.
                    assert!((said * 0.65..said * 1.5).contains(&measured), "{} is heard after {measured}", preset["preset"]);
                    told += 1;
                }
                None => assert!(measured < 0.04, "{} is heard after {measured}", preset["preset"]),
            }
        }
    }
    assert_eq!(told, 14, "each that is slow says so");
}

#[test]
fn a_song_goes_out_as_wav() {
    let (mut doc, _) = two();
    run(&mut doc, "song.rename", json!({ "name": "AC/DC: live" }));
    let mut sizes = Vec::new();
    for depth in [16, 24, 32] {
        let files = exported(&mut doc, json!({ "format": "wav", "bitDepth": depth }));
        let [(name, bytes)] = &files[..] else { panic!("one file") };
        assert_eq!((name.as_str(), u16::from_le_bytes([bytes[34], bytes[35]])), ("AC-DC- live.wav", depth));
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 48_000);
        sizes.push(u32::from_le_bytes(bytes[40..44].try_into().unwrap()));
        // What a film editor cuts to: the sections, and the beats at 120 a minute.
        let tag = MusicTag::read(&Bytes(bytes.clone())).unwrap().unwrap();
        assert_eq!(tag.map.sections.iter().map(|section| section.name.as_str()).collect::<Vec<_>>(), ["Verse", "Coda"]);
        assert_eq!(tag.beats(Tick::ZERO, Tick::new(TICKS_PER_SECOND).unwrap()).len(), 2);
        assert_eq!(&doc.export("wav", &json!({ "bitDepth": depth })).unwrap(), bytes);
    }
    assert_eq!((sizes[0] * 3, sizes[0] * 4), (sizes[1] * 2, sizes[2] * 2));
    // 24 when nothing is said, and a file is handed over once.
    let answer = run(&mut doc, "file.export", json!({ "format": "wav" }));
    let id = answer["outputs"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(doc.take_output(&id, None).unwrap()[34], 24);
    assert!(doc.take_output(&id, None).is_err());
    for (params, word) in [
        (json!({ "format": "wav", "bitDepth": 20 }), "bitDepth"),
        (json!({ "format": "mid", "bitDepth": 24 }), "wav"),
        (json!({ "format": "mid", "stems": true }), "stems"),
    ] {
        assert!(doc.execute("file.export", params.clone()).unwrap_err().contains(word), "{params}");
    }
}

#[test]
fn stems_are_a_file_for_each_track_and_add_up() {
    let (mut doc, _) = two();
    run(&mut doc, "song.rename", json!({ "name": "Duet" }));
    let track = json!({ "name": "low", "instrument": { "kind": "drums" } });
    let drums = run(&mut doc, "track.add", track)["id"].clone();
    let kick = json!([{ "start": 0, "duration": QUARTER, "pitch": 36 }]);
    let kick = run(&mut doc, "pattern.add", json!({ "name": "Kick", "duration": BAR, "notes": kick }))["id"].clone();
    run(&mut doc, "clip.add", json!({ "track": drums, "pattern": kick, "start": 0, "duration": 4 * BAR }));
    // The master is not in a stem.
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": -20 }));
    let files = exported(&mut doc, json!({ "format": "wav", "stems": true }));
    assert_eq!(files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Duet - Keys.wav", "Duet - Low.wav", "Duet - low 2.wav"]);
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": 0 }));
    let whole = left(&exported(&mut doc, json!({ "format": "wav" }))[0].1);
    let stems: Vec<Vec<f64>> = files.iter().map(|(_, bytes)| left(bytes)).collect();
    assert!(stems.iter().all(|stem| stem.iter().any(|sample| sample.abs() > 0.01)));
    for (at, whole) in whole.iter().enumerate() {
        let sum: f64 = stems.iter().filter_map(|stem| stem.get(at)).sum();
        assert!((sum - whole).abs() < 1e-6, "{at}: {sum} {whole}");
    }
}

/// A file of whole numbers cannot hold what the master would have brought down.
#[test]
fn a_stem_too_loud_for_its_file_is_refused() {
    let (mut doc, bass) = two();
    let loud = run(&mut doc, "track.add", json!({ "name": "Loud", "kind": "submix", "volume": 15 }))["id"].clone();
    run(&mut doc, "track.set", json!({ "id": bass, "volume": 15, "output": loud }));
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": -30 }));
    assert_eq!(exported(&mut doc, json!({ "format": "wav" })).len(), 1, "the song itself is not too loud");
    for depth in [16, 24] {
        let refused = doc.execute("file.export", json!({ "format": "wav", "stems": true, "bitDepth": depth })).unwrap_err();
        assert!(refused.contains("Loud") && refused.contains("`bitDepth` 32"), "{refused}");
    }
    let files = exported(&mut doc, json!({ "format": "wav", "stems": true, "bitDepth": 32 }));
    let loud = &files[1].1;
    let size = u32::from_le_bytes(loud[40..44].try_into().unwrap()) as usize;
    let peak = loud[44..44 + size].chunks(4).map(|sample| f32::from_le_bytes(sample.try_into().unwrap()).abs()).fold(0.0, f32::max);
    assert!(peak > 1.0, "all of it is there: {peak}");
}

/// A song that is too loud for its file is written, and it is said by how much; the editor is told as well.
#[test]
fn a_song_too_loud_for_its_file_is_told() {
    let (mut doc, bass) = two();
    let told = |doc: &mut MusicDocument, depth: u64| {
        let params = json!({ "format": "wav", "bitDepth": depth });
        let answer = run(doc, "file.export", params.clone());
        let job = doc.export_start(&params).unwrap();
        let last = loop {
            let report = doc.export_step(job).unwrap();
            if report["finished"] == true {
                break report;
            }
        };
        assert_eq!(last["cut"], false);
        (answer["warnings"].clone(), number(&last["over"]))
    };
    assert_eq!(told(&mut doc, 24), (Value::Null, 0.0));
    run(&mut doc, "track.set", json!({ "id": bass, "volume": 15 }));
    run(&mut doc, "track.set", json!({ "id": "track:master", "volume": 15 }));
    let samples = left(&exported(&mut doc, json!({ "format": "wav" }))[0].1);
    assert!(samples.iter().any(|sample| sample.abs() > 0.999), "it is as loud as the file can be");
    for depth in [16, 24] {
        let (warnings, over) = told(&mut doc, depth);
        let [warning] = &warnings.as_array().unwrap()[..] else { panic!("{warnings}") };
        let words = [format!("{over:.1} dB louder than a file of {depth} bits"), "`bitDepth` 32".to_owned()];
        assert!(over > 0.0 && words.iter().all(|word| warning.as_str().unwrap().contains(word)), "{warning} {over}");
    }
    assert_eq!(told(&mut doc, 32), (Value::Null, 0.0), "all of it is in the file");
}

/// Said before anything is rendered: what is too long for a file, and for time itself.
#[test]
fn a_song_too_long_to_export_is_refused_at_once() {
    let (mut doc, _) = song();
    let long = |doc: &mut MusicDocument, bpm: i64, quarters: i64| {
        run(doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": bpm }] }));
        run(doc, "section.add", json!({ "name": "Long", "start": 4 * BAR, "duration": quarters * QUARTER }))["id"].clone()
    };
    let two_hours = long(&mut doc, 120, 14_400);
    let refused = doc.execute("file.export", json!({ "format": "wav" })).unwrap_err();
    assert!(refused.contains("GB") && refused.contains("bitDepth"), "{refused}");
    run(&mut doc, "edit.delete", json!({ "ids": [two_hours] }));
    long(&mut doc, 60, 36_000);
    for command in ["file.export", "song.measure"] {
        let refused = doc.execute(command, if command == "file.export" { json!({ "format": "wav" }) } else { json!({}) }).unwrap_err();
        assert!(refused.contains("9.8 hours"), "{command}: {refused}");
    }
    assert!(doc.check().iter().any(|found| found.code == "music.unplayable-song" && found.message.contains("9.8 hours")));
}

/// What takes too much to be played is said in the same words by all that would play it.
#[test]
fn a_song_that_takes_too_much_says_what() {
    let (mut doc, made) = song();
    let refusals = |doc: &mut MusicDocument, words: &[&str]| {
        let mut told: Vec<String> = [("file.export", json!({ "format": "wav" })), ("file.export", json!({ "format": "wav", "stems": true }))]
            .into_iter()
            .chain([("song.measure", json!({})), ("song.measure", json!({ "duration": TICKS_PER_SECOND }))])
            .map(|(command, params)| doc.execute(command, params).unwrap_err())
            .collect();
        told.push(doc.export_start(&json!({ "format": "wav" })).unwrap_err());
        told.push(doc.play_plan().unwrap_err());
        let found = doc.check().into_iter().find(|found| found.code == "music.unplayable-song").unwrap();
        told.push(found.message);
        for text in told {
            assert!(words.iter().all(|word| text.contains(word)) && !text.contains("part ") && !text.contains("MiB"), "{text}");
        }
    };
    let notes: Vec<Value> = (0..1_366).map(|_| json!({ "start": 0, "duration": BAR, "pitch": 60 })).collect();
    let held = json!([0, 1, 2].map(|_| run(&mut doc, "note.add", json!({ "pattern": made.pattern, "notes": notes }))["ids"].clone()));
    refusals(&mut doc, &["\"Keys\"", "more than 4096 notes at once", "shorten them"]);
    for ids in held.as_array().unwrap() {
        run(&mut doc, "edit.delete", json!({ "ids": ids }));
    }
    assert!(doc.play_plan().is_ok());
    let delay = json!({ "command": "effect.apply", "params": { "id": made.track, "effect": { "kind": "delay" } } });
    run(&mut doc, "edit.steps", json!({ "steps": vec![delay; 400] }));
    refusals(&mut doc, &["effects", "more than 512 MB of memory", "one effect on a submix"]);
}

/// The editor exports a second at a time, and gets the file the command makes.
#[test]
fn an_export_in_steps_is_the_same_file() {
    let (mut doc, bass) = two();
    let file = exported(&mut doc, json!({ "format": "wav" }));
    let job = doc.export_start(&json!({ "format": "wav" })).unwrap();
    // What changes meanwhile is not in it.
    run(&mut doc, "edit.delete", json!({ "ids": [bass] }));
    let mut before = 0.0;
    let last = loop {
        let report = doc.export_step(job).unwrap();
        let progress = number(&report["progress"]);
        assert!(progress >= before && progress <= 1.0);
        before = progress;
        if report["finished"] == true {
            break report;
        }
        assert_eq!(report["outputs"], json!([]));
    };
    assert!(number(&last["progress"]) == 1.0 && taken(&mut doc, &last) == file);
    assert!(doc.export_step(job).is_err(), "it is over");
    let stopped = doc.export_start(&json!({ "format": "wav", "stems": true })).unwrap();
    doc.export_step(stopped).unwrap();
    assert!(doc.export_cancel(stopped) && !doc.export_cancel(stopped));
    assert!(doc.export_step(stopped).is_err());
}

/// The files of an export in steps are handed over one by one, each before the next is rendered.
#[test]
fn a_file_is_handed_over_as_soon_as_it_is_made() {
    let (mut doc, _) = two();
    let params = json!({ "format": "wav", "stems": true });
    let files = exported(&mut doc, params.clone());
    let job = doc.export_start(&params).unwrap();
    let (mut made, mut finished) = (Vec::new(), false);
    while !finished {
        let report = doc.export_step(job).unwrap();
        finished = report["finished"] == true;
        let of_step = taken(&mut doc, &report);
        assert!(of_step.len() <= 1 && (!finished || of_step.len() == 1));
        made.extend(of_step);
        let part = number(&report["progress"]) * files.len() as f64;
        let done = made.len() as f64;
        assert!(done <= part + 1e-9 && part <= done + 1.0 + 1e-9, "each file before the next is begun: {done} of {part}");
    }
    assert!(files.len() == 2 && made == files);
    // What was not taken goes with an export that is stopped.
    let stopped = doc.export_start(&params).unwrap();
    let first = loop {
        let report = doc.export_step(stopped).unwrap();
        if report["outputs"] != json!([]) {
            break report["outputs"][0]["id"].clone();
        }
    };
    // An export at once beside it has files of its own: neither takes the other's away.
    let beside = run(&mut doc, "file.export", json!({ "format": "wav" }));
    let second = run(&mut doc, "file.export", json!({ "format": "wav" }));
    assert!(doc.take_output(beside["outputs"][0]["id"].as_str().unwrap(), None).is_err(), "the next one of its kind does");
    assert!(!doc.take_output(first.as_str().unwrap(), Some(4)).unwrap().is_empty());
    assert!(doc.export_cancel(stopped));
    assert!(doc.take_output(first.as_str().unwrap(), None).is_err());
    assert_eq!(taken(&mut doc, &second).len(), 1);
}

/// A stem that cannot be written ends the export, and the ones before it go too.
#[test]
fn an_export_that_fails_keeps_no_files() {
    let (mut doc, _) = two();
    let bass = json!({ "kind": "bass", "preset": "deepSub" });
    let loud = run(&mut doc, "track.add", json!({ "name": "Loud", "instrument": bass, "volume": 15 }))["id"].clone();
    let notes: Vec<Value> = (0..12).map(|n| json!({ "start": 0, "duration": BAR, "pitch": 30 + n, "velocity": 1 })).collect();
    let pattern = run(&mut doc, "pattern.add", json!({ "name": "All", "duration": BAR, "notes": notes }))["id"].clone();
    run(&mut doc, "clip.add", json!({ "track": loud, "pattern": pattern, "start": 0, "duration": BAR }));
    let job = doc.export_start(&json!({ "format": "wav", "stems": true })).unwrap();
    let mut made = Vec::new();
    let refused = loop {
        match doc.export_step(job) {
            Ok(report) => made.extend(report["outputs"].as_array().unwrap().iter().map(|output| output["id"].clone())),
            Err(refused) => break refused,
        }
    };
    assert!(refused.contains("Loud") && made.len() == 2, "{refused}: {made:?}");
    assert!(made.iter().all(|id| doc.take_output(id.as_str().unwrap(), None).is_err()));
}

/// A key may lie after all there is a time for; it does not come back at the start.
#[test]
fn a_key_past_all_time_is_not_heard_at_the_start() {
    let (mut doc, _) = song();
    run(&mut doc, "song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60 }] }));
    let before = run(&mut doc, "song.measure", json!({}))["loudness"].clone();
    let keys = json!([{ "time": 0, "value": 0, "easing": "hold" }, { "time": 36_000 * QUARTER, "value": -96 }]);
    run(&mut doc, "automation.set", json!({ "id": "track:master", "param": "volume", "keys": keys }));
    assert_eq!(run(&mut doc, "song.measure", json!({}))["loudness"], before);
}

/// FNV-1a of 32 bits.
fn digest(bytes: &[u8]) -> String {
    format!("{:08x}", bytes.iter().fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)))
}

/// A page makes the same file as a process: `web/tests/export.mjs` compares with the same numbers.
#[test]
fn the_sample_sounds_as_expected() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes = std::fs::read(repo.join("web/public/sample/Sample.kmusic")).unwrap();
    let mut doc = MusicDocument::open("Sample.kmusic", &bytes).unwrap();
    let expected: Value = serde_json::from_slice(&std::fs::read(repo.join("conformance/expected/sound.json")).unwrap()).unwrap();
    for depth in [16, 24] {
        let files = exported(&mut doc, json!({ "format": "wav", "bitDepth": depth }));
        assert_eq!(json!({ "bytes": files[0].1.len(), "fnv1a": digest(&files[0].1) }), expected["Sample.kmusic"][depth.to_string()], "{depth} bits");
    }
}
