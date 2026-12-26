//! What a picture shows, read from its pixels.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kition_kit::kdm::{ActorId, ObjectId, Origin};
use kition_music_kdm::{BEATS_PER_QUARTER, SongModel, create_kdm_state};
use kition_music_picture::{HEAD, MAX_SIDE, Picture, arrangement, roll, roll_at, view, view_at};
use serde_json::{Value, json};

const BAR: i64 = 4 * BEATS_PER_QUARTER;

/// Two tracks: the first plays bars 1 and 2, the second bar 4; a section over bars 1 to 4.
fn song() -> SongModel {
    let mut state = create_kdm_state("Test", ActorId::random(), &Origin::system("create")).unwrap();
    let mut run = |command: &str, params: Value| -> Value {
        let model = SongModel::read(&state).unwrap();
        state
            .transact(&Origin::person("person:test"), |tx| {
                kition_music_model::run(&model, tx, command, &params).map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
            })
            .unwrap()
    };
    let pattern = run(
        "pattern.add",
        json!({ "name": "Riff", "duration": BAR, "notes": [
        { "start": 0, "duration": BAR / 4, "pitch": 60 }, { "start": BAR / 2, "duration": BAR / 4, "pitch": 72 }
    ] }),
    )["id"]
        .clone();
    for (name, color, start, length) in [("One", "#FF0000", 0, 2), ("Two", "#0000FF", 3, 1)] {
        let track = run("track.add", json!({ "name": name, "color": { "rgb": color }, "instrument": { "kind": "bass" } }))["id"].clone();
        run("clip.add", json!({ "track": track, "pattern": pattern, "start": start * BAR, "duration": length * BAR }));
    }
    run("section.add", json!({ "name": "All", "start": 0, "duration": 4 * BAR }));
    SongModel::read(&state).unwrap()
}

