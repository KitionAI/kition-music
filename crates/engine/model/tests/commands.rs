//! Each command: what it changes, what it refuses. The bench checks undo, redo and the song's rules
//! after every one of them.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_music_model::timeline::{tempo_steps, value_at};
use serde_json::{Value, json};

fn notes(bench: &Bench, pattern: &str) -> Vec<(i64, i64, u8)> {
    bench.model.pattern(&id(pattern)).unwrap().notes.iter().map(|note| (note.start.units(), note.duration.units(), note.pitch)).collect()
}

#[test]
fn a_song_is_made_from_nothing() {
    let mut bench =
        Bench::on(kition_music_kdm::create_kdm_state("New", kition_kit::kdm::ActorId::random(), &kition_kit::kdm::Origin::system("create")).unwrap());
    bench.run("song.set", json!({ "tonic": "dFlat", "scale": "minor", "swing": 0.4, "swingGrid": "sixteenth", "sampleRate": 48000 }));
    let answer = bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 90 }] }));
    assert_eq!(answer, json!({ "duration": 0, "bars": 0 }));
    let track = bench.run("track.add", json!({ "name": "Keys", "instrument": { "kind": "electricPiano", "params": {} } }))["id"].clone();
    let made = bench.run(
        "pattern.add",
        json!({ "name": "Chords", "duration": BAR, "notes": [
        { "start": 0, "duration": BAR, "pitch": 60 }, { "start": 0, "duration": BAR, "pitch": 63, "velocity": 0.5 }
    ] }),
    );
    assert_eq!(made["notes"].as_array().unwrap().len(), 2);
    bench.run("clip.add", json!({ "track": track, "pattern": made["id"], "start": 0, "duration": 4 * BAR }));
    let song = bench.read("file.inspect", json!({}));
    // Four bars of 4/4 at 90 bpm.
    assert_eq!((&song["bars"], &song["duration"]), (&json!(4), &json!(4 * 4 * 60 * SECOND / 90)));
    assert_eq!(song["tracks"][0]["instrument"]["kind"], "electricPiano");
    assert_eq!(song["tracks"][1]["kind"], "master");
    assert_eq!((&song["patterns"][0]["notes"], &song["patterns"][0]["clips"]), (&json!(2), &json!(1)));
}

#[test]
fn the_key_can_be_taken_away() {
    let mut bench = Bench::new();
    bench.run("song.set", json!({ "tonic": "a", "scale": "minor" }));
    bench.run("song.set", json!({ "tonic": null, "scale": null }));
    assert!(bench.model.tonic.is_none() && bench.model.scale.is_none());
    bench.refuses("song.set", json!({ "sampleRate": 96000 }), &["sampleRate", "44100 or 48000"]);
}

