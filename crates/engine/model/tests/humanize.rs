//! `note.humanize`: the same seed does the same, nothing goes further than it may, and what is heard
//! as notes stays so.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use serde_json::{Value, json};

type Notes = Vec<(String, i64, i64, u8, f64)>;

fn notes(bench: &Bench) -> Notes {
    let pattern = bench.model.pattern(&id("riff")).unwrap();
    let mut notes: Notes = pattern
        .notes
        .iter()
        .map(|note| (note.id.as_str().to_owned(), note.start.units(), note.duration.units(), note.pitch, note.velocity))
        .collect();
    notes.sort_by(|a, b| a.0.cmp(&b.0));
    notes
}

/// A bar of 16 sixteenths of one pitch, one after the other, over the song's three notes.
fn hats() -> Bench {
    let mut bench = Bench::new();
    let step = QUARTER / 4;
    let hats: Vec<Value> = (0..16).map(|at| json!({ "start": at * step, "duration": step, "pitch": 90, "velocity": 0.6 })).collect();
    bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": hats }));
    bench
}

#[test]
fn the_same_seed_does_the_same() {
    let vary = |seed: i64| {
        let mut bench = Bench::new();
        let answer = bench.run("note.humanize", json!({ "pattern": "pattern:riff", "seed": seed }));
        (answer["changed"].as_i64().unwrap(), notes(&bench))
    };
    assert_eq!(vary(7), vary(7));
    assert_ne!(vary(7).1, vary(8).1);
    assert_eq!(vary(7).0, 3);
}

/// What a note gets follows from the seed and the note alone: others chosen or added change nothing.
#[test]
fn a_note_is_varied_by_itself() {
    let (mut one, mut all) = (Bench::new(), Bench::new());
    one.run("note.humanize", json!({ "ids": ["note:n1"], "seed": 3 }));
    all.run("note.add", json!({ "pattern": "pattern:riff", "notes": [{ "start": 5, "duration": 100, "pitch": 40 }] }));
    all.run("note.humanize", json!({ "pattern": "pattern:riff", "seed": 3 }));
    let of = |bench: &Bench| notes(bench).into_iter().find(|note| note.0 == "n1").unwrap();
    assert_eq!(of(&one), of(&all));
    let before = notes(&Bench::new());
    let after = notes(&one);
    assert_eq!([&after[0], &after[2]], [&before[0], &before[2]], "the others stay");
}

/// A velocity is kept to three decimals, but not at the price of going further than was asked.
#[test]
fn a_velocity_goes_no_further_than_asked() {
    let velocities = [0.8005, 0.79951, 0.123_456, 0.9996, 0.0015];
    let mut moved = 0;
    for most in [0.0001, 0.0004, 0.002] {
        for seed in 0..20 {
            let mut bench = Bench::new();
            let more: Vec<Value> =
                (0..5).map(|at| json!({ "start": at * QUARTER / 2, "duration": 100, "pitch": 40, "velocity": velocities[at as usize] })).collect();
            bench.run("note.add", json!({ "pattern": "pattern:riff", "notes": more }));
            let before = notes(&bench);
            bench.run("note.humanize", json!({ "pattern": "pattern:riff", "velocity": most, "seed": seed }));
            for (before, after) in before.iter().zip(notes(&bench)) {
                let by = (after.4 - before.4).abs();
                assert!(by <= most + 1e-12, "seed {seed}: from {} to {}, more than {most}", before.4, after.4);
                moved += usize::from(by > 0.0);
            }
        }
    }
    assert!(moved > 300, "they do move: {moved}");
}

