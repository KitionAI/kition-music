//! What a track plays, and a song as a MIDI file.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_media_music::midi::{MidiNote, MidiSong, MidiTrack};
use kition_media_music::synth::instruments;
use kition_music_model::score::score;
use kition_music_model::{Edit, midi, play};
use serde_json::{Value, json};

fn played(bench: &Bench, track: &str) -> Vec<(i64, i64, u8)> {
    let track = bench.model.track(&id(track)).unwrap();
    play::played(&bench.model, track).unwrap().iter().map(|note| (note.start, note.end, note.pitch)).collect()
}

/// Runs an import as the document does.
fn import(bench: &mut Bench, song: &MidiSong, tempos: Option<bool>) -> Result<Value, String> {
    let before = bench.state.state_json().unwrap();
    let model = &bench.model;
    let done = bench.state.transact(&kition_kit::kdm::Origin::person("person:test"), |tx| {
        midi::import(&mut Edit { model, tx }, song, tempos).map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
    });
    match done {
        Ok(answer) => {
            assert!(!kition_music_kdm::file::repair_once(&mut bench.state).unwrap(), "the import left something to repair");
            bench.model = kition_music_kdm::SongModel::read(&bench.state).unwrap();
            Ok(answer)
        }
        Err(error) => {
            assert_eq!(bench.state.state_json().unwrap(), before);
            Err(error.to_string())
        }
    }
}

fn empty() -> Bench {
    Bench::on(kition_music_kdm::create_kdm_state("New", kition_kit::kdm::ActorId::random(), &kition_kit::kdm::Origin::system("create")).unwrap())
}

#[test]
fn a_clip_repeats_its_pattern_and_cuts_its_ends() {
    let mut bench = Bench::new();
    assert_eq!(played(&bench, "bass").len(), 6 * 3);
    // From the second beat of the pattern, for five beats: 64 67 (rest) 60 64.
    bench.run("clip.set", json!({ "id": "clip:c2", "sourceIn": QUARTER, "duration": 5 * QUARTER }));
    let from = 2 * BAR;
    let notes: Vec<_> = played(&bench, "lead").into_iter().filter(|(start, ..)| *start >= from).collect();
    let at = |beat: i64| from + beat * QUARTER;
    assert_eq!(notes, [(at(0), at(1), 64), (at(1), at(2), 67), (at(3), at(4), 60), (at(4), at(5), 64)]);
}

#[test]
fn a_note_ends_with_its_clip() {
    let mut bench = Bench::new();
    bench.run("note.set", json!({ "notes": [{ "id": "note:n2", "duration": BAR }] }));
    bench.run("clip.set", json!({ "id": "clip:c1", "duration": BAR }));
    assert_eq!(played(&bench, "lead")[2], (2 * QUARTER, BAR, 67));
}

/// A note held over the end of its clip goes on in the next one when that one continues it, as it does
/// where a clip repeats its pattern. So wherever a clip is split, the score is the one of the whole.
#[test]
fn a_split_clip_scores_as_the_whole() {
    let mut bench = Bench::new();
    // The third note lasts a bar, over the end of the pattern; the second eighth of a beat swings.
    bench.run("note.set", json!({ "notes": [{ "id": "note:n2", "duration": BAR }, { "id": "note:n1", "start": 3 * QUARTER / 2, "duration": BAR }] }));
    for swing in [0, 1] {
        bench.run("song.set", json!({ "swing": swing }));
        let whole = score(&bench.model, 48_000).unwrap();
        for places in [&[2 * BAR][..], &[QUARTER + 5], &[3 * QUARTER / 2 + 100], &[BAR + 3 * QUARTER, 3 * BAR, 3 * BAR + 1]] {
            let state = bench.state.state_json().unwrap();
            for at in places {
                let clip = bench.model.track(&id("bass")).unwrap().clips.last().unwrap().id.clone();
                bench.run("clip.split", json!({ "id": format!("clip:{}", clip.as_str()), "time": at }));
            }
            assert_eq!(bench.model.track(&id("bass")).unwrap().clips.len(), places.len() + 1);
            assert_eq!(score(&bench.model, 48_000).unwrap(), whole, "swing {swing}, split at {places:?}");
            for _ in places {
                bench.state.undo().unwrap();
            }
            assert_eq!(bench.state.state_json().unwrap(), state);
            bench.model = kition_music_kdm::SongModel::read(&bench.state).unwrap();
        }
    }
}

