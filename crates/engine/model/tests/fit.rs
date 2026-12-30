//! `song.fit`: whole phrases first, then a little tempo, or a refusal that says what can be reached.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::*;
use serde_json::{Value, json};

/// The bench's song at 120 bpm: a bar is two seconds, the intro is fixed at 2 bars and the main part
/// repeats, 4 phrases of a bar. 12 seconds.
fn fit(bench: &mut Bench, seconds: f64, more: Value) -> Value {
    let mut params = json!({ "duration": (seconds * SECOND as f64) as i64 });
    params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    bench.run("song.fit", params)
}

fn seconds(ticks: &Value) -> f64 {
    ticks.as_i64().unwrap() as f64 / SECOND as f64
}

#[test]
fn phrases_are_repeated() {
    let mut bench = Bench::new();
    let answer = fit(&mut bench, 20.0, json!({}));
    assert_eq!((seconds(&answer["duration"]), &answer["error"], &answer["tempoChange"]), (20.0, &json!(0), &json!(0.0)));
    assert_eq!(answer["sections"], json!([{ "id": "section:main", "name": "Main", "before": 4 * BAR, "after": 8 * BAR }]));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Main".into(), 2, 8)]);
    // The bass plays all along: its last bar is there four times more.
    let bass: f64 = bench.clips("bass").iter().map(|clip| clip.1).sum();
    assert_eq!(bass, 40.0);
}

#[test]
fn phrases_are_dropped_down_to_one() {
    let mut bench = Bench::new();
    fit(&mut bench, 6.0, json!({}));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Main".into(), 2, 1)]);
    assert_eq!(bench.clips("lead"), [(0.0, 8.0, "riff".into()), (8.0, 4.0, "riff".into())]);
    bench.refuses("song.fit", json!({ "duration": 4 * SECOND }), &["6 s"]);
}

#[test]
fn a_song_that_is_long_enough_is_left_as_it_is() {
    let mut bench = Bench::new();
    let before = bench.state.state_json().unwrap();
    let answer = fit(&mut bench, 12.015, json!({}));
    assert_eq!((seconds(&answer["duration"]), &answer["sections"]), (12.0, &json!([])));
    assert_eq!(bench.state.state_json().unwrap(), before);
}

#[test]
fn the_tempo_takes_up_the_rest() {
    let mut bench = Bench::new();
    let answer = fit(&mut bench, 13.7, json!({}));
    // 14 seconds of music in 13.7: 2.2% faster.
    assert!((seconds(&answer["duration"]) - 13.7).abs() <= 0.02, "{answer}");
    assert!((answer["tempoChange"].as_f64().unwrap() - (14.0 / 13.7 - 1.0)).abs() < 1e-9, "{answer}");
    assert_eq!(bench.sections()[1], ("Main".into(), 2, 5));
}

/// The plan's example: 16 seconds, 30 asked for. Twice is 32, 6.7% too long for the 3% there are.
#[test]
fn what_cannot_be_reached_is_refused_with_what_can() {
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro", "section:main"] }));
    bench.run("section.add", json!({ "name": "All", "start": 0, "duration": 8 * BAR, "fit": "repeat" }));
    bench.refuses("song.fit", json!({ "duration": 30 * SECOND }), &["30 s", "16 s and 32 s", "tempoChange: 0.067"]);
    let answer = fit(&mut bench, 30.0, json!({ "tempoChange": 0.067 }));
    assert_eq!(bench.sections(), [("All".into(), 0, 16)]);
    assert!((seconds(&answer["duration"]) - 30.0).abs() <= 0.02);
}

/// However far the next length above is, it is named: of slow music with long phrases it lies further
/// than any change of the tempo goes.
#[test]
fn the_next_length_above_is_named() {
    let mut bench = Bench::new();
    // A bar is eight seconds: 48 in all.
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 30 }] }));
    bench.refuses("song.fit", json!({ "duration": 48 * SECOND + SECOND, "tempoChange": 0.01 }), &["49 s", "48 s and 56 s"]);
    bench.run("section.set", json!({ "id": "section:main", "phrase": 4 * BAR }));
    // Two sections that repeat: the next is the shorter phrase more, not the longer.
    bench.run("section.set", json!({ "id": "section:intro", "fit": "repeat" }));
    bench.refuses("song.fit", json!({ "duration": 49 * SECOND, "tempoChange": 0.01 }), &["49 s", "48 s and 64 s"]);
}

