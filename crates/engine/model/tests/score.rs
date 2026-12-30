//! A song as samples: when each note sounds, how levels move, and the way through the mixer. What is
//! expected is worked out here from the song's numbers, not with the code that makes the score.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeSet;

use common::*;
use kition_media_audio_dsp::ParamSpec;
use kition_media_music::synth::{Instrument, Note, create_instrument};
use kition_media_music::{Renderer, Score};
use kition_music_model::score::score;
use kition_music_model::timeline::value_at;
use serde_json::{Value, json};

const RATE: u32 = 48_000;

fn starts(score: &Score, strip: usize) -> Vec<u64> {
    let part = score.parts.iter().find(|part| part.strip == strip).unwrap();
    let mut starts: Vec<u64> = part.notes.iter().map(|note| note.start).collect();
    starts.sort_unstable();
    starts
}

#[test]
fn notes_start_and_end_at_their_samples() {
    let mut bench = Bench::new();
    // 100 beats a minute for two bars, then 150: 0.6 and 0.4 seconds a quarter note.
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 100 }, { "start": 2 * BAR, "bpm": 150 }] }));
    for rate in [48_000u32, 44_100] {
        let second = f64::from(rate);
        let at = |quarter: f64| ((if quarter <= 8.0 { quarter * 0.6 } else { 4.8 + (quarter - 8.0) * 0.4 }) * second).round() as u64;
        let score = score(&bench.model, rate).unwrap();
        // The bass plays the pattern of three quarter notes and a rest in each of six bars.
        let bass: Vec<u64> = (0..6).flat_map(|bar| (0..3).map(move |beat| f64::from(bar * 4 + beat))).map(at).collect();
        assert_eq!(starts(&score, 1), bass, "{rate}");
        for note in &score.parts[1].notes {
            let quarter = (0..24).map(f64::from).find(|quarter| at(*quarter) == note.start).unwrap();
            assert_eq!(note.end, at(quarter + 1.0));
        }
        assert_eq!(score.length, at(24.0));
    }
}

/// A ramp sounds in steps of a 16th note, each at the tempo of its middle.
#[test]
fn a_ramp_is_followed() {
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60, "ramp": true }, { "start": 4 * BAR, "bpm": 120 }] }));
    let mut second = 0.0;
    let mut expected = Vec::new();
    for sixteenth in 0..64 {
        if sixteenth % 4 == 0 && sixteenth % 16 != 12 {
            expected.push(second * f64::from(RATE));
        }
        second += 15.0 / (60.0 + 60.0 * (f64::from(sixteenth) + 0.5) / 64.0);
    }
    let heard = starts(&score(&bench.model, RATE).unwrap(), 1);
    for (heard, expected) in heard.iter().zip(&expected) {
        assert!((*heard as f64 - expected).abs() <= 1.0, "{heard} {expected}");
    }
}

/// A song that takes more than can be played is refused in words, and the most that can be is played.
#[test]
fn a_song_that_takes_too_much_is_refused_with_what_to_do() {
    let mut bench = Bench::new();
    let track = bench.run("track.add", json!({ "name": "Cluster", "instrument": { "kind": "subtractive" } }))["id"].clone();
    let pattern = bench.run("pattern.add", json!({ "name": "All", "duration": 2 * BAR }))["id"].clone();
    bench.run("clip.add", json!({ "track": track, "pattern": pattern, "start": 0 }));
    let mut hold = |count: i64, start: i64| {
        let notes: Vec<Value> = (0..count).map(|_| json!({ "start": start, "duration": BAR, "pitch": 60 })).collect();
        let made = notes.chunks(2_000).map(|notes| bench.run("note.add", json!({ "pattern": pattern, "notes": notes }))["ids"].clone());
        made.last().unwrap()[0].clone()
    };
    // As many as may be held at once, and as many again as those end.
    let last = hold(4_096, 0);
    hold(4_096, BAR);
    let played = |bench: &Bench| {
        let score = score(&bench.model, RATE).map_err(|error| error.to_string())?;
        Renderer::new(&score, &create_instrument).map(|_| ()).map_err(|error| format!("not refused in words: {error}"))
    };
    assert_eq!(played(&bench), Ok(()));
    bench.run("note.move", json!({ "ids": [last], "startBy": 1 }));
    let refused = played(&bench).unwrap_err();
    assert!(refused.starts_with("invalid-params: the track \"Cluster\" holds more than 4096 notes at once"), "{refused}");
    assert!(refused.contains("shorten"), "{refused}");
    bench.run("edit.delete", json!({ "ids": [last] }));
    assert_eq!(played(&bench), Ok(()));

    let mut bench = Bench::new();
    let mut delays = Vec::new();
    while delays.len() < 500 && score(&bench.model, RATE).is_ok() {
        delays.push(bench.run("effect.apply", json!({ "id": "track:lead", "effect": { "kind": "delay" } }))["id"].clone());
    }
    let refused = played(&bench).unwrap_err();
    assert!(refused.starts_with("invalid-params: the effects of the song take more than 512 MB"), "{refused}");
    assert!(delays.len() > 300 && refused.contains("switch some off"), "{} {refused}", delays.len());
    // One that is off takes nothing.
    for id in &delays[20..] {
        bench.run("effect.set", json!({ "id": id, "enabled": false }));
    }
    assert_eq!(played(&bench), Ok(()));
}