/// Copies of a clip in a row sound as the pattern looped in one clip, and as that clip split: the score and the
/// MIDI file are the same, each note's chance too, as they all count from the first of them.
#[test]
fn copies_in_a_row_sound_as_the_pattern_looped() {
    let mut bench = Bench::new();
    // The last note is held over the end of the pattern.
    bench.run("note.set", json!({ "notes": [{ "id": "note:n2", "duration": BAR }, { "id": "note:n1", "start": 3 * QUARTER / 2 }] }));
    bench.run("song.set", json!({ "swing": 0.7 }));
    let heard = |bench: &Bench| (score(&bench.model, 48_000).unwrap(), midi::export(&bench.model).unwrap().write());
    let looped = heard(&bench);
    let bass = |bench: &Bench| bench.model.track(&id("bass")).unwrap().clips.len();

    for at in 1..6 {
        let clip = bench.model.track(&id("bass")).unwrap().clips.last().unwrap().id.clone();
        bench.run("clip.split", json!({ "id": format!("clip:{}", clip.as_str()), "time": at * BAR }));
    }
    assert!(bass(&bench) == 6 && heard(&bench) == looped, "split");

    let mut bench = Bench { state: song(), ..bench };
    bench.model = kition_music_kdm::SongModel::read(&bench.state).unwrap();
    bench.run("note.set", json!({ "notes": [{ "id": "note:n2", "duration": BAR }, { "id": "note:n1", "start": 3 * QUARTER / 2 }] }));
    bench.run("song.set", json!({ "swing": 0.7 }));
    bench.run("clip.set", json!({ "id": "clip:c3", "duration": BAR }));
    bench.run("clip.add", json!({ "track": "track:bass", "pattern": "pattern:riff", "start": BAR }));
    bench.run("edit.duplicate", json!({ "ids": [format!("clip:{}", bench.model.track(&id("bass")).unwrap().clips[1].id.as_str())] }));
    for at in 3..6 {
        bench.run("clip.add", json!({ "track": "track:bass", "pattern": "pattern:riff", "start": at * BAR }));
    }
    assert!(bass(&bench) == 6 && heard(&bench) == looped, "copies in a row");
}

/// Where the next clip does not go on with what this one plays, a held note ends with its clip.
#[test]
fn a_held_note_ends_where_nothing_continues_its_clip() {
    let cut = 5 * BAR;
    let split = || {
        let mut bench = Bench::new();
        bench.run("note.set", json!({ "notes": [{ "id": "note:n2", "duration": BAR }] }));
        let second = bench.run("clip.split", json!({ "id": "clip:c3", "time": cut }))["ids"][1].clone();
        (bench, second)
    };
    // The last note that starts before the cut, half a bar before it.
    let end = |bench: &Bench| {
        let last = played(bench, "bass").into_iter().rfind(|(start, ..)| *start < cut).unwrap();
        assert_eq!((last.0, last.2), (cut - BAR / 2, 67));
        last.1
    };
    let (bench, _) = split();
    assert_eq!(end(&bench), cut + BAR / 2, "it goes on");
    let other = |bench: &mut Bench| bench.run("pattern.add", json!({ "name": "Other", "duration": BAR }))["id"].clone();
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Bench, Value));
    let changes: [Change<'_>; 4] = [
        ("moved away", &|bench, second| drop(bench.run("clip.move", json!({ "ids": [second], "startBy": 1 })))),
        ("muted", &|bench, second| drop(bench.run("clip.set", json!({ "id": second, "muted": true })))),
        ("of another pattern", &|bench, second| {
            let pattern = other(bench);
            bench.run("clip.set", json!({ "id": second, "pattern": pattern }));
        }),
        ("from another place in it", &|bench, second| drop(bench.run("clip.set", json!({ "id": second, "sourceIn": QUARTER })))),
    ];
    for (what, change) in changes {
        let (mut bench, second) = split();
        change(&mut bench, second);
        assert_eq!(end(&bench), cut, "the next clip is {what}");
    }
}

/// Swing 1 on eighths is a triplet: the second eighth of each beat starts two thirds into it.
#[test]
fn swing_delays_every_second_note_of_its_grid() {
    let mut bench = Bench::new();
    let eighth = QUARTER / 2;
    let notes: Vec<Value> = (0..8).map(|at| json!({ "start": at * eighth, "duration": eighth, "pitch": 60 })).collect();
    let pattern = bench.run("pattern.add", json!({ "name": "Eighths", "duration": BAR, "notes": notes }))["id"].clone();
    bench.run("clip.add", json!({ "track": "track:bass", "pattern": pattern, "start": 6 * BAR, "duration": BAR }));
    let starts = |bench: &Bench| -> Vec<i64> {
        played(bench, "bass").iter().filter(|(start, ..)| *start >= 6 * BAR).map(|(start, ..)| start - 6 * BAR).collect()
    };
    let straight: Vec<i64> = (0..8).map(|at| at * eighth).collect();
    assert_eq!(starts(&bench), straight);
    bench.run("song.set", json!({ "swing": 1 }));
    let triplets: Vec<i64> = (0..4).flat_map(|beat| [beat * QUARTER, beat * QUARTER + QUARTER * 2 / 3]).collect();
    assert_eq!(starts(&bench), triplets);
    // The notes before the late ones last until they start: nothing overlaps, nothing tears.
    let heard: Vec<_> = played(&bench, "bass").into_iter().filter(|(start, ..)| *start >= 6 * BAR).collect();
    assert!(heard.windows(2).all(|pair| pair[0].1 == pair[1].0));
    // Sixteenths swing within the eighth: the eighths stay.
    bench.run("song.set", json!({ "swingGrid": "sixteenth" }));
    assert_eq!(starts(&bench), straight);
    // A pattern's own swing wins.
    bench.run("song.set", json!({ "swingGrid": "eighth" }));
    bench.run("pattern.set", json!({ "id": pattern, "swing": 0 }));
    assert_eq!(starts(&bench), straight);
}