/// How many pixels of `color` are in the box.
fn count(picture: &Picture, color: [u8; 3], x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> usize {
    y.flat_map(|y| x.clone().map(move |x| ((y * picture.width + x) * 4) as usize)).filter(|at| picture.rgba[*at..*at + 3] == color).count()
}

#[test]
fn the_arrangement_shows_each_clip_in_its_row_and_place() {
    let model = song();
    let drawn = arrangement(&model);
    let picture = &drawn.picture;
    assert_eq!((drawn.start, drawn.duration, drawn.tracks.len()), (0, 4 * BAR, 2));
    let (bar, head, row) = (picture.width / 4, HEAD as u32, (picture.height - HEAD as u32) / 2);
    let red = |x: std::ops::Range<u32>, y| count(picture, [255, 0, 0], x, y);
    assert!(red(0..2 * bar, head..head + row) > 0);
    assert_eq!(red(2 * bar..4 * bar, head..head + 2 * row), 0);
    assert_eq!(red(0..4 * bar, head + row..head + 2 * row), 0);
    let blue = |x: std::ops::Range<u32>| count(picture, [0, 0, 255], x, head + row..head + 2 * row);
    assert_eq!(blue(0..3 * bar), 0);
    assert!(blue(3 * bar..4 * bar) > 0);
    // The higher note is above the lower.
    let top = |x: std::ops::Range<u32>| (head + 5..head + row).find(|y| red(x.clone(), *y..*y + 1) > 0).unwrap();
    assert!(top(bar / 2 + 2..bar * 3 / 4 - 2) < top(2..bar / 4 - 2));
}

#[test]
fn a_view_shows_its_stretch_and_its_track() {
    let model = song();
    let last = view(&model, 3 * BAR, 4 * BAR, None);
    assert_eq!(count(&last.picture, [255, 0, 0], 0..last.picture.width, 0..last.picture.height), 0);
    assert!(count(&last.picture, [0, 0, 255], 0..last.picture.width, 0..last.picture.height) > 0);
    let one: &ObjectId = &model.tracks[0].id;
    let only = view(&model, 0, 4 * BAR, Some(one));
    assert_eq!(only.tracks, std::slice::from_ref(one));
    assert_eq!(count(&only.picture, [0, 0, 255], 0..only.picture.width, 0..only.picture.height), 0);
}

#[test]
fn a_png_holds_the_picture_at_the_size_asked_for() {
    let model = song();
    for picture in [arrangement(&model).picture, roll(&model, &model.patterns()[0])] {
        for most in [100, u32::MAX] {
            let (png, width, height) = picture.png(most).unwrap();
            let info = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
            assert_eq!((info.info().width, info.info().height), (width, height));
            assert_eq!(width.max(height), most.min(picture.width.max(picture.height)));
        }
    }
}

/// Twice as fine is drawn, not enlarged: some edges lie between two pixels of the picture's own size.
#[test]
fn a_finer_picture_shows_the_same_with_finer_edges() {
    let model = song();
    // A stretch whose bars do not fall on whole pixels.
    let (from, to) = (BAR / 3, 3 * BAR + BAR / 7);
    let pattern = &model.patterns()[0];
    let own = [view(&model, from, to, None).picture, roll(&model, pattern)];
    let side = |picture: &Picture| 2 * picture.width.max(picture.height);
    let finer = [view_at(&model, from, to, None, side(&own[0])).picture, roll_at(&model, pattern, side(&own[1]))];
    for (own, finer) in own.iter().zip(&finer) {
        assert_eq!((finer.width, finer.height), (2 * own.width, 2 * own.height));
        let at = |picture: &Picture, x: u32, y: u32| -> [u8; 4] {
            let at = ((y * picture.width + x) * 4) as usize;
            picture.rgba[at..at + 4].try_into().unwrap()
        };
        let pixels = || (0..own.height).flat_map(|y| (0..own.width).map(move |x| (x, y)));
        let same = pixels().filter(|(x, y)| at(own, *x, *y) == at(finer, 2 * x, 2 * y)).count();
        assert!(same as f64 > 0.9 * f64::from(own.width * own.height), "{same} of {} pixels are the same", own.width * own.height);
    }
    let [stretch, _] = &finer;
    let between = |y: u32| {
        (0..stretch.width / 2).any(|x| {
            stretch.rgba[((y * stretch.width + 2 * x) * 4) as usize..][..4] != stretch.rgba[((y * stretch.width + 2 * x + 1) * 4) as usize..][..4]
        })
    };
    assert!((0..stretch.height).any(between), "every edge lies on a pixel of the picture's own size: it was enlarged");
    // Smaller than its own size it is not drawn, and never larger than the largest picture.
    assert_eq!(view_at(&model, from, to, None, 10).picture, own[0]);
    assert_eq!(i64::from(view_at(&model, 0, 200 * BAR, None, u32::MAX).picture.width), MAX_SIDE);
}

/// A song as long and as wide as one may be is drawn within the largest picture.
#[test]
fn the_largest_song_has_a_picture() {
    let mut model = SongModel::default();
    assert_eq!(arrangement(&model).tracks.len(), 0);
    model = song();
    let drawn = view(&model, 0, kition_music_kdm::MAX_BEATS, None);
    assert_eq!(i64::from(drawn.picture.width), MAX_SIDE);
}

/// A track of recordings has a row; in its clip is a bar for as long as the recording sounds.
#[test]
fn a_recording_is_drawn_for_as_long_as_it_sounds() {
    use kition_kit::kdm::asset::AssetRef;
    let mut state = create_kdm_state("Test", ActorId::random(), &Origin::system("create")).unwrap();
    let mut run = |command: &str, params: Value| -> Value {
        let model = SongModel::read(&state).unwrap();
        state
            .transact(&Origin::person("person:test"), |tx| {
                let done = if command == "recording.add" {
                    // Two bars at 120 beats a minute are four seconds.
                    let edit = &mut kition_music_model::Edit { model: &model, tx };
                    let given = kition_music_model::params::Params::new(&params).unwrap();
                    kition_music_model::recordings::add(edit, given, &AssetRef::of_bytes(b"sound", "audio/wav"), 4 * 254_016_000_000)
                } else {
                    kition_music_model::run(&model, tx, command, &params)
                };
                done.map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
            })
            .unwrap()
    };
    let recording = run("recording.add", json!({ "name": "Voice" }))["id"].clone();
    let track = run("track.add", json!({ "kind": "audio", "name": "Voice", "color": { "rgb": "#FF0000" } }))["id"].clone();
    run("clip.add", json!({ "track": track, "recording": recording, "start": 0, "duration": 4 * BAR }));
    let drawn = arrangement(&SongModel::read(&state).unwrap());
    let picture = &drawn.picture;
    assert_eq!(drawn.tracks.len(), 1);
    let (bar, head, middle) = (picture.width / 4, HEAD as u32, (HEAD as u32 + picture.height) / 2);
    let red = |x: std::ops::Range<u32>| count(picture, [255, 0, 0], x, middle..middle + 1);
    assert!(head < middle);
    assert_eq!((red(2..2 * bar - 2), red(2 * bar + 2..4 * bar)), (2 * bar as usize - 4, 0));
}