#[test]
fn a_notes_chance_is_its_own() {
    let mut bench = Bench::new();
    let keys = |bench: &Bench| -> Vec<BTreeSet<u64>> {
        score(&bench.model, RATE).unwrap().parts.iter().map(|part| part.notes.iter().map(|note| note.key).collect()).collect()
    };
    let before = keys(&bench);
    assert_eq!(before.iter().map(BTreeSet::len).collect::<Vec<_>>(), [9, 18], "no two notes of a part share one");
    bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": [{ "start": 0, "duration": 100, "pitch": 90 }] }));
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 93 }] }));
    for (before, after) in before.iter().zip(keys(&bench)) {
        assert!(before.is_subset(&after), "another note and another tempo change no note's sound");
    }
}

#[test]
fn an_automation_moves_with_the_beats_through_tempo_changes() {
    let mut bench = Bench::new();
    bench.run(
        "song.setTempo",
        json!({ "tempos": [{ "start": 0, "bpm": 80 }, { "start": BAR, "bpm": 160, "ramp": true }, { "start": 2 * BAR, "bpm": 70 }, { "start": 4 * BAR, "bpm": 125 }] }),
    );
    let keys = json!([
        { "time": 0, "value": -40 },
        { "time": 3 * BAR, "value": 0, "easing": "hold" },
        { "time": 3 * BAR + QUARTER, "value": -20, "easing": [0.42, 0, 0.58, 1] },
        { "time": 5 * BAR, "value": 6 }
    ]);
    bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": keys }));
    let score = score(&bench.model, RATE).unwrap();
    let timing = bench.model.map.timing().unwrap();
    let volume = &score.mix.strips[0].volume_db;
    let track = bench.model.track(&id("lead")).unwrap();
    for beat in (0..6 * BAR).step_by(997) {
        let seconds = timing.tick_at(kition_music_kdm::Beat::new(beat).unwrap()).unwrap().ticks() as f64 / SECOND as f64;
        let (heard, meant) = (f64::from(volume.at((seconds * f64::from(RATE)).round() as u64)), value_at(&track.automations[0].keys, beat));
        assert!((heard - meant).abs() < 0.05, "{beat}: {heard} {meant}");
    }
}

/// `mix` is how much of an effect is heard, 0 to 1. The reverb's own `mix`, in percent, is not moved with
/// it: it would be next to nothing.
#[test]
fn an_automated_mix_is_one_value() {
    let mut bench = Bench::new();
    let id = bench.run("effect.apply", json!({ "id": "track:lead", "effect": { "kind": "reverb", "params": { "mix": 80 } } }))["id"].clone();
    let keys = |last: f64| json!([{ "time": 0, "value": 0 }, { "time": BAR, "value": last }]);
    bench.refuses("automation.set", json!({ "id": id, "param": "mix", "keys": keys(80.0) }), &["keys[1].value"]);
    bench.run("automation.set", json!({ "id": id, "param": "mix", "keys": keys(1.0) }));
    bench.run("automation.set", json!({ "id": id, "param": "damping", "keys": keys(50.0) }));
    let score = score(&bench.model, RATE).unwrap();
    let reverb = score.mix.strips[0].inserts.last().unwrap();
    let param = |id: &str, at: u64| reverb.params.iter().find(|(name, _)| name == id).unwrap().1.at(at);
    let end = 2 * u64::from(RATE);
    assert_eq!([reverb.mix.at(0), reverb.mix.at(end)], [0.0, 1.0]);
    assert_eq!([param("mix", 0), param("mix", end)], [80.0, 80.0]);
    assert_eq!([param("damping", 0), param("damping", end)], [0.0, 50.0]);
}