#[test]
fn swing_keeps_the_order_of_all_notes() {
    let mut bench = Bench::new();
    bench.run(
        "song.setMeter",
        json!({ "meters": [{ "start": 0, "numerator": 4, "denominator": 4 }, { "start": 6 * BAR, "numerator": 7, "denominator": 8 }] }),
    );
    for sixteenths in [false, true] {
        for amount in [0.1, 0.5, 1.0] {
            let swing = play::Swing::new(&bench.model.map, amount, sixteenths);
            let moved: Vec<i64> = (0..8 * BAR).step_by(35).map(|at| swing.at(at)).collect();
            assert!(moved.is_sorted(), "{amount} {sixteenths}");
            // Bar lines never move.
            assert!((0..=6).map(|bar| bar * BAR).chain([6 * BAR + 7 * QUARTER / 2]).all(|line| swing.at(line) == line));
        }
    }
}

#[test]
fn solo_is_heard_alone_with_what_it_plays_into() {
    let mut bench = Bench::new();
    let heard = |bench: &Bench| -> Vec<String> {
        play::heard(&bench.model).into_iter().filter(|(_, on)| *on).map(|(id, _)| id.as_str().to_owned()).collect()
    };
    assert_eq!(heard(&bench), ["bass", "lead", "master", "room"]);
    bench.run("track.set", json!({ "id": "track:bass", "solo": true }));
    assert_eq!(heard(&bench), ["bass", "master", "room"]);
    bench.run("track.set", json!({ "id": "track:bass", "solo": false }));
    // A solo submix is made of what plays into it.
    bench.run("track.set", json!({ "id": "track:room", "solo": true }));
    assert_eq!(heard(&bench), ["bass", "master", "room"]);
    bench.run("track.set", json!({ "id": "track:bass", "muted": true }));
    assert_eq!(heard(&bench), ["master", "room"]);
}

/// Whether a track is heard is told in a moment, however often it is sent to a submix that is solo.
#[test]
fn many_sends_are_followed_in_a_moment() {
    let mut state = song();
    write(&mut state, |tx| {
        for at in 0..100_000 {
            let send = id(&format!("send{at}"));
            tx.create_with_id("Send", &send, kition_music_kdm::fields(json!({ "submix": "room", "level": -96 }))).unwrap();
            tx.list_insert(&id("lead"), "sends", at, &send).unwrap();
        }
        tx.set(&id("room"), "solo", json!(true)).unwrap();
    });
    let bench = Bench::on(state);
    let start = std::time::Instant::now();
    let heard = play::heard_at_all(&bench.model);
    let took = start.elapsed();
    assert_eq!(heard.values().filter(|heard| **heard).count(), 4, "{heard:?}");
    assert!(took.as_secs() < 2, "{took:?}");
}

/// A song exported and read back into an empty one plays the same notes at the same times.
#[test]
fn a_song_survives_a_midi_file() {
    let mut bench = Bench::new();
    let third = QUARTER / 3;
    let notes: Vec<Value> = (0..12).map(|at| json!({ "start": at * third, "duration": third, "pitch": 48 + at, "velocity": 0.5 })).collect();
    let pattern = bench.run("pattern.add", json!({ "name": "Triplets", "duration": BAR, "notes": notes }))["id"].clone();
    bench.run("clip.add", json!({ "track": "track:lead", "pattern": pattern, "start": 4 * BAR, "duration": BAR }));
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 100 }, { "start": 2 * BAR, "bpm": 150 }] }));
    bench.run("song.set", json!({ "tonic": "eFlat", "scale": "minor", "swing": 0.6 }));
    let first = midi::export(&bench.model).unwrap();
    assert_eq!(first.tracks.iter().map(|track| track.name.as_str()).collect::<Vec<_>>(), ["instrument", "instrument"]);

    let mut other = empty();
    let answer = import(&mut other, &MidiSong::read(&first.write()).unwrap(), None).unwrap();
    assert_eq!((answer["tracks"].as_array().unwrap().len(), answer["sections"].as_array().unwrap().len()), (2, 2));
    assert_eq!(other.sections(), bench.sections());
    assert_eq!((other.model.tonic.as_deref(), other.model.scale.as_deref()), (Some("eFlat"), Some("minor")));
    let second = midi::export(&other.model).unwrap();
    assert_eq!(second.tempos, first.tempos);
    assert_eq!(second.meters, first.meters);
    assert_eq!(second.markers, first.markers);
    for (one, two) in first.tracks.iter().zip(&second.tracks) {
        assert_eq!(one.notes, two.notes);
        assert_eq!((one.volume, one.pan, one.drums), (two.volume, two.pan, two.drums));
    }
}