#[test]
fn meters_that_would_leave_a_section_inside_a_bar_are_refused() {
    let mut bench = Bench::new();
    bench.refuses("song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 3, "denominator": 4 }] }), &["Intro", "bar"]);
    let answer = bench.run("song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 2, "denominator": 4 }] }));
    assert_eq!(answer["bars"], 12);
}

#[test]
fn a_section_lies_on_bar_lines_beside_the_others() {
    let mut bench = Bench::new();
    let add = |start: i64, duration: i64| json!({ "name": "End", "start": start, "duration": duration });
    bench.refuses("section.add", add(6 * BAR + QUARTER, BAR), &["bar 7", "24 to 28"]);
    bench.refuses("section.add", add(5 * BAR, BAR), &["Main", "8 to 24"]);
    bench.run("section.add", add(6 * BAR, 2 * BAR));
    bench.refuses("section.set", json!({ "id": "section:main", "phrase": 3 * BAR }), &["phrase", "whole"]);
    bench.run("section.set", json!({ "id": "section:main", "phrase": 2 * BAR, "color": null }));
    bench.run("section.set", json!({ "id": "section:main", "phrase": null, "fit": "fixed" }));
    bench.run("section.rename", json!({ "id": "main", "name": "Chorus" }));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Chorus".into(), 2, 4), ("End".into(), 6, 2)]);
}

#[test]
fn a_section_moves_with_its_music() {
    let mut bench = Bench::new();
    let before = bench.heard();
    let answer = bench.run("section.move", json!({ "id": "section:main", "before": "section:intro" }));
    assert_eq!(answer, json!({ "start": 0 }));
    assert_eq!(bench.sections(), [("Main".into(), 0, 4), ("Intro".into(), 4, 2)]);
    assert_eq!(bench.clips("lead"), [(0.0, 4.0, "riff".into()), (16.0, 8.0, "riff".into())]);
    // Every pattern is one bar, so what the bass plays sounds the same wherever it is cut.
    let bass = |heard: &[(String, i64, i64, u8)]| heard.iter().filter(|note| note.0 == "instrument").count();
    assert_eq!(bass(&before), bass(&bench.heard()));
    bench.run("section.move", json!({ "id": "section:main" }));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Main".into(), 2, 4)]);
    assert_eq!(bench.heard(), before);
}

/// The stretches of a song made again, from where to where it was, one after another.
type Stretches<'a> = &'a [(i64, i64)];

/// An automation goes with the music, up to the end of the song and past it: after a section is played twice or
/// moved, it has at every beat the value it had there.
#[test]
fn an_automation_goes_with_the_sections() {
    let keys = |bench: &Bench| bench.model.track(&id("lead")).unwrap().automations[0].keys.clone();
    let swell = json!([
        { "time": 0, "value": -12 }, { "time": BAR + QUARTER, "value": 3 }, { "time": 2 * BAR, "value": 0 }, { "time": 6 * BAR, "value": -60 }
    ]);
    let duplicate = |id: &str| ("edit.duplicate", json!({ "ids": [id] }));
    let cases: [(_, Stretches<'_>); 4] = [
        (duplicate("section:main"), &[(0, 6), (2, 6)]),
        (duplicate("section:intro"), &[(0, 2), (0, 6)]),
        (("section.move", json!({ "id": "section:main", "before": "section:intro" })), &[(2, 6), (0, 2)]),
        (("section.move", json!({ "id": "section:intro" })), &[(2, 6), (0, 2)]),
    ];
    for ((command, params), stretches) in cases {
        for late in [None, Some(-6)] {
            let mut bench = Bench::new();
            let mut all = swell.clone();
            all.as_array_mut().unwrap().extend(late.map(|value| json!({ "time": 8 * BAR, "value": value })));
            bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": all }));
            let before = keys(&bench);
            bench.run(command, params.clone());
            let (after, mut start) = (keys(&bench), 0);
            for (from, to) in stretches {
                for at in (from * BAR..to * BAR).step_by(QUARTER as usize / 4) {
                    let (is, was) = (value_at(&after, start + at - from * BAR), value_at(&before, at));
                    assert!((is - was).abs() < 0.01, "{command} {params}: {is} at {start} + {at}, not {was}");
                }
                start += (to - from) * BAR;
            }
            if stretches.last().unwrap().1 == 6 {
                assert!((value_at(&after, start) + 60.0).abs() < 0.01, "the fade comes to its end: {after:?}");
            }
            // What comes after the song still comes so long after its end.
            if let Some(value) = late {
                assert_eq!(after.last().map(|key| (key.time.units(), key.value)), Some((start + 2 * BAR, f64::from(value))), "{after:?}");
            }
        }
    }
}

/// A tempo that moves does so as before wherever its music is played: in a section that is played twice, in its
/// copy, and in what a cut through it leaves.
#[test]
fn a_ramp_sounds_the_same_after_a_section_is_duplicated() {
    let ramp = |end: i64| json!([{ "start": 0, "bpm": 60, "ramp": true }, { "start": end, "bpm": 180 }]);
    let steps = |bench: &Bench| tempo_steps(&bench.model.map);
    // As in a section of its own that a ramp fills.
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": ramp(2 * BAR) }));
    let before = steps(&bench);
    bench.run("edit.duplicate", json!({ "ids": ["section:intro"] }));
    let after = steps(&bench);
    assert_eq!(before[0], (0, 61_875));
    assert_eq!(after[..32], before[..32]);
    assert_eq!(after.iter().rev().take(33).rev().map(|(at, bpm)| (at - 2 * BAR, *bpm)).collect::<Vec<_>>(), before);

    let duplicate = |id: &str| ("edit.duplicate", json!({ "ids": [id] }));
    let cases: [(_, i64, Stretches<'_>); 5] = [
        (duplicate("section:intro"), 4, &[(0, 2), (0, 6)]),
        (duplicate("section:main"), 4, &[(0, 6), (2, 6)]),
        (duplicate("section:main"), 6, &[(0, 6), (2, 6)]),
        (duplicate("section:main"), 9, &[(0, 6), (2, 6)]),
        (("section.move", json!({ "id": "section:intro" })), 9, &[(2, 6), (0, 2)]),
    ];
    for ((command, params), end, stretches) in cases {
        let mut bench = Bench::new();
        bench.run("song.setTempo", json!({ "tempos": ramp(end * BAR) }));
        let before = bench.model.map.timing().unwrap();
        bench.run(command, params.clone());
        let after = bench.model.map.timing().unwrap();
        let beat = |at: i64| kition_music_kdm::Beat::new(at).unwrap();
        let mut start = 0;
        for (from, to) in stretches {
            for at in (from * BAR..to * BAR).step_by(QUARTER as usize / 4) {
                let (is, was) = (after.milli_bpm_at(beat(start + at - from * BAR)), before.milli_bpm_at(beat(at)));
                assert!(is.abs_diff(was) <= 1, "{command} {params}, to bar {end}: {is} at {start} + {at}, not {was}");
            }
            let long = |timing: &kition_kit::kdm::music_map::Timing, from: i64, to: i64| {
                timing.tick_at(beat(to)).unwrap().ticks() - timing.tick_at(beat(from)).unwrap().ticks()
            };
            let (is, was) = (long(&after, start, start + (to - from) * BAR), long(&before, from * BAR, to * BAR));
            assert!((is - was).abs() < SECOND / 10_000, "{command} {params}, to bar {end}: bars {from} to {to} take {is}, not {was}");
            start += (to - from) * BAR;
        }
        // The ramp still comes to its end after the song.
        if end > 6 {
            assert_eq!(bench.model.map.tempos.last().map(|tempo| (tempo.start.units(), tempo.milli_bpm)), Some((start + (end - 6) * BAR, 180_000)));
        }
    }
}

/// A cut may lie inside a step of a ramp, which need not begin on a sixteenth note: what is left of the step sounds
/// as it did, and the steps after it start where they did.
#[test]
fn a_ramp_that_is_cut_inside_a_step_sounds_the_same() {
    let from = 3 * QUARTER + 13 * QUARTER / 16;
    let beat = |at: i64| kition_music_kdm::Beat::new(at).unwrap();
    // One step alone, one that ends before the second section does, and one that goes on after it.
    for to in [from + QUARTER / 4, 7 * QUARTER, 9 * QUARTER] {
        for (id, stretches) in [("section:intro", [(0, 1), (0, 1), (1, 2), (2, 3)]), ("section:main", [(0, 1), (1, 2), (1, 2), (2, 3)])] {
            let mut bench = Bench::new();
            bench.run("section.set", json!({ "id": "section:intro", "duration": BAR }));
            bench.run("section.set", json!({ "id": "section:main", "start": BAR, "duration": BAR, "phrase": null }));
            bench.run(
                "song.setTempo",
                json!({ "tempos": [{ "start": 0, "bpm": 60 }, { "start": from, "bpm": 60, "ramp": true }, { "start": to, "bpm": 180 }] }),
            );
            let before = bench.model.map.timing().unwrap();
            bench.run("edit.duplicate", json!({ "ids": [id] }));
            let after = bench.model.map.timing().unwrap();
            for (nth, (first, last)) in (0..).zip(stretches) {
                for at in (first * BAR..last * BAR).step_by(QUARTER as usize / 32) {
                    let place = nth * BAR + at - first * BAR;
                    let (is, was) = (after.milli_bpm_at(beat(place)), before.milli_bpm_at(beat(at)));
                    assert!(is.abs_diff(was) <= 1, "{id}, a ramp to {to}: {is} at {place}, not {was}");
                }
            }
        }
    }
}

#[test]
fn tracks_play_into_submixes_but_never_in_a_circle() {
    let mut bench = Bench::new();
    let drums = bench.run(
        "track.add",
        json!({ "name": "Drums", "instrument": { "kind": "drums" }, "before": "track:bass", "output": "track:room", "volume": -3, "pan": 0.1 }),
    )["id"]
        .clone();
    assert_eq!(bench.model.tracks.iter().map(|track| track.name.as_str()).collect::<Vec<_>>()[1], "Drums");
    let bus = bench.run("track.add", json!({ "name": "Bus", "kind": "submix" }))["id"].clone();
    bench.run("track.set", json!({ "id": "track:room", "output": bus }));
    bench.refuses("track.set", json!({ "id": bus, "output": "track:room" }), &["circle"]);
    bench.refuses("send.add", json!({ "track": bus, "submix": "track:room" }), &["circle"]);
    bench.refuses("track.set", json!({ "id": drums, "output": "track:lead" }), &["output", "submix"]);
    bench.refuses("track.set", json!({ "id": "track:master", "output": bus }), &["master"]);
    bench.run("track.set", json!({ "id": drums, "muted": true, "solo": true, "output": "track:master", "volume": -96 }));
    bench.run("track.set", json!({ "id": drums, "muted": false }));
    bench.run("track.rename", json!({ "id": drums, "name": "Kit" }));
    bench.run("track.move", json!({ "id": drums }));
    let last = &bench.model.tracks[bench.model.tracks.len() - 2];
    assert!(last.name == "Kit" && !last.muted && last.solo && last.output.is_none());
    bench.refuses("track.move", json!({ "id": "track:master" }), &["last"]);
    bench.refuses("track.add", json!({ "name": "X" }), &["instrument", "preset.list"]);
    bench.refuses("track.add", json!({ "name": "X", "kind": "submix", "instrument": { "kind": "bass" } }), &["submix has none"]);
}

#[test]
fn instruments_change_and_keep_to_their_ranges() {
    let mut bench = Bench::new();
    bench.run("instrument.set", json!({ "id": "track:lead", "params": { "cutoff": 1200, "resonance": 0.5 } }));
    bench.run("instrument.set", json!({ "id": "track:lead", "params": { "cutoff": null } }));
    let params = &bench.model.track(&id("lead")).unwrap().instrument.as_ref().unwrap().params;
    assert_eq!(params.iter().map(|(name, value)| (name.as_str(), *value)).collect::<Vec<_>>(), [("resonance", 0.5)]);
    bench.refuses("instrument.set", json!({ "id": "track:lead", "params": { "cutoff": 5 } }), &["cutoff", "20 to 20000 Hz"]);
    bench.refuses("instrument.set", json!({ "id": "track:lead", "params": { "wobble": 5 } }), &["wobble", "cutoff"]);
    bench.refuses("instrument.set", json!({ "id": "track:room", "params": {} }), &["submix", "instrument"]);
    bench.run("automation.set", json!({ "id": "instrument:lead-sound", "param": "cutoff", "keys": [{ "time": 0, "value": 400 }] }));
    let new = bench.run("instrument.change", json!({ "id": "track:lead", "kind": "bass" }));
    assert_ne!(new["id"], "instrument:lead-sound");
    assert!(!bench.state.exists(&id("lead-sound")));
    bench.refuses("instrument.change", json!({ "id": "track:lead", "kind": "theremin" }), &["theremin", "electricPiano"]);
}

#[test]
fn effects_are_added_set_and_put_in_order() {
    let mut bench = Bench::new();
    let effect = bench
        .run("effect.apply", json!({ "id": "track:lead", "effect": { "kind": "reverb", "mix": 0.2, "enabled": false }, "before": "effect:echo" }));
    let kinds = |bench: &Bench| bench.model.track(&id("lead")).unwrap().effects.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>();
    assert_eq!(kinds(&bench), ["reverb", "delay"]);
    bench.run("effect.move", json!({ "id": effect["id"] }));
    assert_eq!(kinds(&bench), ["delay", "reverb"]);
    bench.run("effect.move", json!({ "id": effect["id"], "before": "effect:echo" }));
    assert_eq!(kinds(&bench), ["reverb", "delay"]);
    bench.run("effect.set", json!({ "id": effect["id"], "enabled": true, "mix": 1 }));
    bench.refuses("effect.set", json!({ "id": effect["id"], "params": { "nothing": 1 } }), &["nothing"]);
    bench.refuses("effect.apply", json!({ "id": "track:lead", "effect": { "kind": "autotune" } }), &["autotune", "reverb"]);
    bench.run("effect.apply", json!({ "id": "track:master", "effect": { "kind": "limiter" } }));
}

#[test]
fn sends_go_to_submixes() {
    let mut bench = Bench::new();
    let send = bench.run("send.add", json!({ "track": "track:bass", "submix": "track:room", "level": -20, "preFader": true }));
    bench.run("send.set", json!({ "id": send["id"], "level": -10, "preFader": false }));
    let sends = &bench.model.track(&id("bass")).unwrap().sends;
    assert!(sends.len() == 1 && sends[0].level == -10.0 && !sends[0].pre_fader);
    bench.refuses("send.add", json!({ "track": "track:bass", "submix": "track:lead" }), &["submix"]);
}

#[test]
fn an_automation_is_written_whole_and_an_empty_one_goes() {
    let mut bench = Bench::new();
    let keys = json!([{ "time": 0, "value": -96 }, { "time": BAR, "value": 0, "easing": [0.4, 0, 0.6, 1] }]);
    let automation = bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": keys }));
    assert_eq!(bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": [{ "time": 0, "value": -6 }] })), automation);
    assert_eq!(bench.model.track(&id("lead")).unwrap().automations[0].keys.len(), 1);
    assert_eq!(bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": [] })), json!({}));
    assert!(bench.model.track(&id("lead")).unwrap().automations.is_empty());
    bench.run("automation.set", json!({ "id": "send:to-room", "param": "level", "keys": keys }));
    bench.run("automation.set", json!({ "id": "effect:echo", "param": "mix", "keys": [] }));
    bench.refuses("automation.set", json!({ "id": "track:lead", "param": "cutoff", "keys": [] }), &["cutoff", "volume, pan"]);
    bench.refuses("automation.set", json!({ "id": "track:lead", "param": "pan", "keys": [{ "time": 0, "value": 3 }] }), &["keys[0].value"]);
    bench.refuses(
        "automation.set",
        json!({ "id": "track:lead", "param": "pan", "keys": [{ "time": 5, "value": 0 }, { "time": 5, "value": 0 }] }),
        &["keys[1].time"],
    );
}

/// A value belongs to one object, and only its id changes it: asked of another of the same track, the refusal
/// names the one that has it.
#[test]
fn an_automation_asked_of_the_wrong_object_names_the_right_one() {
    let mut bench = Bench::new();
    let other = bench.run("effect.apply", json!({ "id": "track:lead", "effect": { "kind": "reverb" } }))["id"].as_str().unwrap().to_owned();
    let set = |id: &str, param: &str| json!({ "id": id, "param": param, "keys": [{ "time": 0, "value": 0.5 }] });
    bench.refuses(
        "automation.set",
        set("track:lead", "cutoff"),
        &["here is volume, pan; for \"cutoff\"", "the track's instrument, instrument:lead-sound"],
    );
    bench.refuses("automation.set", set("track:lead", "level"), &["the track's send, send:to-room"]);
    bench.refuses("automation.set", set("track:lead", "mix"), &["the track's effect, effect:echo", &format!("or the track's effect, {other}")]);
    bench.refuses("automation.set", set("instrument:lead-sound", "pan"), &["here is shape", "for \"pan\" `id` is the track, track:lead"]);
    bench.refuses("automation.set", set("effect:echo", "cutoff"), &["the track's instrument, instrument:lead-sound"]);
    // Of what no object of the track has, it names none.
    for (id, param) in [("track:lead", "wobble"), ("track:room", "cutoff")] {
        let refused = bench.try_run("automation.set", set(id, param)).unwrap_err().to_string();
        assert!(refused.ends_with("here is volume, pan"), "{refused}");
    }
}

/// The id of a track's instrument is in the answer that makes the track.
#[test]
fn a_new_track_tells_its_instrument() {
    let mut bench = Bench::new();
    let made = bench.run("track.add", json!({ "name": "Strings", "instrument": { "kind": "subtractive" } }));
    bench.run("automation.set", json!({ "id": made["instrument"], "param": "cutoff", "keys": [{ "time": 0, "value": 400 }] }));
    let track = bench.model.tracks.iter().find(|track| track.name == "Strings").unwrap();
    assert_eq!(made["id"], format!("track:{}", track.id.as_str()));
    assert_eq!(track.instrument.as_ref().unwrap().automations[0].param, "cutoff");
    let submix = bench.run("track.add", json!({ "name": "Hall", "kind": "submix" }));
    assert!(submix.get("instrument").is_none(), "{submix}");
}

#[test]
fn notes_are_added_all_or_none() {
    let mut bench = Bench::new();
    let note = |start: i64, pitch: i64| json!({ "start": start, "duration": QUARTER, "pitch": pitch });
    let made = bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": [note(3 * QUARTER, 72), note(0, 48)] }));
    assert_eq!(made["ids"].as_array().unwrap().len(), 2);
    assert_eq!(notes(&bench, "riff").len(), 5);
    bench.refuses("note.add", json!({ "pattern": "pattern:riff", "notes": [note(0, 60), note(0, 128)] }), &["notes[1].pitch", "0 to 127"]);
    bench.refuses(
        "note.add",
        json!({ "pattern": "pattern:riff", "notes": [{ "start": 0, "duration": 0, "pitch": 60 }] }),
        &["notes[0].duration", "above 0"],
    );
    bench.refuses("note.add", json!({ "pattern": "pattern:none", "notes": [] }), &["not-found", "none"]);
    let many: Vec<Value> = (0..2_001).map(|_| note(0, 60)).collect();
    bench.refuses("note.add", json!({ "pattern": "pattern:riff", "notes": many }), &["2000", "next step"]);
}

#[test]
fn notes_change_move_and_snap() {
    let mut bench = Bench::new();
    bench.run("note.set", json!({ "notes": [{ "id": "note:n0", "velocity": 0.3, "muted": true }, { "id": "note:n1", "pitch": 65 }] }));
    bench.refuses("note.set", json!({ "notes": [{ "id": "note:n0", "velocity": 0 }] }), &["notes[0].velocity", "muted"]);
    bench.run("note.move", json!({ "ids": ["note:n0", "note:n1"], "startBy": QUARTER / 8, "pitchBy": 12 }));
    assert_eq!(notes(&bench, "riff"), [(QUARTER / 8, QUARTER, 72), (QUARTER + QUARTER / 8, QUARTER, 77), (2 * QUARTER, QUARTER, 67)]);
    bench.refuses("note.move", json!({ "ids": ["note:n2", "note:n0"], "startBy": -QUARTER }), &["ids[1]", "0.125"]);
    bench.refuses("note.move", json!({ "ids": ["note:n2"], "pitchBy": 61 }), &["ids[0]", "128"]);
    let half = bench.run("note.quantize", json!({ "pattern": "pattern:riff", "grid": QUARTER, "strength": 0.5 }));
    assert_eq!(half, json!({ "changed": 2 }));
    assert_eq!(notes(&bench, "riff")[0].0, QUARTER / 16);
    bench.run("note.quantize", json!({ "ids": ["note:n0"], "grid": QUARTER, "ends": true }));
    assert_eq!(notes(&bench, "riff")[0], (0, QUARTER, 72));
    bench.refuses("note.quantize", json!({ "grid": QUARTER }), &["pattern", "ids"]);
}

/// Moving notes leaves none past the end of its pattern, where it is kept and not heard, and moves none when
/// one would be. One that a shorter pattern left there comes back.
#[test]
fn a_moved_note_stays_in_its_pattern() {
    let mut bench = Bench::new();
    let all = json!(["note:n0", "note:n1", "note:n2"]);
    let before = notes(&bench, "riff");
    let length = bench.model.pattern(&id("riff")).unwrap().duration.units();
    let last = before.iter().map(|note| note.0).max().unwrap();
    bench.refuses("note.move", json!({ "ids": all, "startBy": length - last }), &["startBy", "past the end", "pattern.set"]);
    bench.refuses("note.move", json!({ "ids": ["note:n0"], "startBy": length }), &["ids[0]", "starts at 0,", "at 4"]);
    assert_eq!(notes(&bench, "riff"), before);
    bench.run("note.move", json!({ "ids": all, "startBy": length - last - 1 }));
    assert_eq!(notes(&bench, "riff").last().unwrap().0, length - 1);
    bench.run("note.move", json!({ "ids": all, "startBy": 1 - length + last }));
    assert_eq!(notes(&bench, "riff"), before);

    bench.run("pattern.set", json!({ "id": "pattern:riff", "duration": QUARTER }));
    bench.run("note.move", json!({ "ids": ["note:n2"], "pitchBy": 1 }));
    bench.refuses("note.move", json!({ "ids": ["note:n2"], "startBy": 1 }), &["past the end", "at 1"]);
    bench.run("note.move", json!({ "ids": ["note:n2"], "startBy": -QUARTER }));
    bench.run("note.move", json!({ "ids": ["note:n2"], "startBy": -QUARTER }));
    assert_eq!(notes(&bench, "riff").iter().filter(|note| note.0 < QUARTER).count(), 2);
}

/// A late note goes to the last line of its pattern, not onto the end, where it would no longer be heard.
#[test]
fn a_snapped_note_stays_in_its_pattern() {
    let mut bench = Bench::new();
    let late = 4 * QUARTER - QUARTER / 8;
    let made = bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": [{ "start": late, "duration": QUARTER / 8, "pitch": 60 }] }));
    let length = bench.model.pattern(&id("riff")).unwrap().duration.units();
    let place = |bench: &Bench| notes(bench, "riff").last().unwrap().0;
    bench.run("note.set", json!({ "notes": [{ "id": made["ids"][0], "start": length - QUARTER / 8 }] }));
    bench.run("note.quantize", json!({ "ids": made["ids"], "grid": QUARTER, "strength": 0.5 }));
    assert_eq!(place(&bench), length - QUARTER / 8 - (QUARTER - QUARTER / 8) / 2);
    bench.run("note.quantize", json!({ "ids": made["ids"], "grid": QUARTER }));
    assert_eq!(place(&bench), length - QUARTER);
}

#[test]
fn clips_of_a_track_do_not_overlap() {
    let mut bench = Bench::new();
    let add = |track: &str, start: i64| json!({ "track": track, "pattern": "pattern:riff", "start": start });
    bench.refuses("clip.add", add("track:lead", BAR), &["overlap", "0 to 8"]);
    bench.refuses("clip.add", add("track:room", 0), &["submix"]);
    let clip = bench.run("clip.add", add("track:lead", 3 * BAR));
    bench.run(
        "clip.set",
        json!({ "id": clip["id"], "duration": 2 * BAR, "sourceIn": QUARTER, "gain": -3, "fadeIn": QUARTER, "fadeOut": QUARTER, "muted": true }),
    );
    bench.refuses("clip.set", json!({ "id": clip["id"], "duration": QUARTER }), &["fade"]);
    bench.refuses("clip.move", json!({ "ids": ["clip:c1", "clip:c2"], "startBy": BAR }), &["overlap"]);
    bench.refuses("clip.move", json!({ "ids": ["clip:c1"], "startBy": -BAR }), &["startBy"]);
    bench.refuses("clip.move", json!({ "ids": ["clip:c1", "clip:c2", "clip:c3", clip["id"]], "track": "track:lead" }), &["track", "each other"]);
    bench.run("clip.move", json!({ "ids": ["clip:c1", "clip:c2", clip["id"]], "startBy": BAR }));
    assert_eq!(bench.clips("lead"), [(4.0, 8.0, "riff".into()), (12.0, 4.0, "riff".into()), (16.0, 8.0, "riff".into())]);
    bench.run("clip.move", json!({ "ids": ["clip:c3"], "startBy": 9 * BAR, "track": "track:lead" }));
    assert!(bench.clips("bass").is_empty() && bench.clips("lead").len() == 4);
}

#[test]
fn a_split_clip_sounds_as_it_did() {
    let mut bench = Bench::new();
    let before = bench.heard();
    let two = bench.run("clip.split", json!({ "id": "clip:c3", "time": 2 * BAR + QUARTER }));
    assert_eq!(two["ids"][0], "clip:c3");
    assert_eq!(bench.clips("bass"), [(0.0, 9.0, "riff".into()), (9.0, 15.0, "riff".into())]);
    assert_eq!(bench.heard(), before);
    bench.refuses("clip.split", json!({ "id": "clip:c1", "time": 0 }), &["time", "0 to 8"]);
}

#[test]
fn a_clip_gets_a_pattern_of_its_own() {
    let mut bench = Bench::new();
    let own = bench.run("clip.makeUnique", json!({ "id": "clip:c2" }));
    assert_ne!(own["pattern"], "pattern:riff");
    let ids: Vec<Value> =
        bench.read("pattern.get", json!({ "id": own["pattern"] }))["notes"].as_array().unwrap().iter().map(|note| note["id"].clone()).collect();
    bench.run("note.move", json!({ "ids": ids, "pitchBy": 1 }));
    assert_eq!(notes(&bench, "riff")[0].2, 60);
    // Once it has its own, that one is answered.
    assert_eq!(bench.run("clip.makeUnique", json!({ "id": "clip:c2" })), own);
}

#[test]
fn deleting_takes_what_was_inside_along() {
    let mut bench = Bench::new();
    bench.refuses("edit.delete", json!({ "ids": ["pattern:riff"] }), &["3 clips", "clip:c1", "clip:c3"]);
    bench.refuses("edit.delete", json!({ "ids": ["track:master"] }), &["master"]);
    bench.refuses("edit.delete", json!({ "ids": ["instrument:lead-sound"] }), &["instrument.change"]);
    bench.refuses("edit.delete", json!({ "ids": ["clip:nothing"] }), &["not-found", "nothing"]);
    bench.run("edit.delete", json!({ "ids": ["note:n1", "clip:c2", "section:intro", "automation:swell"] }));
    assert_eq!(notes(&bench, "riff").len(), 2);
    assert_eq!(bench.sections(), [("Main".into(), 2, 4)]);
    // A submix goes: what played into it plays into the master, what was sent to it is sent no more.
    bench.run("edit.delete", json!({ "ids": ["track:room"] }));
    assert!(bench.model.track(&id("bass")).unwrap().output.is_none() && bench.model.track(&id("lead")).unwrap().sends.is_empty());
    // A pattern goes together with the clips and the tracks that play it, and what is named twice over once.
    bench.run("edit.delete", json!({ "ids": ["pattern:riff", "note:n0", "clip:c1", "track:lead", "effect:echo", "track:bass"] }));
    assert_eq!(bench.model.tracks.len(), 1);
    assert!(bench.model.patterns().is_empty());
}

#[test]
fn copies_follow_what_they_copy() {
    let mut bench = Bench::new();
    let copies = bench.run("edit.duplicate", json!({ "ids": ["clip:c2"] }));
    assert_eq!(copies["ids"].as_array().unwrap().len(), 1);
    assert_eq!(bench.clips("lead")[2], (12.0, 4.0, "riff".into()));
    bench.refuses("edit.duplicate", json!({ "ids": ["clip:c1"] }), &["overlap"]);
    bench.run("edit.duplicate", json!({ "ids": ["note:n0", "note:n1"] }));
    assert_eq!(notes(&bench, "riff").iter().map(|note| note.0 / QUARTER).collect::<Vec<_>>(), [0, 1, 2, 2, 3]);
    let track = bench.run("edit.duplicate", json!({ "ids": ["track:lead"] }))["ids"][0].clone();
    let copy = bench.model.track(&id(track.as_str().unwrap().trim_start_matches("track:"))).unwrap();
    let from = bench.model.track(&id("lead")).unwrap();
    assert_eq!((copy.clips.len(), copy.effects.len(), copy.sends.len()), (from.clips.len(), 1, 1));
    assert_eq!(copy.effects[0].automations.len(), 1);
    assert_eq!(copy.instrument.as_ref().unwrap().params, from.instrument.as_ref().unwrap().params);
    assert_eq!(copy.name, "instrument copy");
    assert_eq!(bench.model.tracks[1].id, copy.id);
    bench.run("edit.duplicate", json!({ "ids": ["pattern:riff", "effect:echo"] }));
    bench.refuses("edit.duplicate", json!({ "ids": ["send:to-room"] }), &["send.add"]);
    bench.refuses("edit.duplicate", json!({ "ids": ["section:intro", "section:main"] }), &["one section"]);
}

#[test]
fn a_section_plays_again_right_after_itself() {
    let mut bench = Bench::new();
    bench.run("edit.duplicate", json!({ "ids": ["section:intro"] }));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Intro copy".into(), 2, 2), ("Main".into(), 4, 4)]);
    assert_eq!(bench.clips("lead"), [(0.0, 8.0, "riff".into()), (8.0, 8.0, "riff".into()), (16.0, 4.0, "riff".into())]);
}

#[test]
fn a_pattern_is_read_a_page_at_a_time() {
    let mut bench = Bench::new();
    let more: Vec<Value> = (0..1_000).map(|at| json!({ "start": 3 * QUARTER + at, "duration": 1, "pitch": 40 })).collect();
    bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": more }));
    let first = bench.read("pattern.get", json!({ "id": "pattern:riff", "limit": 400 }));
    assert_eq!((&first["total"], &first["nextOffset"]), (&json!(1_003), &json!(400)));
    let last = bench.read("pattern.get", json!({ "id": "pattern:riff", "limit": 400, "offset": 800 }));
    assert_eq!((last["notes"].as_array().unwrap().len(), last.get("nextOffset")), (203, None));
    let some = bench.read("pattern.get", json!({ "id": "pattern:riff", "start": QUARTER, "duration": 2 * QUARTER }));
    assert_eq!(some["notes"].as_array().unwrap().iter().map(|note| note["id"].as_str().unwrap()).collect::<Vec<_>>(), ["note:n1", "note:n2"]);
}

#[test]
fn the_sounds_there_are_can_be_read() {
    let bench = Bench::new();
    let all = bench.read("preset.list", json!({}));
    assert!(all["instruments"].as_array().unwrap().len() >= 4 && all["effects"].as_array().unwrap().len() == 11);
    let one = bench.read("preset.list", json!({ "kind": "subtractive" }));
    assert_eq!((one["instruments"].as_array().unwrap().len(), one["effects"].as_array().unwrap().len()), (1, 0));
}

/// Everything there is by name, and one with all there is to set: an agent is given 8,000 characters of
/// an answer, and the list with every parameter was longer.
#[test]
fn a_list_of_sounds_is_short_and_one_sound_is_whole() {
    let bench = Bench::new();
    let all = bench.read("preset.list", json!({}));
    assert!(all.to_string().len() < 3_000, "{}", all.to_string().len());
    for sound in ["instruments", "effects"].iter().flat_map(|family| all[family].as_array().unwrap()) {
        assert!(sound.get("params").is_none() && sound["name"].is_string(), "{sound}");
        let one = bench.read("preset.list", json!({ "kind": sound["kind"] }));
        assert!(one.to_string().len() < 8_000, "{}: {}", sound["kind"], one.to_string().len());
        let whole = ["instruments", "effects"].iter().find_map(|family| one[family].get(0)).unwrap();
        assert!(whole["params"].as_array().is_some_and(|params| !params.is_empty()), "{whole}");
        let named =
            |sound: &Value| sound["presets"].as_array().map(|presets| presets.iter().map(|preset| preset["preset"].clone()).collect::<Vec<_>>());
        assert_eq!(named(sound), named(whole));
    }
}

#[test]
fn an_instrument_starts_from_a_preset() {
    let mut bench = Bench::new();
    let listed = bench.read("preset.list", json!({ "kind": "bass" }))["instruments"][0].clone();
    let presets = listed["presets"].as_array().unwrap();
    assert_eq!((&presets[0]["params"], &listed["lowest"], &listed["highest"]), (&json!({}), &json!(24), &json!(67)), "the first is its own values");
    let sub = presets.iter().find(|preset| preset["preset"] == "deepSub").unwrap();
    bench.run("instrument.change", json!({ "id": "track:lead", "kind": "bass", "preset": "deepSub", "params": { "drive": 0.75 } }));
    let held = bench.model.track(&id("lead")).unwrap().instrument.clone().unwrap();
    assert_eq!(held.preset.as_deref(), Some("deepSub"));
    let mut expected = sub["params"].as_object().unwrap().clone();
    expected.insert("drive".into(), json!(0.75));
    assert_eq!(json!(held.params), json!(expected), "what is given comes after what the preset says");
    // Its first preset again, and none: the same sound, one with a note of where it came from.
    for (params, preset) in [(json!({ "preset": "roundBass" }), Some("roundBass")), (json!({}), None)] {
        let mut given = json!({ "id": "track:lead", "kind": "bass" });
        given.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
        bench.run("instrument.change", given);
        let held = bench.model.track(&id("lead")).unwrap().instrument.clone().unwrap();
        assert!(held.params.is_empty() && held.preset.as_deref() == preset);
    }
    bench.refuses("instrument.change", json!({ "id": "track:lead", "kind": "bass", "preset": "warmPad" }), &["warmPad", "deepSub"]);
    let new = json!({ "name": "Pad", "instrument": { "kind": "subtractive", "preset": "warmPad" } });
    assert!(bench.run("track.add", new)["id"].is_string());
}

#[test]
fn notes_an_instrument_has_not_are_counted_when_it_comes() {
    let mut bench = Bench::new();
    let change =
        |bench: &mut Bench, kind: &str| bench.run("instrument.change", json!({ "id": "track:lead", "kind": kind }))["notesOutOfRange"].clone();
    // The riff is played by three clips; each of its notes counts once.
    let pitches: Vec<i64> = bench.read("pattern.get", json!({ "id": "pattern:riff" }))["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note["pitch"].as_i64().unwrap())
        .collect();
    let drums = bench.read("preset.list", json!({ "kind": "drums" }))["instruments"][0]["drums"].clone();
    let there: Vec<i64> = drums.as_array().unwrap().iter().map(|drum| drum["pitch"].as_i64().unwrap()).collect();
    assert_eq!(there.len(), 36);
    let silent = pitches.iter().filter(|pitch| !there.contains(pitch)).count();
    assert_eq!(change(&mut bench, "drums"), json!(silent));
    assert_eq!(change(&mut bench, "bass"), json!(pitches.iter().filter(|pitch| !(24..=67).contains(*pitch)).count()));
    assert_eq!(change(&mut bench, "electricPiano"), json!(0));
}

/// Runs a command on a song that is too large to look at whole after each.
fn quick(state: &mut kition_kit::kdm::KdmState, model: &mut kition_music_kdm::SongModel, command: &str, params: Value) -> Result<Value, String> {
    let done = state.transact(&kition_kit::kdm::Origin::person("person:test"), |tx| {
        kition_music_model::run(model, tx, command, &params).map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
    });
    let changed = state.take_changed();
    if done.is_ok() {
        model.refresh(state, &changed).unwrap();
    }
    done.map_err(|error| error.to_string())
}

/// 200,000 notes are the most, whichever command brings the next. A song that has more, as from a file
/// or when two people added at once, keeps them all and takes no more.
#[test]
fn a_song_holds_no_more_notes_than_it_may() {
    let mut state = song();
    let held = |model: &kition_music_kdm::SongModel| model.patterns().iter().map(|pattern| pattern.notes.len()).sum::<usize>();
    // The song has three; ten patterns make 199,998 of them.
    write(&mut state, |tx| {
        for pattern in 0..10 {
            let name = format!("p{pattern}");
            add(tx, "song", "patterns", "Pattern", &name, json!({ "name": name, "duration": BAR }));
            for at in 0..(if pattern == 0 { 19_995 } else { 20_000 }) {
                let note = tx
                    .create("Note", kition_music_kdm::fields(json!({ "start": at % BAR, "duration": 1, "pitch": at % 128, "velocity": 0.5 })))
                    .unwrap();
                tx.list_insert(&id(&name), "notes", at as usize, &note).unwrap();
            }
        }
    });
    let mut model = kition_music_kdm::SongModel::read(&state).unwrap();
    state.take_changed();
    assert_eq!(held(&model), 199_998);
    let more = |count: usize| (0..count).map(|at| json!({ "start": at, "duration": 1, "pitch": 60 })).collect::<Vec<_>>();
    let mut refused = |model: &mut kition_music_kdm::SongModel, command: &str, params: Value| {
        let before = held(model);
        let error = quick(&mut state, model, command, params.clone()).expect_err(&format!("{command} {params}"));
        assert!(error.contains("invalid-params") && error.contains("200000"), "{command}: {error}");
        assert_eq!(held(model), before);
    };
    refused(&mut model, "note.add", json!({ "pattern": "pattern:riff", "notes": more(3) }));
    refused(&mut model, "pattern.add", json!({ "name": "New", "duration": BAR, "notes": more(3) }));
    refused(&mut model, "clip.makeUnique", json!({ "id": "clip:c1" }));
    refused(&mut model, "edit.duplicate", json!({ "ids": ["pattern:riff"] }));
    refused(&mut model, "edit.duplicate", json!({ "ids": ["note:n0", "note:n1", "note:n2"] }));
    // Two more are all there is room for; each kind of copy counts what the others of its step bring.
    quick(&mut state, &mut model, "pattern.add", json!({ "name": "One", "duration": BAR, "notes": more(1) })).unwrap();
    let one = model.patterns().last().unwrap().id.clone();
    let mut refused = |model: &mut kition_music_kdm::SongModel, params: Value| {
        let error = quick(&mut state, model, "edit.duplicate", params).unwrap_err();
        assert!(error.contains("200000"), "{error}");
    };
    refused(&mut model, json!({ "ids": [format!("pattern:{}", one.as_str()), "note:n0"] }));
    write(&mut state, |tx| {
        for at in 0..3 {
            add(tx, "riff", "notes", "Note", &format!("over{at}"), note(at * QUARTER, 80));
        }
    });
    let mut model = kition_music_kdm::SongModel::read(&state).unwrap();
    state.take_changed();
    assert_eq!(held(&model), 200_002);
    assert!(!kition_music_kdm::file::repair_once(&mut state).unwrap(), "it is not repaired");
    quick(&mut state, &mut model, "note.move", json!({ "ids": ["note:over1"], "pitchBy": 1 })).unwrap();
    assert!(quick(&mut state, &mut model, "note.add", json!({ "pattern": "pattern:riff", "notes": more(1) })).unwrap_err().contains("200000"));
    quick(&mut state, &mut model, "edit.delete", json!({ "ids": ["pattern:p9"] })).unwrap();
    quick(&mut state, &mut model, "note.add", json!({ "pattern": "pattern:riff", "notes": more(1) })).unwrap();
}

/// 20,000 clips are the most, whichever command brings the next.
#[test]
fn a_song_holds_no_more_clips_than_it_may() {
    let mut state = song();
    write(&mut state, |tx| {
        for at in 0..19_997 {
            let clip = tx.create("Clip", kition_music_kdm::fields(clip(8 * BAR + at * 4, 4, "riff"))).unwrap();
            tx.list_insert(&id("bass"), "clips", 1 + at as usize, &clip).unwrap();
        }
    });
    let mut model = kition_music_kdm::SongModel::read(&state).unwrap();
    state.take_changed();
    for (command, params) in [
        ("clip.add", json!({ "track": "track:lead", "pattern": "pattern:riff", "start": 40 * BAR })),
        ("clip.split", json!({ "id": "clip:c1", "time": BAR })),
        ("edit.duplicate", json!({ "ids": ["clip:c2"] })),
        ("edit.duplicate", json!({ "ids": ["track:lead"] })),
        ("edit.duplicate", json!({ "ids": ["section:main"] })),
        ("song.fit", json!({ "duration": 20 * SECOND })),
    ] {
        let error = quick(&mut state, &mut model, command, params).expect_err(command);
        assert!(error.contains("invalid-params") && error.contains("20000 clips"), "{command}: {error}");
    }
    assert_eq!(model.tracks.iter().map(|track| track.clips.len()).sum::<usize>(), 20_000);
}

/// A bar of 20,000 clips, asked for sixteen thousand times: they are counted, not made. A song that has more
/// than there may be, as when two people added at once, is still moved and made shorter.
#[test]
fn clips_are_counted_before_a_song_is_made_longer() {
    let full = |more: i64| {
        let mut state = song();
        write(&mut state, |tx| {
            for at in 0..19_997 + more {
                let clip = tx.create("Clip", kition_music_kdm::fields(clip(9 * BAR + at * 2, 2, "riff"))).unwrap();
                tx.list_insert(&id("bass"), "clips", 1 + at as usize, &clip).unwrap();
            }
            let bar = json!({ "name": "Full", "start": 8 * BAR, "duration": 2 * BAR, "fit": "repeat", "phrase": BAR });
            add(tx, "song", "sections", "Section", "full", bar);
        });
        let model = kition_music_kdm::SongModel::read(&state).unwrap();
        state.take_changed();
        (state, model)
    };
    let count = |model: &kition_music_kdm::SongModel| model.tracks.iter().map(|track| track.clips.len()).sum::<usize>();
    let start = std::time::Instant::now();
    let (mut state, mut model) = full(0);
    let error = quick(&mut state, &mut model, "song.fit", json!({ "duration": 32_000 * SECOND, "ids": ["section:full"] })).unwrap_err();
    assert!(error.contains("invalid-params") && error.contains("20000 clips"), "{error}");
    assert_eq!(count(&model), 20_000);
    let (mut state, mut model) = full(5);
    assert!(quick(&mut state, &mut model, "edit.duplicate", json!({ "ids": ["section:full"] })).unwrap_err().contains("20000 clips"));
    quick(&mut state, &mut model, "section.move", json!({ "id": "section:full", "before": "section:intro" })).unwrap();
    assert_eq!(count(&model), 20_005);
    quick(&mut state, &mut model, "section.move", json!({ "id": "section:full" })).unwrap();
    // The last bar of the section goes, and most of the clips with it.
    quick(&mut state, &mut model, "song.fit", json!({ "duration": 14 * SECOND, "ids": ["section:full"] })).unwrap();
    assert!(count(&model) < 10, "{}", count(&model));
    assert!(start.elapsed().as_secs() < 120, "{:?}", start.elapsed());
}

/// What a phrase brings beside its clips has its most too, however often it is played: the keys of an automation,
/// and the tempos and meters of the song.
#[test]
fn a_song_made_longer_keeps_to_the_most_keys_and_tempos() {
    let swell: Vec<Value> = (0..20).map(|at| json!({ "time": 5 * BAR + at * 100, "value": at % 7 })).collect();
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["clip:c2", "clip:c3"] }));
    let fit = json!({ "duration": 2_000 * SECOND });
    bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": swell }));
    bench.refuses("song.fit", fit.clone(), &["10000 keys"]);
    bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": [] }));
    let tempos = std::iter::once((0, 120)).chain((0..8).map(|at| (5 * BAR + at * QUARTER / 2, 121 + at % 2)));
    let tempos: Vec<Value> = tempos.map(|(start, bpm)| json!({ "start": start, "bpm": bpm })).collect();
    bench.run("song.setTempo", json!({ "tempos": tempos }));
    bench.refuses("song.fit", fit.clone(), &["1000 tempos"]);
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 120 }] }));
    let meters = json!([{ "start": 0, "numerator": 4, "denominator": 4 }, { "start": 5 * BAR, "numerator": 2, "denominator": 4 }]);
    bench.run("song.setMeter", json!({ "meters": meters }));
    bench.run("song.fit", fit);
}