/// The song is off by no more than is allowed, however little that is; what cannot be reached says how
/// close the song comes.
#[test]
fn a_small_tolerance_is_held() {
    let off = |bench: &mut Bench, tolerance: i64| {
        let answer = bench.try_run("song.fit", json!({ "duration": 121 * SECOND / 10, "tolerance": tolerance }))?;
        Ok::<i64, String>(answer["error"].as_i64().unwrap())
    };
    // The tempo is kept to a thousandth: 12 seconds at 119.008 instead of 120 are 27 millionths over 12.1.
    let micro = SECOND / 1_000_000;
    let error = off(&mut Bench::new(), 10 * micro).unwrap_err();
    assert!(error.contains("thousandth") && error.contains("12.100027 s") && error.contains("`tolerance`"), "{error}");
    let error = off(&mut Bench::new(), 50 * micro).unwrap();
    assert!((20 * micro..=30 * micro).contains(&error), "{error}");
    // When nothing is said it is a fiftieth of a second.
    assert!(Bench::new().run("song.fit", json!({ "duration": 121 * SECOND / 10 }))["error"].as_i64().unwrap() <= SECOND / 50);
}

#[test]
fn only_sections_that_repeat_change() {
    let mut bench = Bench::new();
    bench.refuses("song.fit", json!({ "duration": 20 * SECOND, "ids": ["section:intro"] }), &["Intro", "repeat"]);
    bench.run("section.set", json!({ "id": "section:main", "fit": "fixed" }));
    bench.refuses("song.fit", json!({ "duration": 20 * SECOND }), &["12 s", "fit"]);
    bench.run("edit.delete", json!({ "ids": ["section:intro", "section:main"] }));
    bench.refuses("song.fit", json!({ "duration": 20 * SECOND }), &["section.add"]);
}

/// Of two sections that could both give what is missing, the later one does.
#[test]
fn later_sections_change_first() {
    let mut bench = Bench::new();
    bench.run("section.set", json!({ "id": "section:intro", "fit": "repeat", "phrase": BAR }));
    fit(&mut bench, 14.0, json!({}));
    assert_eq!(bench.sections(), [("Intro".into(), 0, 2), ("Main".into(), 2, 5)]);
}

/// What is not in a changed section, and what was there of it, sounds as before.
#[test]
fn what_stays_sounds_the_same() {
    let mut bench = Bench::new();
    let before = bench.heard();
    fit(&mut bench, 16.0, json!({}));
    let after = bench.heard();
    let start = |note: &(String, i64, i64, u8)| note.1;
    let kept: Vec<_> = after.iter().filter(|note| start(note) < 12 * SECOND).cloned().collect();
    assert_eq!(kept, before);
    // The repeats are the last bar again: the notes of 10 to 12 seconds, two and four seconds later.
    let last: Vec<_> = before.iter().filter(|note| start(note) >= 10 * SECOND).collect();
    for by in [2, 4] {
        let again: Vec<_> = after.iter().filter(|note| (10 + by) * SECOND <= start(note) && start(note) < (12 + by) * SECOND).collect();
        assert_eq!(again.len(), last.len());
        assert!(again.iter().zip(&last).all(|(again, last)| again.1 - last.1 == by * SECOND && again.3 == last.3));
    }
}

/// Many sections with phrases of odd lengths are still fitted at once.
#[test]
fn a_song_of_many_sections_is_fitted_quickly() {
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro", "section:main"] }));
    let mut start = 0;
    for at in 0..24 {
        let bars = 1 + at % 5;
        bench.run(
            "section.add",
            json!({ "name": format!("S{at}"), "start": start, "duration": 2 * bars * BAR, "fit": "repeat", "phrase": bars * BAR }),
        );
        start += 2 * bars * BAR;
    }
    let now = std::time::Instant::now();
    let answer = fit(&mut bench, 333.0, json!({}));
    assert!((seconds(&answer["duration"]) - 333.0).abs() <= 0.02, "{answer}");
    // A debug build on a busy machine; a release build needs a small part of it.
    assert!(now.elapsed().as_secs() < 30, "{:?}", now.elapsed());
}