/// What a file is written in: the clock time of a ramp is the song's within a thousandth of a second.
#[test]
fn a_ramp_is_written_as_steps() {
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60, "ramp": true }, { "start": 4 * BAR, "bpm": 180 }] }));
    let file = midi::export(&bench.model).unwrap();
    let end = 6 * BAR as u64;
    let ends = file.tempos.iter().skip(1).map(|(at, _)| *at).chain([end]);
    let micros: f64 = file.tempos.iter().zip(ends).map(|((at, micros), end)| (end - at) as f64 / QUARTER as f64 * f64::from(*micros)).sum();
    let ticks = bench.model.map.timing().unwrap().tick_at(kition_music_kdm::Beat::new(6 * BAR).unwrap()).unwrap().ticks();
    assert!((micros / 1e6 - ticks as f64 / SECOND as f64).abs() < 1e-3, "{micros}");
}

/// A file has at most as many notes as a song plays, all its tracks together.
#[test]
fn a_file_has_no_more_notes_than_a_song_plays() {
    let mut bench = Bench::new();
    let notes: Vec<Value> = (0..100).map(|at| json!({ "start": 0, "duration": 100, "pitch": at + 20 })).collect();
    let pattern = bench.run("pattern.add", json!({ "name": "Wall", "duration": QUARTER, "notes": notes }))["id"].clone();
    for track in ["track:lead", "track:bass"] {
        bench.run("clip.add", json!({ "track": track, "pattern": pattern, "start": 6 * BAR, "duration": 6_000 * QUARTER }));
    }
    let refused = midi::export(&bench.model).unwrap_err().to_string();
    assert!(refused.contains("more than 1000000 notes"), "{refused}");
    bench.run("track.set", json!({ "id": "track:bass", "muted": true }));
    assert_eq!(midi::export(&bench.model).unwrap().tracks[0].notes.len(), 600_000 + 9);
}

/// A file has the steps of a ramp, which are more than a song has tempos where it is long. It is a ramp again in the
/// song that is made of it, which sounds the same and is changed as any other.
#[test]
fn a_long_ramp_comes_back_from_a_midi_file() {
    let back = |tempos: &Value| {
        let mut bench = Bench::new();
        bench.run("song.setTempo", json!({ "tempos": tempos }));
        let file = MidiSong::read(&midi::export(&bench.model).unwrap().write()).unwrap();
        assert!(file.tempos.len() > 1_000, "{}", file.tempos.len());
        let mut other = empty();
        import(&mut other, &file, None).unwrap();
        (bench, other)
    };
    let tempos = json!([{ "start": 0, "bpm": 60, "ramp": true }, { "start": 64 * BAR, "bpm": 180 }]);
    let (_, mut other) = back(&tempos);
    assert_eq!(other.state.get(&kition_music_kdm::root_id(), "map").unwrap()["tempos"], tempos);
    other.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 60, "ramp": true }, { "start": 64 * BAR, "bpm": 170 }] }));

    // One after another, slower and faster, with tempos that hold before, between and after them, one that ends
    // beside another tempo than it went to, and one that ends inside a step.
    let (one, two) = back(&json!([
        { "start": 0, "bpm": 100 },
        { "start": BAR, "bpm": 90, "ramp": true },
        { "start": 40 * BAR, "bpm": 170, "ramp": true },
        { "start": 60 * BAR, "bpm": 80.5 },
        { "start": 70 * BAR, "bpm": 80.5, "ramp": true },
        { "start": 90 * BAR - 1, "bpm": 120 },
        { "start": 90 * BAR, "bpm": 60 },
        { "start": 95 * BAR, "bpm": 61, "ramp": true },
        { "start": 130 * BAR + 1_000, "bpm": 240 },
    ]));
    assert!(two.model.map.tempos.len() < 20, "{:?}", two.model.map.tempos);
    let [one, two] = [&one, &two].map(|bench| bench.model.map.timing().unwrap());
    for step in 0..135 * 16 {
        // In the middle of a step, for where the parts of one meet.
        let at = kition_music_kdm::Beat::new(step * QUARTER / 4 + 300).unwrap();
        let (was, is) = (one.milli_bpm_at(at), two.milli_bpm_at(at));
        assert!(was.abs_diff(is) <= 10, "{step}: {was} {is}");
        assert!((one.tick_at(at).unwrap().ticks() - two.tick_at(at).unwrap().ticks()).abs() < SECOND / 100, "{step}");
    }
}

