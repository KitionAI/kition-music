//! Recordings: clips of audio tracks and samplers that play them, and where they sound. What is
//! expected is worked out here from the song's numbers.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_media_music::Take;
use kition_music_model::score::score;
use serde_json::{Value, json};

const RATE: u32 = 48_000;

/// The song with a track of kind audio, and a recording of three seconds: its bench, both ids.
fn recorded() -> (Bench, Value, Value) {
    let mut bench = Bench::new();
    let track = bench.run("track.add", json!({ "kind": "audio", "name": "Voice" }))["id"].clone();
    let recording = bench.try_record("Take 1", 'a', 3 * SECOND).unwrap()["id"].clone();
    (bench, track, recording)
}

/// The clips of a track: start, length and how far into the recording, in quarter notes.
fn clips(bench: &Bench, track: &Value) -> Vec<(f64, f64, f64)> {
    let quarters = |units: i64| units as f64 / QUARTER as f64;
    let track = bench.model.track(&id(&bare(&json!({ "id": track })))).unwrap();
    let mut clips: Vec<_> =
        track.clips.iter().map(|clip| (quarters(clip.start.units()), quarters(clip.duration.units()), quarters(clip.source_in.units()))).collect();
    clips.sort_by(|a, b| a.0.total_cmp(&b.0));
    clips
}

/// What the only track of kind audio plays: the samples of the song, and of the recording at the first.
fn takes(bench: &Bench, rate: u32) -> Vec<(u64, u64, i64)> {
    let score = score(&bench.model, rate).unwrap();
    let takes: Vec<Take> = score.parts.iter().flat_map(|part| part.takes.clone()).collect();
    takes.iter().map(|take| (take.start, take.end, take.from)).collect()
}

#[test]
fn a_file_is_added_once_and_named_again() {
    let mut bench = Bench::new();
    let first = bench.try_record("Take 1", 'a', 3 * SECOND).unwrap();
    assert_eq!((&first["added"], &first["duration"]), (&json!(true), &json!(3 * SECOND)));
    let again = bench.try_record("Other", 'a', 3 * SECOND).unwrap();
    assert_eq!((&again["added"], &again["id"]), (&json!(false), &first["id"]));
    let id = first["id"].clone();
    bench.run("recording.rename", json!({ "id": id, "name": "Voice" }));
    let told = &bench.read("file.inspect", json!({}))["recordings"];
    let asset = json!({ "asset": format!("kition-asset:{}", "a".repeat(64)), "mime": "audio/wav", "size": 1_000 });
    assert_eq!(*told, json!([{ "id": id, "name": "Voice", "asset": asset, "duration": 3 * SECOND, "clips": 0, "samplers": 0 }]));
    bench.refuses("recording.rename", json!({ "id": id, "name": " " }), &["`name`"]);
    bench.refuses("recording.rename", json!({ "id": "recording:gone", "name": "Voice" }), &["not-found", "recording:gone"]);
}

#[test]
fn a_song_takes_an_hour_of_recordings_each_of_half_an_hour() {
    let mut bench = Bench::new();
    let half = 30 * 60 * SECOND;
    assert!(bench.try_record("Empty", 'a', 0).unwrap_err().contains("holds no sound"));
    let long = bench.try_record("Long", 'a', half + 1).unwrap_err();
    assert!(long.contains("30:00 long") && long.contains("at most 30 minutes"), "{long}");
    bench.try_record("One", 'a', half).unwrap();
    bench.try_record("Two", 'b', half - SECOND).unwrap();
    bench.try_record("Last", 'c', SECOND).unwrap();
    let more = bench.try_record("More", 'd', 1).unwrap_err();
    assert!(more.contains("60:00 long together") && more.contains("an hour is the most"), "{more}");
}