/// Runs `work` on a thread of its own, and fails when it is not done in time: worked out way by way, what is
/// asked here takes hours. The limit is for a debug build on a busy machine; it is met many times over.
fn soon<R: Send + 'static>(what: &str, work: impl FnOnce() -> R + Send + 'static) -> R {
    let (done, told) = channel();
    let start = std::time::Instant::now();
    std::thread::spawn(move || done.send(work()));
    let answer = told.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("{what} takes far too long, or failed above"));
    println!("{what}: {} ms", start.elapsed().as_millis());
    answer
}

/// As a refusal says it: to a thousandth.
fn in_seconds(ticks: i64) -> String {
    let text = format!("{:.3}", ticks as f64 / SECOND as f64);
    format!("{} s", text.trim_end_matches('0').trim_end_matches('.'))
}

/// What fit counts is whole phrases. Other time signatures leave a section made of them, or are refused.
#[test]
fn a_section_stays_made_of_whole_phrases() {
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro"] }));
    bench.run("section.set", json!({ "id": "section:main", "start": 0, "duration": 6 * BAR, "phrase": 2 * BAR }));
    let three = json!({ "meters": [{ "start": 0, "numerator": 3, "denominator": 4 }] });
    bench.refuses("song.setMeter", three.clone(), &["Main", "phrases of 8", "bar lines", "section.set"]);
    bench.run("section.set", json!({ "id": "section:main", "phrase": 3 * BAR }));
    bench.run("song.setMeter", three);
    let answer = bench.run("song.fit", json!({ "duration": 6 * SECOND, "tempoChange": 0 }));
    assert_eq!((&answer["duration"], bench.model.end().units()), (&json!(6 * SECOND), 3 * BAR));

    // One that is not, as after the edits of two people met, says so.
    let mut state = song();
    write(&mut state, |tx| tx.set(&id("main"), "phrase", json!(3 * BAR)).unwrap());
    Bench::on(state).refuses("song.fit", json!({ "duration": 9 * SECOND }), &["Main", "whole phrases of 12", "section.set"]);
}

/// Where a phrase ends is a bar line, by the bars there are and not by the first of the section alone: for a time
/// signature, for a phrase that is set, and for fit.
#[test]
fn phrases_end_on_the_bar_lines_there_are() {
    let quarter = BAR / 4;
    let meters = |all: &[(i64, i64)]| {
        let meters: Vec<_> = all.iter().map(|(start, beats)| json!({ "start": start * quarter, "numerator": beats, "denominator": 4 })).collect();
        json!({ "meters": meters })
    };
    let main = |duration: i64, phrase: i64| json!({ "id": "section:main", "duration": duration * quarter, "phrase": phrase * quarter });
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro"] }));
    bench.run("section.set", json!({ "id": "section:main", "start": 0, "duration": 7 * BAR, "phrase": null }));
    bench.run("song.setMeter", meters(&[(0, 7)]));
    bench.run("section.set", main(14, 7));
    // Two phrases of a bar of four and one of three.
    bench.run("song.setMeter", meters(&[(0, 4), (4, 3), (7, 4), (11, 3)]));
    bench.run("song.fit", json!({ "duration": 7 * SECOND / 2, "tempoChange": 0 }));
    assert_eq!(bench.model.sections[0].duration.units(), 7 * quarter);

    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro"] }));
    bench.run("section.set", json!({ "id": "section:main", "start": 0, "duration": 16 * quarter, "phrase": 8 * quarter }));
    // The first of two phrases would end one quarter into a bar.
    let three = meters(&[(0, 4), (4, 3)]);
    bench.refuses("song.setMeter", three.clone(), &["Main", "phrases of 8", "bar lines"]);
    bench.run("section.set", json!({ "id": "section:main", "phrase": null }));
    bench.run("song.setMeter", three);
    bench.refuses("section.set", main(16, 8), &["`phrase`", "bar line"]);
    let mut state = bench.state;
    write(&mut state, |tx| tx.set(&id("main"), "phrase", json!(8 * quarter)).unwrap());
    Bench::on(state).refuses("song.fit", json!({ "duration": 4 * SECOND }), &["Main", "whole phrases of 8"]);
}