/// Steps are read as a ramp only where a ramp sounds as they do. Others stay, beside one that is read as such; where
/// that leaves more than a song has, they are refused.
#[test]
fn steps_no_ramp_sounds_as_stay() {
    let sixteenth = QUARTER / 4;
    // Five on a line, the last of which holds: a ramp to it would not be in the middle of a step where they are.
    let mut tempos: Vec<Value> = (0..5).map(|at| json!({ "start": at * sixteenth, "bpm": 60 + 30 * at })).collect();
    tempos.push(json!({ "start": 8 * BAR, "bpm": 180, "ramp": true }));
    tempos.push(json!({ "start": 80 * BAR, "bpm": 60 }));
    let mut bench = Bench::new();
    bench.run("song.setTempo", json!({ "tempos": tempos }));
    let song = MidiSong::read(&midi::export(&bench.model).unwrap().write()).unwrap();
    assert!(song.tempos.len() > 1_000, "{}", song.tempos.len());
    let mut other = empty();
    import(&mut other, &song, None).unwrap();
    assert_eq!(other.state.get(&kition_music_kdm::root_id(), "map").unwrap()["tempos"], json!(tempos));

    // A long line that ends beside another tempo than it goes to.
    let mut song = file(&[(0, 100)]);
    song.tempos = (0..1_100).map(|at| ((at * sixteenth) as u64, (60e6 / (60.0 + at as f64 / 10.0)).round() as u32)).collect();
    song.tempos.push(((1_100 * sixteenth) as u64, 1_000_000));
    let refused = import(&mut empty(), &song, None).unwrap_err();
    assert!(refused.contains("more than 1000 tempos"), "{refused}");
}

/// One limit for what is brought in and for what is edited; a song that has more than that is still changed.
#[test]
fn a_song_has_at_most_so_many_tempos() {
    let many = |count: i64| (0..count).map(|at| json!({ "start": at * QUARTER, "bpm": 100 + at * 7 % 13 })).collect::<Vec<_>>();
    let mut song = file(&[(0, 100)]);
    song.tempos = (0..1_001).map(|at| (at * QUARTER as u64, 400_000 + (at * 7 % 13) as u32 * 1_000)).collect();
    let refused = import(&mut empty(), &song, None).unwrap_err();
    assert!(refused.contains("more than 1000 tempos") && refused.contains("`tempos: false`"), "{refused}");
    import(&mut empty(), &song, Some(false)).unwrap();

    let mut bench = Bench::new();
    bench.refuses("song.setTempo", json!({ "tempos": many(1_001) }), &["1001", "at most 1000 tempos"]);
    let mut state = common::song();
    write(&mut state, |tx| {
        let map = json!({ "tempos": many(1_200), "meters": [{ "start": 0, "numerator": 4, "denominator": 4 }] });
        tx.set(&kition_music_kdm::root_id(), "map", map).unwrap();
    });
    let mut bench = Bench::on(state);
    bench.refuses("song.setTempo", json!({ "tempos": many(1_201) }), &["at most 1000 tempos"]);
    for count in [1_200, 1_100, 1_000] {
        bench.run("song.setTempo", json!({ "tempos": many(count) }));
    }
    bench.refuses("song.setTempo", json!({ "tempos": many(1_001) }), &["at most 1000 tempos"]);
}

#[test]
fn what_is_not_heard_is_not_exported() {
    let mut bench = Bench::new();
    bench.run("track.set", json!({ "id": "track:lead", "muted": true }));
    bench.run("note.set", json!({ "notes": [{ "id": "note:n0", "muted": true }] }));
    let file = midi::export(&bench.model).unwrap();
    assert_eq!(file.tracks.len(), 1);
    assert_eq!(file.tracks[0].notes.len(), 12);
}

fn file(notes: &[(u64, u64)]) -> MidiSong {
    let notes = notes.iter().map(|&(start, duration)| MidiNote { start, duration, pitch: 60, velocity: 100 }).collect();
    let track = MidiTrack { name: "Keys".into(), drums: false, program: Some(4), volume: None, pan: None, notes };
    MidiSong { name: String::new(), tempos: vec![(0, 400_000)], meters: vec![(0, 3, 4)], key: None, markers: Vec::new(), tracks: vec![track] }
}

/// The kinds of the instruments a file's tracks are brought in with, in their order.
fn kinds(song: &MidiSong) -> Vec<String> {
    let mut bench = empty();
    import(&mut bench, song, None).unwrap();
    bench.model.tracks.iter().filter_map(|track| Some(track.instrument.as_ref()?.kind.clone())).collect()
}