#[test]
fn a_clips_level_and_fades_are_its_sounds() {
    let mut bench = Bench::new();
    assert!(score(&bench.model, RATE).unwrap().parts.iter().all(|part| part.gain.is_none()), "nothing to do for clips as they are");
    bench.run("clip.set", json!({ "id": "clip:c1", "gain": -20, "fadeIn": BAR, "fadeOut": QUARTER }));
    // The second clip starts a bar after the first one ends.
    bench.run("clip.move", json!({ "ids": ["clip:c2"], "startBy": BAR }));
    let score = score(&bench.model, RATE).unwrap();
    let gain = score.parts[0].gain.as_ref().unwrap();
    // 120 beats a minute: a quarter note is 24,000 samples.
    let at = |quarter: f64| gain.at((quarter * 24_000.0) as u64);
    let table = [(0.0, 0.0), (2.0, 0.05), (4.0, 0.1), (6.0, 0.1), (7.5, 0.05), (8.0, 0.0), (11.9, 0.0), (12.0, 1.0), (15.0, 1.0), (20.0, 1.0)];
    for (quarter, level) in table {
        assert!((at(quarter) - level).abs() < 1e-4, "{quarter}: {} {level}", at(quarter));
    }
    assert!((0.05..0.95).contains(&at(11.995)), "the level moves before the next clip, without a jump");
}

/// A clip is split anywhere, also inside its fades, and its level goes on as it did: a fade that is
/// longer than its part goes on in the one that continues it.
#[test]
fn a_fade_goes_on_over_a_split() {
    // The bass plays one clip of 24 quarter notes. Fades beside each other, and two that meet.
    for (fade_in, fade_out) in [(6, 9), (24, 0), (0, 24), (10, 14)] {
        for places in [&[3][..], &[20], &[2, 4, 5], &[1, 12, 22, 23]] {
            let mut bench = Bench::new();
            bench.run("clip.set", json!({ "id": "clip:c3", "gain": -6, "fadeIn": fade_in * QUARTER, "fadeOut": fade_out * QUARTER }));
            let whole = score(&bench.model, RATE).unwrap();
            for at in places {
                let last = bench.model.track(&id("bass")).unwrap().clips.last().unwrap().id.clone();
                bench.run("clip.split", json!({ "id": format!("clip:{}", last.as_str()), "time": at * QUARTER + 77 }));
            }
            assert_eq!(score(&bench.model, RATE).unwrap(), whole, "fades of {fade_in} and {fade_out}, split at {places:?}");
        }
    }
}

/// Each part of a split clip is a clip of its own: it can be made softer, moved and trimmed, and what is
/// left of a fade in it goes on as before.
#[test]
fn the_parts_of_a_fade_are_changed_by_themselves() {
    let mut bench = Bench::new();
    bench.run("clip.set", json!({ "id": "clip:c3", "fadeIn": 2 * BAR }));
    let second = bench.run("clip.split", json!({ "id": "clip:c3", "time": BAR }))["ids"][1].clone();
    let level = |bench: &Bench, quarter: f64| score(&bench.model, RATE).unwrap().parts[1].gain.as_ref().unwrap().at((quarter * 24_000.0) as u64);
    let near = |bench: &Bench, table: &[(f64, f64)]| {
        for (quarter, meant) in table {
            assert!((f64::from(level(bench, *quarter)) - meant).abs() < 1e-3, "{quarter}: {} {meant}", level(bench, *quarter));
        }
    };
    near(&bench, &[(0.0, 0.0), (2.0, 0.25), (4.0, 0.5), (6.0, 0.75), (8.0, 1.0), (20.0, 1.0)]);
    // Softer from the cut on: the fade goes on at that level.
    let half = 20.0 * 0.5_f64.log10();
    bench.run("clip.set", json!({ "id": second, "gain": half }));
    near(&bench, &[(2.0, 0.25), (3.9, 0.4875), (4.0, 0.25), (6.0, 0.375), (8.0, 0.5), (20.0, 0.5)]);
    // Moved away, the first part comes in to where it was cut, and the second is as loud as it is.
    bench.run("clip.set", json!({ "id": second, "gain": 0 }));
    bench.run("clip.move", json!({ "ids": [second], "startBy": BAR }));
    near(&bench, &[(0.0, 0.0), (2.0, 0.25), (3.9, 0.4875), (8.0, 1.0), (20.0, 1.0)]);
    // A part that is shorter than its fade is trimmed and turned down like any other.
    bench.run("clip.set", json!({ "id": "clip:c3", "duration": 2 * QUARTER }));
    bench.run("clip.set", json!({ "id": "clip:c3", "gain": half, "fadeIn": 2 * BAR }));
    near(&bench, &[(1.0, 0.0625), (1.9, 0.11875)]);
    // One that is made longer than the clip is refused, as on any other.
    bench.refuses("clip.set", json!({ "id": "clip:c3", "fadeIn": 2 * BAR + 1 }), &["`fadeIn`", "longer than the clip"]);
    bench.refuses("clip.set", json!({ "id": "clip:c3", "fadeOut": 1 }), &["`fadeOut`", "longer than the clip"]);
    bench.run("clip.set", json!({ "id": "clip:c3", "fadeIn": QUARTER, "fadeOut": QUARTER }));
    bench.refuses("clip.set", json!({ "id": "clip:c3", "fadeIn": 2 * QUARTER }), &["`fadeIn`", "longer than the clip"]);
}

