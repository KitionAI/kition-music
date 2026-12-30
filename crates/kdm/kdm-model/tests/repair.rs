//! Every rule of `validate`: a song that breaks it is repaired, once, into what the rule says.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_kit::kdm::{ActorId, KdmState, Origin};
use kition_music_kdm::{Song, SongModel, root_id};
use serde_json::json;

fn read(state: &KdmState) -> SongModel {
    SongModel::read(state).unwrap()
}

fn tracks(song: &Song) -> Vec<(&str, &str)> {
    song.tracks.iter().map(|track| (track.id.as_str(), track.kind.word())).collect()
}

fn clips(model: &SongModel, track: &str) -> Vec<(String, i64, i64)> {
    let track = model.track(&id(track)).unwrap();
    track.clips.iter().map(|clip| (clip.id.as_str().to_owned(), clip.start.units(), clip.duration.units())).collect()
}

/// `broken` with one more change, repaired.
fn after(change: impl FnOnce(&mut kition_kit::kdm::Tx<'_>)) -> KdmState {
    let mut state = song();
    write(&mut state, change);
    repaired(state)
}

#[test]
fn a_healthy_song_is_left_alone() {
    let mut state = song();
    let before = state.version();
    assert!(!kition_music_kdm::file::repair_once(&mut state).unwrap());
    assert_eq!(state.version(), before);
}

#[test]
fn v1_an_entry_without_its_object_or_listed_twice_goes() {
    let state = after(|tx| tx.delete(&id("n1")).unwrap());
    assert_eq!(state.list(&id("riff"), "notes").unwrap(), [id("n0"), id("n2")]);
}

#[test]
fn v2_what_nothing_holds_is_deleted_with_all_it_held() {
    let state = after(|tx| {
        tx.list_remove(&root_id(), "tracks", 0).unwrap();
    });
    for gone in ["lead", "lead-sound", "echo", "swell", "to-room", "c1", "c2"] {
        assert!(!state.exists(&id(gone)), "{gone}");
    }
    assert!(state.exists(&id("riff")) && state.exists(&id("c3")));
}

#[test]
fn v3_a_song_without_a_master_gets_one() {
    let state = after(|tx| {
        tx.list_remove(&root_id(), "tracks", 3).unwrap();
        tx.delete(&id("master")).unwrap();
    });
    assert_eq!(tracks(&read(&state)), [("lead", "instrument"), ("bass", "instrument"), ("room", "submix"), ("master", "master")]);
}

#[test]
fn v3_and_v4_of_several_masters_the_first_by_id_stays_and_is_last() {
    let state = after(|tx| add(tx, "song", "tracks", "Track", "zz-second", track("master")));
    assert_eq!(
        tracks(&read(&state)),
        [("lead", "instrument"), ("bass", "instrument"), ("room", "submix"), ("zz-second", "submix"), ("master", "master")]
    );
}

#[test]
fn v5_a_master_goes_nowhere_and_strips_without_an_instrument_play_no_clips() {
    let state = after(|tx| {
        tx.set(&id("master"), "output", json!("room")).unwrap();
        add(tx, "master", "sends", "Send", "back", json!({ "submix": "room", "level": 0 }));
        add(tx, "room", "clips", "Clip", "stray", clip(0, BAR, "riff"));
    });
    let model = read(&state);
    let master = model.master().unwrap();
    assert!(master.output.is_none() && master.sends.is_empty());
    assert!(!state.exists(&id("back")) && !state.exists(&id("stray")));
}

#[test]
fn v6_an_instrument_track_has_an_instrument() {
    let state = after(|tx| {
        tx.set(&id("lead"), "instrument", json!(null)).unwrap();
    });
    let model = read(&state);
    assert_eq!(model.track(&id("lead")).unwrap().instrument.as_ref().unwrap().kind, "subtractive");
    assert!(!state.exists(&id("lead-sound")));
}

#[test]
fn v7_only_a_submix_is_played_into() {
    let state = after(|tx| {
        tx.set(&id("bass"), "output", json!("lead")).unwrap();
        tx.set(&id("to-room"), "submix", json!("master")).unwrap();
    });
    let model = read(&state);
    assert!(model.track(&id("bass")).unwrap().output.is_none());
    assert!(model.track(&id("lead")).unwrap().sends.is_empty());
}

#[test]
fn v7_a_way_to_a_track_there_is_not_is_kept_for_the_checks() {
    let mut state = song();
    write(&mut state, |tx| {
        tx.list_remove(&root_id(), "tracks", 2).unwrap();
        tx.delete(&id("room")).unwrap();
    });
    assert!(!kition_music_kdm::file::repair_once(&mut state).unwrap());
    let model = read(&state);
    assert_eq!(model.track(&id("bass")).unwrap().output, Some(id("room")));
    assert_eq!(model.track(&id("lead")).unwrap().sends[0].submix, Some(id("room")));
}

#[test]
fn v8_a_circle_of_outputs_is_opened_at_the_first_id() {
    let state = after(|tx| {
        let circle = [("a", "b"), ("b", "d"), ("d", "a")];
        for (name, _) in circle {
            tx.create_with_id("Track", &id(name), kition_music_kdm::fields(track("submix"))).unwrap();
            tx.list_insert(&root_id(), "tracks", 0, &id(name)).unwrap();
        }
        for (name, to) in circle {
            tx.set(&id(name), "output", json!(to)).unwrap();
        }
    });
    let model = read(&state);
    let output = |name: &str| model.track(&id(name)).unwrap().output.clone();
    assert_eq!([output("a"), output("b"), output("d")], [None, Some(id("d")), Some(id("a"))]);
}

#[test]
fn v8_a_circle_through_sends_alone_loses_a_send() {
    let state = after(|tx| {
        tx.create_with_id("Track", &id("a"), kition_music_kdm::fields(track("submix"))).unwrap();
        tx.list_insert(&root_id(), "tracks", 0, &id("a")).unwrap();
        add(tx, "a", "sends", "Send", "there", json!({ "submix": "room", "level": 0 }));
        add(tx, "room", "sends", "Send", "back", json!({ "submix": "a", "level": 0 }));
    });
    assert!(!state.exists(&id("there")) && state.exists(&id("back")));
}

#[test]
fn v9_tempos_and_meters_are_put_in_order() {
    let state = after(|tx| {
        let map = json!({
            "tempos": [{ "start": BAR, "bpm": 1000 }, { "start": 0, "bpm": 90, "ramp": true }],
            "meters": [{ "start": 0, "numerator": 4, "denominator": 4 }, { "start": BAR + 1, "numerator": 3, "denominator": 4 }],
        });
        tx.set(&root_id(), "map", map).unwrap();
    });
    let map = state.get(&root_id(), "map").unwrap();
    assert_eq!(map["tempos"], json!([{ "start": 0, "bpm": 90, "ramp": true }, { "start": BAR, "bpm": 400 }]));
    assert_eq!(map["meters"], json!([{ "start": 0, "numerator": 4, "denominator": 4 }]));
}

#[test]
fn v9_a_map_that_says_nothing_is_120_in_four() {
    let state = after(|tx| {
        tx.set(&root_id(), "map", json!({ "tempos": "fast" })).unwrap();
    });
    assert_eq!(read(&state).map, kition_music_kdm::MusicMap::default());
}

#[test]
fn v10_sections_lie_on_bar_lines() {
    let state = after(|tx| {
        tx.set(&id("intro"), "duration", json!(BAR + 1)).unwrap();
        tx.set(&id("main"), "start", json!(2 * BAR + 100)).unwrap();
        tx.set(&id("main"), "phrase", json!(BAR + 7)).unwrap();
    });
    let model = read(&state);
    let main = model.section(&id("main")).unwrap();
    assert_eq!(model.section(&id("intro")).unwrap().duration.units(), BAR);
    assert_eq!((main.start.units(), main.duration.units(), main.phrase.unwrap().units()), (2 * BAR, 4 * BAR, BAR));
}

#[test]
fn v10_a_section_is_made_of_whole_phrases() {
    let phrase = |state: &KdmState| read(state).section(&id("main")).unwrap().phrase.map(kition_music_kdm::Beat::units);
    // Four bars are no phrases of three: two and four are as near.
    let state = after(|tx| tx.set(&id("main"), "phrase", json!(3 * BAR)).unwrap());
    assert_eq!(phrase(&state), Some(2 * BAR));
    // Of what is left of it when another begins inside it.
    let state = after(|tx| {
        tx.set(&id("main"), "phrase", json!(4 * BAR)).unwrap();
        add(tx, "song", "sections", "Section", "end", json!({ "name": "End", "start": 5 * BAR, "duration": BAR, "fit": "fixed" }));
    });
    assert_eq!((read(&state).section(&id("main")).unwrap().duration.units(), phrase(&state)), (3 * BAR, Some(3 * BAR)));
    // Two bars of four and three of three are one phrase at most.
    let quarter = BAR / 4;
    let under = |own: i64, meters: &[(i64, i64)]| {
        let meters: Vec<_> = meters.iter().map(|(start, beats)| json!({ "start": start * quarter, "numerator": beats, "denominator": 4 })).collect();
        after(|tx| {
            tx.set(&root_id(), "map", json!({ "tempos": [{ "start": 0, "bpm": 120 }], "meters": meters })).unwrap();
            tx.set(&id("main"), "phrase", json!(own * quarter)).unwrap();
        })
    };
    let state = under(4, &[(0, 4), (16, 3)]);
    assert_eq!((read(&state).section(&id("main")).unwrap().duration.units(), phrase(&state)), (17 * quarter, Some(17 * quarter)));
    // From quarter 8 to 24. Its phrases end on bar lines when the bars before them are of other lengths too, and what
    // is a whole number of the first bar may end inside another.
    assert_eq!(phrase(&under(7, &[(0, 4), (8, 3), (11, 5), (16, 4)])), Some(8 * quarter));
    assert_eq!(phrase(&under(8, &[(0, 4), (12, 3)])), Some(16 * quarter));
}

#[test]
fn v11_what_overlaps_ends_where_the_next_starts() {
    let state = after(|tx| {
        tx.set(&id("c2"), "start", json!(BAR)).unwrap();
        add(tx, "bass", "clips", "Clip", "c4", clip(0, BAR, "riff"));
        tx.set(&id("main"), "start", json!(BAR)).unwrap();
    });
    let model = read(&state);
    assert_eq!(clips(&model, "lead"), [("c1".into(), 0, BAR), ("c2".into(), BAR, BAR)]);
    assert_eq!(clips(&model, "bass"), [("c3".into(), 0, 6 * BAR)]);
    assert_eq!(model.section(&id("intro")).unwrap().duration.units(), BAR);
}

#[test]
fn v12_numbers_come_back_into_range() {
    // The KDM refuses a number out of a field's limits; a rate between the two, and softer than the
    // softest note, are within them.
    let state = after(|tx| {
        tx.set(&root_id(), "sampleRate", json!(46_000)).unwrap();
        tx.set(&id("n0"), "velocity", json!(0)).unwrap();
    });
    assert_eq!(read(&state).sample_rate, 48_000);
    assert!(read(&state).pattern(&id("riff")).unwrap().notes[0].velocity > 0.0);
}

#[test]
fn v13_one_automation_a_parameter_with_its_keys_in_order() {
    let state = after(|tx| {
        add(
            tx,
            "echo",
            "automations",
            "Automation",
            "a-second",
            json!({ "param": "mix", "keys": [{ "time": BAR, "value": 1 }, { "time": 0, "value": 0 }, { "time": 0, "value": 0.5 }] }),
        );
    });
    let model = read(&state);
    let automations = &model.track(&id("lead")).unwrap().effects[0].automations;
    assert_eq!(automations.len(), 1);
    assert_eq!(automations[0].id, id("a-second"));
    assert_eq!(automations[0].keys.iter().map(|key| (key.time.units(), key.value)).collect::<Vec<_>>(), [(0, 0.5), (BAR, 1.0)]);
}

/// `recorded` with one more change, repaired.
fn recorded_after(change: impl FnOnce(&mut kition_kit::kdm::Tx<'_>)) -> KdmState {
    let mut state = recorded(b"sound");
    write(&mut state, change);
    repaired(state)
}

#[test]
fn a_song_with_recordings_is_left_alone() {
    let mut state = recorded(b"sound");
    write(&mut state, |tx| {
        tx.set(&id("lead-sound"), "kind", json!("sampler")).unwrap();
        tx.set(&id("lead-sound"), "recording", json!("take")).unwrap();
    });
    assert!(!kition_music_kdm::file::repair_once(&mut state).unwrap());
    let model = read(&state);
    let own = model.recording(&id("take")).unwrap();
    assert_eq!((own.name.as_str(), own.duration.ticks(), own.asset.size), ("Take 1", SECOND, Some(5)));
    assert_eq!(model.track(&id("voice")).unwrap().clips[0].recording, Some(id("take")));
    assert_eq!(model.track(&id("lead")).unwrap().instrument.as_ref().unwrap().recording, Some(id("take")));
}

#[test]
fn v1_and_v2_hold_for_recordings() {
    let state = recorded_after(|tx| tx.list_remove(&root_id(), "recordings", 0).unwrap());
    assert!(!state.exists(&id("take")), "nothing holds it");
    // Its clip stays for the checks to report, so an undo of the deletion brings all back.
    assert_eq!(clips(&read(&state), "voice"), [("sung".into(), 0, BAR)]);
}

#[test]
fn v5_an_audio_track_has_no_instrument() {
    let state = recorded_after(|tx| {
        tx.create_with_id("Instrument", &id("voice-sound"), kition_music_kdm::fields(json!({ "kind": "bass" }))).unwrap();
        tx.set(&id("voice"), "instrument", json!("voice-sound")).unwrap();
    });
    assert!(read(&state).track(&id("voice")).unwrap().instrument.is_none() && !state.exists(&id("voice-sound")));
}

#[test]
fn v14_a_clip_names_what_its_track_plays() {
    let state = recorded_after(|tx| {
        tx.set(&id("sung"), "pattern", json!("riff")).unwrap();
        tx.set(&id("c1"), "recording", json!("take")).unwrap();
        // One moved between tracks of two kinds, by two people at once.
        add(tx, "voice", "clips", "Clip", "stray", clip(2 * BAR, BAR, "riff"));
    });
    let model = read(&state);
    assert_eq!(clips(&model, "voice"), [("sung".into(), 0, BAR)]);
    let own = |track: &str| model.track(&id(track)).unwrap().clips[0].clone();
    assert_eq!((own("voice").pattern, own("voice").recording), (None, Some(id("take"))));
    assert_eq!((own("lead").pattern, own("lead").recording), (Some(id("riff")), None));
    assert!(!state.exists(&id("stray")));
}

#[test]
fn v15_only_a_sampler_plays_a_recording() {
    let state = recorded_after(|tx| tx.set(&id("lead-sound"), "recording", json!("take")).unwrap());
    assert!(read(&state).track(&id("lead")).unwrap().instrument.as_ref().unwrap().recording.is_none());
}

/// A draft and the person's own edits, each fine alone, break rules together; whoever repairs the
/// result writes the same.
#[test]
fn whoever_repairs_a_song_repairs_it_alike() {
    let mut state = song();
    let since = state.version();
    let mut draft = state.fork(ActorId::random()).unwrap();
    write(&mut draft, |tx| {
        tx.set(&id("c2"), "start", json!(BAR)).unwrap();
        add(tx, "song", "tracks", "Track", "other", track("submix"));
        tx.set(&id("other"), "output", json!("room")).unwrap();
    });
    write(&mut state, |tx| {
        add(tx, "lead", "clips", "Clip", "c9", clip(BAR + QUARTER, BAR, "riff"));
        tx.set(&id("c1"), "duration", json!(BAR)).unwrap();
    });
    state.merge_changes(&draft.export_changes(&since).unwrap(), &Origin::person("person:test")).unwrap();
    let mut other = state.fork(ActorId::random()).unwrap();
    for state in [&mut state, &mut other] {
        assert!(kition_music_kdm::file::repair_once(state).unwrap());
    }
    assert_eq!(state.state_json().unwrap(), other.state_json().unwrap());
    let model = read(&state);
    assert_eq!(clips(&model, "lead"), [("c1".into(), 0, BAR), ("c2".into(), BAR, QUARTER), ("c9".into(), BAR + QUARTER, BAR)]);
    assert_eq!(model.tracks.last().unwrap().id, id("master"));
}