/// Every instrument asks for a sound of its own in a file and comes back from it as itself: a recorded one
/// is no synthesizer lead there, and both drum kits are on the drum channel.
#[test]
fn every_instrument_comes_back_from_a_midi_file() {
    let mut bench = empty();
    let pattern = bench.run("pattern.add", json!({ "name": "Hit", "duration": BAR, "notes": [{ "start": 0, "duration": QUARTER, "pitch": 38 }] }));
    let own: Vec<&str> = instruments().map(|info| info.id).filter(|id| *id != "sampler").collect();
    assert!(own.len() >= 12, "{own:?}");
    for kind in &own {
        let track = bench.run("track.add", json!({ "name": kind, "instrument": { "kind": kind } }))["id"].clone();
        bench.run("clip.add", json!({ "track": track, "pattern": pattern["id"], "start": 0, "duration": BAR }));
    }
    let file = MidiSong::read(&midi::export(&bench.model).unwrap().write()).unwrap();
    assert_eq!(file.tracks.len(), own.len());
    let mut asked = Vec::new();
    for (track, kind) in file.tracks.iter().zip(&own) {
        assert_eq!(&track.name, kind);
        assert_eq!(track.drums, ["drums", "acousticDrums"].contains(kind), "{kind}");
        assert_eq!(track.program == Some(81), *kind == "subtractive", "{kind} asks for {:?}", track.program);
        assert!(!asked.contains(&(track.drums, track.program)), "{kind} asks for what another does: {:?}", track.program);
        asked.push((track.drums, track.program));
    }
    assert_eq!(kinds(&file), own);
}

/// A file of another program: what it asks for is played by the instrument that sounds closest.
#[test]
fn a_program_is_played_by_what_is_near_it() {
    let track = |drums: bool, program: Option<u8>, starts: &[u64]| MidiTrack {
        name: "Part".into(),
        drums,
        program,
        volume: None,
        pan: None,
        notes: starts.iter().map(|&start| MidiNote { start, duration: QUARTER as u64, pitch: 38, velocity: 100 }).collect(),
    };
    let next = QUARTER as u64;
    let near: &[(&str, &[u8])] = &[
        ("piano", &[0, 1, 2, 3]),
        ("electricPiano", &[4, 5, 6, 7, 8, 11, 12, 14]),
        ("zither", &[15, 104, 107]),
        // An organ, a distorted guitar, a choir, a saxophone, a lead, a pad, a helicopter.
        ("subtractive", &[16, 23, 29, 30, 52, 56, 65, 80, 81, 88, 108, 125]),
        ("guitar", &[24, 25, 28, 31, 45, 46]),
        ("electricBass", &[32, 33, 35, 37]),
        ("bass", &[38, 39]),
        ("strings", &[40, 42, 44, 48, 51]),
        ("flute", &[72, 73, 77, 79]),
        ("fiddle", &[110]),
    ];
    let mut song = MidiSong { meters: vec![(0, 4, 4)], tempos: vec![(0, 500_000)], ..MidiSong::default() };
    let mut wanted = Vec::new();
    for (kind, programs) in near {
        song.tracks.extend(programs.iter().map(|&program| track(false, Some(program), &[0, next])));
        wanted.extend(programs.iter().map(|_| *kind));
    }
    // One that does not say is a piano, as in every other program.
    song.tracks.push(track(false, None, &[0]));
    wanted.push("piano");
    for (kind, program) in
        [("acousticDrums", None), ("acousticDrums", Some(0)), ("acousticDrums", Some(40)), ("drums", Some(24)), ("drums", Some(25))]
    {
        song.tracks.push(track(true, program, &[0]));
        wanted.push(kind);
    }
    // The flute and the fiddle here play one note at a time, a section of flutes does not.
    song.tracks.extend([track(false, Some(73), &[0, 0]), track(false, Some(110), &[0, next, next]), track(false, Some(48), &[0, 0])]);
    wanted.extend(["subtractive", "subtractive", "strings"]);
    assert_eq!(kinds(&song), wanted);
}

#[test]
fn an_import_into_a_song_keeps_the_songs_time() {
    let mut bench = Bench::new();
    let quarter = QUARTER as u64;
    let answer = import(&mut bench, &file(&[(5 * quarter, quarter), (9 * quarter, quarter)]), None).unwrap();
    assert_eq!(answer["sections"], json!([]));
    assert_eq!(bench.model.map.meters.len(), 1);
    assert_eq!(bench.model.map.meters[0].numerator, 4);
    let name = answer["tracks"][0].as_str().unwrap().strip_prefix("track:").unwrap();
    // From the bar its first note is in, to the end of the bar of its last.
    assert_eq!(bench.clips(name).iter().map(|(start, length, _)| (*start, *length)).collect::<Vec<_>>(), [(4.0, 8.0)]);
    assert_eq!(played(&bench, name).iter().map(|note| note.0 / QUARTER).collect::<Vec<_>>(), [5, 9]);
    assert_eq!(bench.model.tracks.last().unwrap().kind, kition_music_kdm::TrackKind::Master);
    assert_eq!(bench.model.track(&id(name)).unwrap().instrument.as_ref().unwrap().kind, "electricPiano");
}