#[test]
fn every_track_is_a_strip() {
    let mut bench = Bench::new();
    bench.run("track.set", json!({ "id": "track:room", "pan": -0.5, "muted": true }));
    let Score { mix, parts, .. } = score(&bench.model, RATE).unwrap();
    // Lead, bass, room, master.
    assert_eq!((mix.master, mix.strips.len(), parts.len()), (3, 4, 2));
    assert_eq!(mix.strips.iter().map(|strip| strip.output).collect::<Vec<_>>(), [None, Some(2), None, None]);
    assert_eq!((mix.strips[0].sends[0].to, mix.strips[0].sends[0].level_db.value), (2, -12.0));
    assert_eq!((mix.strips[2].pan.value, mix.strips[2].muted.value, mix.strips[1].muted.value), (-0.5, 1.0, 0.0));
    let echo = &mix.strips[0].inserts[0];
    assert_eq!((echo.effect.as_str(), echo.enabled, echo.mix.at(0), echo.mix.at(48_000), echo.mix.at(96_000)), ("delay", true, 0.0, 0.5, 1.0));
    assert_eq!((parts[0].instrument.as_str(), parts[0].params[0].0.as_str(), parts[0].params[0].1.value), ("subtractive", "cutoff", 800.0));
}

/// What there is not is left out, and the rest plays.
#[test]
fn a_kind_or_a_track_that_is_not_there_is_silent() {
    let mut bench = Bench::new();
    write(&mut bench.state, |tx| {
        tx.set(&id("lead-sound"), "kind", json!("theremin")).unwrap();
        tx.set(&id("echo"), "kind", json!("shimmer")).unwrap();
        tx.set(&id("bass"), "output", json!("gone")).unwrap();
        tx.set(&id("to-room"), "submix", json!("gone")).unwrap();
    });
    let bench = Bench::on(bench.state);
    let score = score(&bench.model, RATE).unwrap();
    assert_eq!(score.parts.iter().map(|part| part.strip).collect::<Vec<_>>(), [1]);
    assert!(score.mix.strips[0].inserts.is_empty() && score.mix.strips[0].sends.is_empty());
    assert_eq!(score.mix.strips[1].muted.value, 1.0);
    Renderer::new(&score, &make).unwrap();
}

/// A 1 at each note's start, whatever its parameters.
struct Pulse(f32);

impl Instrument for Pulse {
    fn id(&self) -> &'static str {
        "pulse"
    }
    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }
    fn set_param(&mut self, _: &str, _: f32) -> bool {
        true
    }
    fn note_on(&mut self, note: Note) {
        self.0 += note.velocity;
    }
    fn note_off(&mut self, _: u64) {}
    fn reset(&mut self) {
        self.0 = 0.0;
    }
    fn render(&mut self, _: u64, left: &mut [f32], right: &mut [f32]) {
        let sound = std::mem::take(&mut self.0);
        left[0] += sound;
        right[0] += sound;
    }
    fn active_voices(&self) -> usize {
        0
    }
}