/// A thirty-second note, a sixteenth of a second at 120 bpm: the shortest bar there is.
const SHORT: i64 = BAR / 32;

/// A song without a clip whose bars are thirty-seconds: sections of these lengths, each of phrases as long.
fn short_bars(sections: &[(i64, i64)]) -> Bench {
    let mut bench = Bench::new();
    bench.run("edit.delete", json!({ "ids": ["section:intro", "section:main", "clip:c1", "clip:c2", "clip:c3"] }));
    bench.run("song.setMeter", json!({ "meters": [{ "start": 0, "numerator": 1, "denominator": 32 }] }));
    let mut start = 0;
    for (at, (duration, phrase)) in sections.iter().enumerate() {
        let params =
            json!({ "name": format!("S{at}"), "start": start * SHORT, "duration": duration * SHORT, "fit": "repeat", "phrase": phrase * SHORT });
        bench.run("section.add", params);
        start += duration;
    }
    bench
}

/// Of short phrases beside very long ones there are billions of ways to be shorter than the long one, and none
/// of them has to be tried.
#[test]
fn a_long_section_beside_short_ones_is_answered_at_once() {
    let error = soon("a second", || {
        let mut bench = short_bars(&[(1, 1), (1, 1), (480_000, 480_000)]);
        bench.try_run("song.fit", json!({ "duration": SECOND })).unwrap_err()
    });
    assert!(error.contains("invalid-params") && error.contains("30000.125 s") && !error.contains(" and 30"), "{error}");
}

/// Two and three sections of the shortest phrases there are, and a song of more than eight hours: it is as long as
/// asked, and an automation that never changes goes along without a key for each of half a million phrases.
#[test]
fn a_very_long_song_of_very_short_phrases_is_made_soon() {
    for (what, sections) in [("two", &[(1, 1), (1, 1)][..]), ("three", &[(1, 1), (3, 1), (2, 2)])] {
        let (answer, keys, long) = soon(what, || {
            let mut bench = short_bars(sections);
            bench.run("edit.delete", json!({ "ids": ["effect:echo"] }));
            let keys = json!([{ "time": 0, "value": -6 }, { "time": SHORT, "value": -6 }]);
            bench.run("automation.set", json!({ "id": "track:lead", "param": "volume", "keys": keys }));
            let answer = bench.run("song.fit", json!({ "duration": 30_000 * SECOND }));
            let long = bench.model.sections.iter().map(|section| section.duration.units()).sum::<i64>();
            (answer, bench.model.track(&id("lead")).unwrap().automations[0].keys.len(), long)
        });
        assert_eq!((&answer["error"], &answer["tempoChange"]), (&json!(0), &json!(0.0)), "{answer}");
        assert_eq!(long, 480_000 * SHORT);
        assert!((2..=4).contains(&keys), "{keys} keys");
    }
}

/// Five hundred sections, no two beside each other with phrases of one length.
#[test]
fn a_song_of_hundreds_of_sections_is_fitted_soon() {
    let error = soon("hundreds", || {
        let sections: Vec<(i64, i64)> = (0..500).map(|at| (2 * (3 + at * 7 % 11), 3 + at * 7 % 11)).collect();
        let long: i64 = sections.iter().map(|(duration, _)| duration).sum();
        let mut bench = short_bars(&sections);
        let start = std::time::Instant::now();
        let answer = bench.run("song.fit", json!({ "duration": long * 13 / 10 * SECOND / 16 }));
        println!("the fit of them: {} ms", start.elapsed().as_millis());
        answer["error"].as_i64().unwrap()
    });
    assert!(error.abs() <= SECOND / 50, "{error}");
}