#[test]
fn an_import_that_does_not_fit_is_refused() {
    let mut bench = Bench::new();
    let quarter = QUARTER as u64;
    // Three quarters to a bar would leave the sections inside bars.
    let error = import(&mut bench, &file(&[(0, quarter)]), Some(true)).unwrap_err();
    assert!(error.contains("tempos: false"), "{error}");
    assert!(import(&mut bench, &file(&[]), None).unwrap_err().contains("no notes"));
    assert!(import(&mut bench, &file(&[(70_000 * quarter, quarter)]), None).unwrap_err().contains("65536"));
}

/// A flute and a fiddle play a line, also one with slurs, and not what sounds together, whether it is written
/// to start as one or a little apart, as it is played by hand. It is the time that says which it is.
#[test]
fn notes_that_sound_together_are_no_line() {
    /// Units a thousandth of a second has at 120 quarter notes a minute.
    const MS: u64 = QUARTER as u64 / 500;
    let track = |program: u8, notes: &[(u64, u64)]| MidiTrack {
        name: "Part".into(),
        program: Some(program),
        notes: notes.iter().map(|&(start, end)| MidiNote { start: start * MS, duration: (end - start) * MS, pitch: 72, velocity: 100 }).collect(),
        ..MidiTrack::default()
    };
    let song = |micros: u32, notes: &[(u64, u64)]| MidiSong {
        meters: vec![(0, 4, 4)],
        tempos: vec![(0, micros)],
        tracks: vec![track(73, notes), track(110, notes)],
        ..MidiSong::default()
    };
    let line = ["flute", "fiddle"];
    let chords = ["subtractive"; 2];
    for (kinds_of, notes) in [
        (line, &[(0, 500), (500, 1_000), (1_000, 1_500)][..]),
        // Slurred, by hand and by a program that makes each note a little longer.
        (line, &[(0, 540), (500, 1_080), (1_000, 1_500)]),
        // Quick, and short.
        (line, &[(0, 45), (50, 95), (100, 145)]),
        (chords, &[(0, 500), (0, 500)]),
        // Two keys that a hand puts down as one.
        (chords, &[(0, 500), (12, 500)]),
        (chords, &[(0, 25), (28, 60)]),
        // Two that start apart and sound on together, at once or under a line.
        (chords, &[(0, 800), (500, 1_000)]),
        (chords, &[(0, 2_000), (500, 510), (1_000, 1_500)]),
    ] {
        assert_eq!(kinds(&song(500_000, notes)), kinds_of, "{notes:?}");
    }
    // They sound together for a fifth of a second at this tempo, and for less than a tenth at 300.
    let notes = [(0, 700), (500, 1_000)];
    assert_eq!(kinds(&song(500_000, &notes)), chords);
    assert_eq!(kinds(&song(200_000, &notes)), line);
    // Where the song keeps its own tempo, the notes are at its times.
    let mut bench = empty();
    bench.run("song.setTempo", json!({ "tempos": [{ "start": 0, "bpm": 300 }] }));
    import(&mut bench, &song(500_000, &notes), Some(false)).unwrap();
    let own: Vec<&str> = bench.model.tracks.iter().filter_map(|track| Some(track.instrument.as_ref()?.kind.as_str())).collect();
    assert_eq!(own, line);
}

/// A drum track of a file: its notes stay at their pitches and times, on the kit it asks for or, where that has
/// no such drum, on the other one.
#[test]
fn a_drum_the_kit_has_none_for_goes_to_the_other_kit() {
    let notes = |pitches: &[u8]| -> Vec<MidiNote> {
        (0..).zip(pitches).map(|(at, &pitch)| MidiNote { start: at * QUARTER as u64, duration: 1_000, pitch, velocity: 100 }).collect()
    };
    let song = |name: &str, program: Option<u8>, pitches: &[u8]| {
        let track = MidiTrack { name: name.into(), drums: true, program, volume: Some(90), pan: Some(40), notes: notes(pitches) };
        MidiSong { tempos: vec![(0, 500_000)], meters: vec![(0, 4, 4)], tracks: vec![track], ..MidiSong::default() }
    };
    type Tracks = Vec<(String, String, Vec<(i64, u8)>)>;
    let tracks = |song: &MidiSong| -> Tracks {
        let mut bench = empty();
        let answer = import(&mut bench, song, None).unwrap();
        let own: Vec<_> = bench.model.tracks.iter().filter(|track| track.kind == kition_music_kdm::TrackKind::Instrument).collect();
        assert_eq!(answer["tracks"].as_array().unwrap().len(), own.len());
        assert!(own.iter().all(|track| (track.volume, track.pan) == (own[0].volume, own[0].pan)));
        own.iter()
            .map(|track| {
                let heard = play::played(&bench.model, track).unwrap().iter().map(|note| (note.start, note.pitch)).collect();
                (track.name.clone(), track.instrument.as_ref().unwrap().kind.clone(), heard)
            })
            .collect()
    };
    let track = |name: &str, kind: &str, notes: &[(i64, u8)]| {
        (name.to_owned(), kind.to_owned(), notes.iter().map(|&(at, pitch)| (at * QUARTER, pitch)).collect::<Vec<_>>())
    };
    // The kick, a clap, the snare, a conga; the second kick of the map, which only the synthesized kit has.
    assert_eq!(
        tracks(&song("Kit", None, &[36, 39, 38, 62, 35])),
        [track("Kit", "acousticDrums", &[(0, 36), (2, 38)]), track("Kit 2", "drums", &[(1, 39), (3, 62), (4, 35)])]
    );
    // Only the recorded kit has a shaker.
    assert_eq!(tracks(&song("", Some(24), &[36, 82])), [track("Drums", "drums", &[(0, 36)]), track("Drums 2", "acousticDrums", &[(1, 82)])]);
    // Nothing for the kit it asks for: one track. What neither kit has (a timbale) stays where it was.
    assert_eq!(tracks(&song("Congas", None, &[62, 63])), [track("Congas", "drums", &[(0, 62), (1, 63)])]);
    assert_eq!(tracks(&song("Kit", None, &[36, 65])), [track("Kit", "acousticDrums", &[(0, 36), (1, 65)])]);
    assert_eq!(tracks(&song("Kit", None, &[36, 42, 46])).len(), 1);
}