#[test]
fn a_clip_plays_a_recording_to_its_end() {
    let (mut bench, track, recording) = recorded();
    let add = |start: f64, more: Value| {
        let mut params = json!({ "track": track, "recording": recording, "start": (start * QUARTER as f64) as i64 });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    // At 120 beats a minute three seconds are six quarter notes, and at 60 three: the first bar is fast.
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 120 }, { "start": BAR, "bpm": 60 }] }));
    bench.run("clip.add", add(0.0, json!({})));
    bench.run("clip.add", add(8.0, json!({})));
    bench.run("clip.add", add(12.0, json!({ "sourceIn": QUARTER })));
    bench.run("clip.add", add(16.0, json!({ "duration": 5 * QUARTER, "gain": -6, "fadeOut": QUARTER })));
    assert_eq!(clips(&bench, &track), [(0.0, 5.0, 0.0), (8.0, 3.0, 0.0), (12.0, 2.0, 1.0), (16.0, 5.0, 0.0)]);
    let second = |second: u64| second * u64::from(RATE);
    let expected = [(0, second(3), 0), (second(6), second(9), 0), (second(10), second(12), 48_000), (second(14), second(19), 0)];
    assert_eq!(takes(&bench, RATE), expected, "each at its own speed, from where the clip begins in it");

    bench.refuses("clip.add", add(24.0, json!({ "sourceIn": 3 * QUARTER })), &["`sourceIn`", "is over by then"]);
    bench.refuses("clip.add", add(1.0, json!({})), &["overlap"]);
    bench.refuses("clip.add", add(24.0, json!({ "pattern": "pattern:riff" })), &["either `pattern` or `recording`"]);
    bench.refuses("clip.add", json!({ "track": track, "start": 24 * QUARTER }), &["either `pattern` or `recording`"]);
    bench.refuses("clip.add", json!({ "track": track, "pattern": "pattern:riff", "start": 24 * QUARTER }), &["kind audio", "kind instrument"]);
    bench.refuses("clip.add", json!({ "track": "track:bass", "recording": recording, "start": 24 * QUARTER }), &["plays patterns", "sampler"]);
    bench.refuses("clip.add", json!({ "track": track, "recording": "recording:gone", "start": 24 * QUARTER }), &["not-found"]);
}

/// Whatever the tempos, the parts of a split clip play the samples the whole did.
#[test]
fn a_split_recording_sounds_as_it_did() {
    let (mut bench, track, recording) = recorded();
    bench.run(
        "song.setTempo",
        json!({ "tempos": [{ "start": 0, "bpm": 97 }, { "start": BAR + 311, "bpm": 141, "ramp": true }, { "start": 2 * BAR, "bpm": 63 }] }),
    );
    let start = QUARTER / 3;
    bench.run("clip.add", json!({ "track": track, "recording": recording, "start": start, "sourceIn": 2 * QUARTER + 77, "duration": 2 * BAR }));
    for rate in [48_000, 44_100] {
        let [(first, last, from)] = takes(&bench, rate)[..] else { panic!("one take") };
        // Before the song starts, too, a beat lasts as long as the first tempo says.
        let sample = |quarter: f64| (quarter * 60.0 / 97.0 * f64::from(rate)).round() as i64;
        assert_eq!(from, sample(1.0 / 3.0) - sample(1.0 / 3.0 - 2.0 - 77.0 / QUARTER as f64), "{rate}");
        for at in [start + 1, QUARTER + 5, BAR, BAR + 311, 2 * BAR - 7, start + 2 * BAR - 1] {
            let clip = bench.model.track(&id(&bare(&json!({ "id": track })))).unwrap().clips[0].id.as_str().to_owned();
            bench.run("clip.split", json!({ "id": format!("clip:{clip}"), "time": at }));
            let [one, two] = takes(&bench, rate)[..] else { panic!("two takes") };
            assert_eq!((one.0, one.1, two.1, one.2), (first, two.0, last, from), "{rate} {at}: they join");
            assert_eq!(two.0 as i64 - two.2, first as i64 - from, "{rate} {at}: the second goes on with the same sample");
            bench.state.undo().unwrap();
            bench.model = kition_music_kdm::SongModel::read(&bench.state).unwrap();
        }
    }
}