/// As many clips as a song has are moved at once, in time and to another track, or refused for the one in the way.
#[test]
fn all_clips_of_a_song_move_in_a_moment() {
    let mut state = song();
    write(&mut state, |tx| {
        for (track, clips) in [("lead", ["c1", "c2"].as_slice()), ("bass", &["c3"])] {
            for name in clips {
                tx.list_remove(&id(track), "clips", 0).unwrap();
                tx.delete(&id(name)).unwrap();
            }
        }
        for at in 0..20_000 {
            let clip = tx.create("Clip", kition_music_kdm::fields(clip(at * 100, 60, "riff"))).unwrap();
            tx.list_insert(&id("lead"), "clips", at as usize, &clip).unwrap();
        }
    });
    state.take_changed();
    let mut model = kition_music_kdm::SongModel::read(&state).unwrap();
    let starts = |model: &kition_music_kdm::SongModel, track: &str| {
        let clips = &model.track(&id(track)).unwrap().clips;
        (clips.len(), clips.first().map(|clip| clip.start.units()), clips.last().map(|clip| clip.start.units()))
    };
    let ids: Vec<String> = model.track(&id("lead")).unwrap().clips.iter().map(|clip| format!("clip:{}", clip.id.as_str())).collect();
    let begun = std::time::Instant::now();
    // All but the last one, which is where the one before it would go.
    let refused = quick(&mut state, &mut model, "clip.move", json!({ "ids": &ids[..19_999], "startBy": 50 })).unwrap_err();
    assert!(refused.contains(&ids[19_999]) && refused.contains("do not overlap"), "{refused}");
    quick(&mut state, &mut model, "clip.move", json!({ "ids": ids, "startBy": 50 })).unwrap();
    assert_eq!(starts(&model, "lead"), (20_000, Some(50), Some(1_999_950)));
    quick(&mut state, &mut model, "clip.move", json!({ "ids": ids, "startBy": -50, "track": "track:bass" })).unwrap();
    assert_eq!((starts(&model, "lead"), starts(&model, "bass")), ((0, None, None), (20_000, Some(0), Some(1_999_900))));
    assert!(begun.elapsed().as_secs() < 120, "{:?}", begun.elapsed());
}