/// A player takes the messages of all tracks of a file together, by their times: what a channel is set to
/// holds for every track on it. Two drum kits and more tracks than channels keep their own sounds.
#[test]
fn every_track_of_a_file_keeps_its_sound_in_a_player() {
    let mut bench = empty();
    let mut wanted = Vec::new();
    let kinds: Vec<&str> =
        ["acousticDrums", "drums", "acousticDrums"].into_iter().chain((0..20).map(|at| ["piano", "bass", "flute"][at % 3])).collect();
    for (at, kind) in (0u8..).zip(kinds) {
        // A pitch of its own for each, and a place of its own from left to right.
        let pitch = 36 + at;
        let notes = json!([{ "start": 0, "duration": QUARTER, "pitch": pitch }]);
        let pattern = bench.run("pattern.add", json!({ "name": "Hit", "duration": BAR, "notes": notes }))["id"].clone();
        let pan = f64::from(at) / 23.0;
        let track = bench.run("track.add", json!({ "name": kind, "pan": pan, "instrument": { "kind": kind } }))["id"].clone();
        bench.run("clip.add", json!({ "track": track, "pattern": pattern, "start": 0, "duration": BAR }));
        let program =
            [("acousticDrums", 0), ("drums", 24), ("piano", 0), ("bass", 38), ("flute", 73)].iter().find(|(own, _)| *own == kind).unwrap().1;
        wanted.push((pitch, kind.to_lowercase().contains("drums"), program, (64.0 + pan * 63.0).round() as u8));
    }
    let mut heard = heard_in_a_player(&midi::export(&bench.model).unwrap().write());
    heard.sort_unstable();
    assert_eq!(heard, wanted);
}

/// The notes a player starts: the pitch, whether it is on the percussion channel, and the program and the pan
/// of the port and channel it is on, once the messages of all tracks are put in one line.
fn heard_in_a_player(file: &[u8]) -> Vec<(u8, bool, u8, u8)> {
    let mut messages = Vec::new();
    let mut at = 14;
    while at < file.len() {
        assert_eq!(&file[at..at + 4], b"MTrk");
        let end = at + 8 + u32::from_be_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8;
        let number = |at: &mut usize| {
            let mut value = 0u64;
            loop {
                value = value << 7 | u64::from(file[*at] & 0x7F);
                *at += 1;
                if file[*at - 1] < 0x80 {
                    return value;
                }
            }
        };
        let (mut now, mut port) = (0, 0);
        while at < end {
            now += number(&mut at);
            let status = file[at];
            if status == 0xFF {
                let kind = file[at + 1];
                at += 2;
                let long = number(&mut at) as usize;
                if kind == 0x21 {
                    port = file[at];
                }
                at += long;
                continue;
            }
            let long = if matches!(status >> 4, 0xC | 0xD) { 2 } else { 3 };
            messages.push((now, port, file[at..at + long].to_vec()));
            at += long;
        }
    }
    messages.sort_by_key(|(now, ..)| *now);
    let mut channels = std::collections::HashMap::<(u8, u8), (u8, u8)>::new();
    let mut heard = Vec::new();
    for (_, port, message) in messages {
        let channel = message[0] & 0x0F;
        let set = channels.entry((port, channel)).or_insert((0, 64));
        match (message[0] >> 4, message[1]) {
            (0xC, program) => set.0 = program,
            (0xB, 10) => set.1 = message[2],
            (0x9, pitch) => heard.push((pitch, channel == 9, set.0, set.1)),
            _ => {}
        }
    }
    heard
}