#[test]
fn a_recording_starts_where_its_clip_is_moved_to() {
    let (mut bench, track, recording) = recorded();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 120 }, { "start": BAR, "bpm": 60 }] }));
    let clip = bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 0 }))["id"].clone();
    bench.run("clip.move", json!({ "ids": [clip], "startBy": 2 * BAR }));
    // Two seconds for the first bar and four for the second; five quarter notes are five seconds there.
    assert_eq!(takes(&bench, RATE), [(6 * 48_000, 11 * 48_000, 0)]);
    let other = bench.run("track.add", json!({ "kind": "audio", "name": "Choir" }))["id"].clone();
    bench.run("clip.move", json!({ "ids": [clip], "track": other }));
    assert_eq!((clips(&bench, &track).len(), clips(&bench, &other)), (0, vec![(8.0, 5.0, 0.0)]));
    bench.refuses("clip.move", json!({ "ids": [clip], "track": "track:bass" }), &["kind instrument", "plays patterns"]);
    bench.refuses("clip.move", json!({ "ids": ["clip:c1"], "track": other }), &["kind audio", "plays recordings"]);
    bench.refuses("clip.makeUnique", json!({ "id": clip }), &["its clips share it"]);
}

/// A clip that is moved or copied begins at the moment of its recording at which it began, also where the
/// tempo is another: a recording over a fast part and a slow one, cut where they meet.
#[test]
fn a_clip_begins_at_the_same_moment_of_its_recording_wherever_it_goes() {
    let cut = || {
        let (mut bench, track, _) = recorded();
        bench.run("edit.delete", json!({ "ids": ["section:intro", "section:main"] }));
        bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 120 }, { "start": 4 * BAR, "bpm": 90 }] }));
        for (name, start) in [("Fast", 0), ("Slow", 4 * BAR)] {
            bench.run("section.add", json!({ "name": name, "start": start, "duration": 4 * BAR }));
        }
        let long = bench.try_record("Long", 'b', 120 * SECOND).unwrap()["id"].clone();
        let clip = bench.run("clip.add", json!({ "track": track, "recording": long, "start": 0, "duration": 8 * BAR }))["id"].clone();
        let second = bench.run("clip.split", json!({ "id": clip, "time": 4 * BAR }))["ids"][1].clone();
        (bench, track, second)
    };
    let section = |bench: &Bench, name: &str| {
        let told = bench.read("file.inspect", json!({}));
        told["sections"].as_array().unwrap().iter().find(|section| section["name"] == name).unwrap()["id"].clone()
    };
    // From which sample of the recording each clip plays, by where it starts.
    let begin = |bench: &Bench| {
        let mut takes = takes(bench, RATE);
        takes.sort_unstable();
        takes.iter().map(|take| take.2).collect::<Vec<_>>()
    };
    let eight = 8 * i64::from(RATE);
    let (bench, _, _) = cut();
    assert_eq!(begin(&bench), [0, eight]);

    let (mut bench, _, second) = cut();
    bench.run("edit.duplicate", json!({ "ids": [second] }));
    assert_eq!(begin(&bench), [0, eight, eight], "edit.duplicate of a clip");

    let (mut bench, _, second) = cut();
    bench.run("clip.move", json!({ "ids": [second], "startBy": 2 * BAR }));
    assert_eq!(begin(&bench), [0, eight], "clip.move");
    // And back over the change of the tempo.
    let other = bench.run("track.add", json!({ "kind": "audio", "name": "Choir" }))["id"].clone();
    bench.run("clip.move", json!({ "ids": [second], "startBy": -5 * BAR, "track": other }));
    assert_eq!(begin(&bench), [0, eight], "clip.move to a faster part");
    bench.run("clip.set", json!({ "id": second, "start": 7 * BAR }));
    assert_eq!(begin(&bench), [0, eight], "clip.set of the start alone");
    bench.run("clip.set", json!({ "id": second, "start": 8 * BAR, "sourceIn": 0 }));
    assert_eq!(begin(&bench), [0, 0], "clip.set that says how far in");

    let (mut bench, _, _) = cut();
    let slow = section(&bench, "Slow");
    bench.run("edit.duplicate", json!({ "ids": [slow] }));
    assert_eq!(begin(&bench), [0, eight, eight], "edit.duplicate of a section");

    let (mut bench, track, _) = cut();
    let (slow, fast) = (section(&bench, "Slow"), section(&bench, "Fast"));
    bench.run("section.move", json!({ "id": slow, "before": fast }));
    assert_eq!(begin(&bench), [eight, 0], "section.move");
    assert_eq!(clips(&bench, &track), [(0.0, 16.0, 12.0), (16.0, 16.0, 0.0)], "eight seconds are twelve quarter notes there");
}