fn make(_: &str, _: f32) -> Option<Box<dyn Instrument>> {
    Some(Box::new(Pulse(0.0)))
}

/// The whole way: from the song's numbers to the samples that come out of the master.
#[test]
fn a_song_is_heard_where_and_as_loud_as_it_says() {
    let mut bench = Bench::new();
    bench.run("effect.set", json!({ "id": "effect:echo", "enabled": false }));
    let mut renderer = Renderer::new(&score(&bench.model, RATE).unwrap(), &make).unwrap();
    let (mut left, mut right) = (vec![0.0; 100_000], vec![0.0; 100_000]);
    renderer.process(&mut left, &mut right);
    let heard: Vec<(usize, f32)> = left.iter().copied().enumerate().filter(|(_, value)| value.abs() > 1e-6).collect();
    let gain = |db: f64| 10f64.powf(db / 20.0);
    // Every track is at −6 dB, the master at its own level. The lead: its own way, and its send at −12
    // through the room. The bass: through the room.
    let master = bench.model.master().unwrap().volume;
    let level = 0.8 * gain(master) * (gain(-6.0) + gain(-6.0) * gain(-12.0) * gain(-6.0) + gain(-6.0) * gain(-6.0));
    assert_eq!(heard.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0, 24_000, 48_000, 96_000]);
    assert!(heard.iter().all(|(_, value)| (f64::from(*value) - level).abs() < 1e-4), "{heard:?} {level}");
}

#[test]
fn a_song_without_an_end_of_notes_is_refused() {
    let mut bench = Bench::new();
    let notes: Vec<Value> = (0..100).map(|_| json!({ "start": 0, "duration": 1, "pitch": 60 })).collect();
    let short = bench.run("pattern.add", json!({ "name": "Short", "duration": 1, "notes": notes }))["id"].clone();
    bench.run("clip.add", json!({ "track": "track:lead", "pattern": short, "start": 6 * BAR, "duration": BAR }));
    assert!(score(&bench.model, RATE).unwrap_err().to_string().contains("1000000"));
}

/// An automation across a long ramp has a point for each step of it: some are played, and more than there is room for
/// are refused before they are made.
#[test]
fn automations_across_a_long_ramp_are_bounded() {
    let end = 65_536 * QUARTER;
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 240, "ramp": true }, { "start": end - QUARTER, "bpm": 360 }] }));
    let mut swell = |track: &str, param: &str| {
        let keys = json!([{ "time": 0, "value": -1 }, { "time": end - QUARTER, "value": 0.5 }]);
        bench.run("automation.set", json!({ "id": track, "param": param, "keys": keys }));
        score(&bench.model, 48_000)
    };
    let steps = 4 * 65_535;
    assert_eq!(swell("track:lead", "volume").unwrap().mix.strips[0].volume_db.keys.len(), steps + 1);
    for (track, param) in [("lead", "pan"), ("bass", "volume"), ("bass", "pan"), ("room", "volume"), ("room", "pan")] {
        assert!(swell(&format!("track:{track}"), param).is_ok(), "{track} {param}");
    }
    assert!(swell("track:master", "volume").is_ok(), "seven of them");
    let refused = swell("track:master", "pan").unwrap_err().to_string();
    assert!(refused.contains("automations") && refused.contains("2000000 points") && refused.contains("shorten the ramps"), "{refused}");
}

/// A curve has a point every sixteenth note, where a ramp has its steps too: each is counted once, so four of them
/// across the longest ramp there is are played.
#[test]
fn a_point_of_a_curve_on_a_step_is_one() {
    let end = 65_535 * QUARTER;
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 240, "ramp": true }, { "start": end, "bpm": 360 }] }));
    let lanes = [("lead", "volume"), ("lead", "pan"), ("bass", "volume"), ("bass", "pan")];
    for (track, param) in lanes {
        let keys = json!([{ "time": 0, "value": -1, "easing": [0.4, 0, 0.6, 1] }, { "time": end, "value": 0.5 }]);
        bench.run("automation.set", json!({ "id": format!("track:{track}"), "param": param, "keys": keys }));
    }
    let score = score(&bench.model, 48_000).unwrap();
    let counts = [0, 1].map(|strip: usize| [&score.mix.strips[strip].volume_db, &score.mix.strips[strip].pan].map(|lane| lane.keys.len()));
    assert_eq!(counts, [[4 * 65_535 + 1; 2]; 2]);
}