/// No length is named that no song can have, for its beats or for the clock.
#[test]
fn no_length_beyond_the_longest_song_is_offered() {
    let one = |bpm: i64, quarters: i64| {
        let mut bench = short_bars(&[(8 * quarters, 8 * quarters)]);
        bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": bpm }] }));
        bench
    };
    // Twice 40,000 quarter notes are more than the 65,536 there can be.
    let error = one(120, 40_000).try_run("song.fit", json!({ "duration": 21_000 * SECOND })).unwrap_err();
    assert!(error.contains("are 20000 s; `tempoChange: 0.048`"), "{error}");
    // 60,000 seconds are more than the clock counts, which is some 35,460.
    let error = one(40, 20_000).try_run("song.fit", json!({ "duration": 33_000 * SECOND })).unwrap_err();
    assert!(error.contains("are 30000 s;"), "{error}");
}

/// What is chosen is what trying every way finds: little change of the tempo, then few phrases, then the later
/// sections. What is refused names the nearest lengths there are.
#[test]
fn the_best_way_is_found_among_all() {
    let mut state = 7_u64;
    let mut pick = |most: i64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        1 + ((state >> 33) % most as u64) as i64
    };
    let (mut made, mut refused) = (0, 0);
    for _ in 0..120 {
        let sections: Vec<(i64, i64)> = (0..pick(4)).map(|_| (pick(3), 3 + pick(9))).map(|(held, phrase)| (held * phrase, phrase)).collect();
        let now: i64 = sections.iter().map(|(duration, _)| duration).sum();
        let target = pick(2 * now);
        // Every way, in thirty-seconds: how much the tempo changes, then what is changed.
        let mut ways: Vec<Vec<i64>> = vec![Vec::new()];
        for _ in &sections {
            ways = ways.iter().flat_map(|way| (1..=2 * now / 4 + 3).map(|count| way.iter().copied().chain([count]).collect())).collect();
            ways.retain(|way: &Vec<i64>| way.iter().zip(&sections).map(|(count, (_, phrase))| count * phrase).sum::<i64>() <= 2 * now + 24);
        }
        let long = |way: &[i64]| way.iter().zip(&sections).map(|(count, (_, phrase))| count * phrase).sum::<i64>();
        let changed =
            |way: &[i64]| -> Vec<i64> { way.iter().zip(&sections).map(|(count, (duration, phrase))| (count - duration / phrase).abs()).collect() };
        let best = ways.iter().min_by_key(|way| ((long(way) - target).abs(), changed(way).iter().sum::<i64>(), changed(way))).unwrap();
        let off = (long(best) as f64 / target as f64 - 1.0).abs();
        let mut bench = short_bars(&sections);
        let asked = json!({ "duration": target * SECOND / 16, "tempoChange": 0.05 });
        match bench.try_run("song.fit", asked) {
            Ok(answer) => {
                made += 1;
                assert!(off <= 0.05, "{sections:?} to {target}: {answer}");
                let after: Vec<i64> = bench.model.sections.iter().map(|section| section.duration.units() / SHORT).collect();
                assert_eq!(after.iter().sum::<i64>(), long(best), "{sections:?} to {target}");
                let counts: Vec<i64> = after.iter().zip(&sections).map(|(after, (_, phrase))| after / phrase).collect();
                assert_eq!(changed(&counts), changed(best), "{sections:?} to {target}: {counts:?}, not {best:?}");
            }
            Err(error) => {
                refused += 1;
                assert!(off > 0.05, "{sections:?} to {target}: {error}");
                let lengths = || ways.iter().map(|way| long(way));
                let near = [lengths().filter(|long| *long <= target).max(), lengths().filter(|long| *long >= target).min()];
                let near: Vec<String> = near.into_iter().flatten().map(|long| in_seconds(long * SECOND / 16)).collect();
                assert!(error.contains(&format!("are {}", near.join(" and "))), "{sections:?} to {target}: {error} says {near:?}");
            }
        }
    }
    assert!(made > 20 && refused > 20, "{made} made, {refused} refused");
}