/// A change of the tempo leaves a recording at the beat at which it starts, so the parts of one that was
/// cut still join, and the later part begins at another moment of it.
#[test]
fn a_change_of_the_tempo_leaves_a_recording_at_its_beat() {
    let (mut bench, track, _) = recorded();
    let long = bench.try_record("Long", 'b', 120 * SECOND).unwrap()["id"].clone();
    let clip = bench.run("clip.add", json!({ "track": track, "recording": long, "start": BAR, "duration": 2 * BAR }))["id"].clone();
    bench.run("clip.split", json!({ "id": clip, "time": 2 * BAR }));
    let before = clips(&bench, &track);
    let second = u64::from(RATE);
    assert_eq!(takes(&bench, RATE), [(2 * second, 4 * second, 0), (4 * second, 6 * second, 2 * 48_000)]);
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60 }] }));
    assert_eq!(clips(&bench, &track), before);
    assert_eq!(takes(&bench, RATE), [(4 * second, 8 * second, 0), (8 * second, 12 * second, 4 * 48_000)]);
}

#[test]
fn a_clip_is_given_another_recording() {
    let (mut bench, track, recording) = recorded();
    let clip = bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 0 }))["id"].clone();
    let other = bench.try_record("Take 2", 'b', SECOND).unwrap()["id"].clone();
    bench.run(
        "clip.set",
        json!({ "id": clip, "recording": other, "sourceIn": QUARTER, "duration": 2 * BAR, "gain": -3, "fadeIn": QUARTER, "muted": false }),
    );
    let told = &bench.read("file.inspect", json!({}))["recordings"];
    assert_eq!([&told[0]["clips"], &told[1]["clips"]], [&json!(0), &json!(1)]);
    bench.refuses("clip.set", json!({ "id": clip, "pattern": "pattern:riff" }), &["kind audio"]);
    bench.refuses("clip.set", json!({ "id": "clip:c1", "recording": other }), &["kind instrument"]);
    bench.run("clip.set", json!({ "id": clip, "muted": true }));
    assert!(takes(&bench, RATE).is_empty(), "a muted clip plays nothing");
}

#[test]
fn copies_play_the_same_recording() {
    let (mut bench, track, recording) = recorded();
    let clip = bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 2 * BAR, "sourceIn": QUARTER }))["id"].clone();
    bench.run("edit.duplicate", json!({ "ids": [clip] }));
    assert_eq!(clips(&bench, &track), [(8.0, 5.0, 1.0), (13.0, 5.0, 1.0)], "right after it");
    let copy = bench.run("edit.duplicate", json!({ "ids": [track] }))["ids"][0].clone();
    assert_eq!(clips(&bench, &copy), clips(&bench, &track));
    assert_eq!(bench.model.recordings.len(), 1);
    // The second bar of four of the section `Main`, and what of it lies in the section.
    let before = clips(&bench, &track);
    bench.run("edit.duplicate", json!({ "ids": ["section:main"] }));
    let after = clips(&bench, &track);
    assert_eq!(after[..2], before[..]);
    assert_eq!(after[2..], [(24.0, 5.0, 1.0), (29.0, 5.0, 1.0)], "a section plays again with its recordings");
    bench.refuses("edit.duplicate", json!({ "ids": [recording] }), &["is not duplicated"]);
}

#[test]
fn a_recording_that_is_played_is_not_deleted_alone() {
    let (mut bench, track, recording) = recorded();
    let clip = bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 0 }))["id"].clone();
    let keys = bench.run("track.add", json!({ "name": "Keys", "instrument": { "kind": "sampler", "recording": recording } }))["id"].clone();
    let words = |id: &Value| id.as_str().unwrap().to_owned();
    bench.refuses("edit.delete", json!({ "ids": [recording] }), &[&words(&clip), &words(&keys), "clip.set", "instrument.set"]);
    bench.refuses("edit.delete", json!({ "ids": [recording, clip] }), &[&words(&keys)]);
    bench.run("edit.delete", json!({ "ids": [recording, track, keys] }));
    assert!(bench.model.recordings.is_empty());
}