#[test]
fn nothing_goes_further_than_it_may() {
    for (time, velocity) in [(None, None), (Some(QUARTER / 2), Some(0.3)), (Some(0), None), (None, Some(0.0))] {
        let mut bench = hats();
        let before = notes(&bench);
        let mut params = json!({ "pattern": "pattern:riff", "seed": 11 });
        if let Some(time) = time {
            params["time"] = json!(time);
        }
        if let Some(velocity) = velocity {
            params["velocity"] = json!(velocity);
        }
        bench.run("note.humanize", params);
        let after = notes(&bench);
        let (time, velocity) = (time.unwrap_or(QUARTER / 64), velocity.unwrap_or(0.1));
        // A sixteenth has a sixteenth to the next one, and moves by a third of that at most.
        let reach = time.min(QUARTER / 4 / 3);
        let moved = |hats: bool| {
            let both = before.iter().zip(&after).filter(|(note, _)| (note.3 == 90) == hats);
            both.map(|(before, after)| (after.1 - before.1).abs()).max().unwrap()
        };
        let far = moved(true);
        let loud = before.iter().zip(&after).map(|(before, after)| (after.4 - before.4).abs()).fold(0.0, f64::max);
        assert!(far <= reach && moved(false) <= time && loud <= velocity + 0.001, "{far} {loud}");
        assert!((far > reach / 3 || time == 0) && (loud > velocity / 3.0 || velocity == 0.0), "{far} {loud}: they do move");
        assert!(after.iter().all(|note| (0..BAR).contains(&note.1) && note.1 + note.2 <= BAR && note.4 > 0.0 && note.4 <= 1.0));
    }
}

/// Notes of one pitch keep their order, none sounds into the next, and each is still heard as a note,
/// however far they may move and whichever of them are chosen.
#[test]
fn notes_of_one_pitch_do_not_run_into_each_other() {
    let step = QUARTER / 4;
    // Which of the sixteenths are chosen: all, every second, and all but each fourth.
    let every: [fn(usize) -> bool; 4] = [|_| true, |at| at % 2 == 0, |at| at % 2 == 1, |at| at % 4 != 3];
    for (seed, chosen) in (0..40).flat_map(|seed| every.map(|chosen| (seed, chosen))) {
        for time in [QUARTER / 16, QUARTER] {
            let mut bench = hats();
            let mut before: Vec<_> = notes(&bench).into_iter().filter(|note| note.3 == 90).collect();
            before.sort_by_key(|note| note.1);
            let ids: Vec<Value> =
                before.iter().enumerate().filter(|(at, _)| chosen(*at)).map(|(_, note)| json!(format!("note:{}", note.0))).collect();
            bench.run("note.humanize", json!({ "ids": ids, "seed": seed, "time": time }));
            let mut after: Vec<_> = notes(&bench).into_iter().filter(|note| note.3 == 90).collect();
            after.sort_by_key(|note| note.1);
            let names = |notes: &Notes| notes.iter().map(|note| note.0.clone()).collect::<Vec<_>>();
            assert_eq!(names(&after), names(&before), "{seed} {time}: their order");
            let shortest = after.iter().map(|note| note.2).min().unwrap();
            assert!(shortest >= step / 3, "{seed} {time}: one lasts {shortest} of {step}");
            for two in after.windows(2) {
                assert!(two[1].1 - two[0].1 >= step / 3, "{seed} {time}: {two:?}");
                assert!(two[0].1 + two[0].2 <= two[1].1, "{seed} {time}: {two:?}");
            }
        }
    }
}

#[test]
fn what_it_cannot_do_is_refused() {
    let mut bench = Bench::new();
    bench.refuses("note.humanize", json!({ "pattern": "pattern:riff" }), &["`seed`", "required"]);
    bench.refuses("note.humanize", json!({ "seed": 1 }), &["either `pattern`"]);
    bench.refuses("note.humanize", json!({ "seed": 1, "pattern": "pattern:riff", "ids": ["note:n0"] }), &["either `pattern`"]);
    bench.refuses("note.humanize", json!({ "seed": 1, "pattern": "pattern:gone" }), &["not-found"]);
    bench.refuses("note.humanize", json!({ "seed": 1, "pattern": "pattern:riff", "time": QUARTER + 1 }), &["`time`", "quarter note"]);
    bench.refuses("note.humanize", json!({ "seed": 1, "pattern": "pattern:riff", "velocity": 1.5 }), &["`velocity`"]);
    bench.refuses("note.humanize", json!({ "seed": -1, "pattern": "pattern:riff" }), &["`seed`"]);
}