#[test]
fn a_sampler_has_a_recording_and_no_other_instrument_has() {
    let (mut bench, _, recording) = recorded();
    let sampler = |recording: Value| json!({ "name": "Keys", "instrument": { "kind": "sampler", "preset": "keys", "recording": recording } });
    let keys = bench.run("track.add", sampler(recording.clone()))["id"].clone();
    let told = bench.read("file.inspect", json!({}));
    let own = told["tracks"].as_array().unwrap().iter().find(|track| track["id"] == keys).unwrap();
    assert_eq!((&own["instrument"]["recording"], &told["recordings"][0]["samplers"]), (&recording, &json!(1)));
    bench.refuses(
        "track.add",
        json!({ "name": "Keys", "instrument": { "kind": "sampler" } }),
        &["`recording`", "required for a sampler", "recording.add"],
    );
    bench.refuses("track.add", sampler(json!("recording:gone")), &["not-found"]);
    bench.refuses("track.add", json!({ "name": "Keys", "instrument": { "kind": "bass", "recording": recording } }), &["is for a sampler"]);
    bench.refuses("track.add", json!({ "kind": "audio", "name": "Voice", "instrument": { "kind": "bass" } }), &["one of kind audio has none"]);
    bench.refuses("instrument.change", json!({ "id": "track:lead", "kind": "sampler" }), &["`recording`", "required for a sampler"]);
    bench.run("instrument.change", json!({ "id": "track:lead", "kind": "sampler", "recording": recording }));
    let other = bench.try_record("Take 2", 'b', SECOND).unwrap()["id"].clone();
    bench.run("instrument.set", json!({ "id": "track:lead", "recording": other }));
    bench.run("instrument.set", json!({ "id": "track:lead", "params": { "root": 48 }, "recording": recording }));
    bench.refuses("instrument.set", json!({ "id": "track:bass", "recording": other }), &["is for a sampler"]);
    bench.refuses("instrument.set", json!({ "id": "track:lead" }), &["`params`", "`recording`"]);
    bench.run("instrument.change", json!({ "id": "track:lead", "kind": "bass" }));
    assert!(bench.model.track(&id("lead")).unwrap().instrument.as_ref().unwrap().recording.is_none());
    // A copy of a track plays what the track does.
    let copy = bench.run("edit.duplicate", json!({ "ids": [keys] }))["ids"][0].clone();
    let copy = bench.model.track(&id(&bare(&json!({ "id": copy })))).unwrap();
    assert_eq!(copy.instrument.as_ref().unwrap().recording.as_ref().map(|id| id.as_str().to_owned()), Some(bare(&json!({ "id": recording }))));
}

/// The score names what a sampler plays and what takes play by the file and the sample rate, not by the
/// recording: an edit changes neither.
#[test]
fn a_score_names_the_same_sound_after_any_edit() {
    let (mut bench, track, recording) = recorded();
    bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 0 }));
    bench.run("track.add", json!({ "name": "Keys", "instrument": { "kind": "sampler", "recording": recording } }));
    let names = |bench: &Bench, rate: u32| {
        let score = score(&bench.model, rate).unwrap();
        let mut names: Vec<u64> = score.parts.iter().flat_map(|part| part.takes.iter().map(|take| take.sound).chain(part.sound)).collect();
        names.dedup();
        names
    };
    let before = names(&bench, RATE);
    assert_eq!(before.len(), 1);
    assert_ne!(names(&bench, 44_100), before);
    bench.run("recording.rename", json!({ "id": recording, "name": "Other" }));
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 71 }] }));
    assert_eq!(names(&bench, RATE), before);
}

/// The gain of a clip holds to its end, also when the next one starts right there at another level.
#[test]
fn clips_that_join_keep_their_own_levels() {
    let (mut bench, track, recording) = recorded();
    bench.run("clip.add", json!({ "track": track, "recording": recording, "start": 0, "duration": BAR }));
    bench.run("clip.add", json!({ "track": track, "recording": recording, "start": BAR, "duration": BAR, "gain": -20 }));
    let score = score(&bench.model, RATE).unwrap();
    let gain = score.parts.iter().find(|part| !part.takes.is_empty()).unwrap().gain.clone().unwrap();
    // 120 beats a minute: two seconds a bar.
    let at = |second: f64| gain.at((second * f64::from(RATE)) as u64);
    assert_eq!([at(0.0), at(1.0), at(1.99)], [1.0; 3]);
    assert!((0.1..1.0).contains(&at(1.997)), "it moves in the last thousandths of a second, without a jump");
    assert!((at(2.0) - 0.1).abs() < 1e-6 && (at(3.9) - 0.1).abs() < 1e-6);
}
