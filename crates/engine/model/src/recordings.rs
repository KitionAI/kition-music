//! Recordings: the audio files that the clips of audio tracks and the samplers play.

use kition_kit::kdm::ObjectId;
use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::music_map::Timing;
use kition_kit::kdm::tick::{TICKS_PER_SECOND, Tick};
use kition_kit::session::KitError;
use kition_music_kdm::validate::{MAX_RECORDING, SAMPLER};
use kition_music_kdm::{MAX_BEATS, Recording, SongModel, Track, root_id, types};
use serde_json::{Value, json};

use crate::params::{Params, Result, invalid, missing, typed};
use crate::timeline::clock;
use crate::{Edit, play};

pub use kition_music_kdm::file::{MAX_FILE, MAX_FILES};

pub const MAX_RECORDINGS: usize = 1_000;
/// How long all recordings of a song are together, in ticks: an hour. What plays them holds them all, at the
/// rate of the song: 172,800,000 frames at 48 kHz, the most a song has, of the 259,200,000 that a player holds.
pub const MAX_RECORDED: i64 = 2 * MAX_RECORDING;

pub(crate) fn recording<'a>(edit: &Edit<'a, '_>, id: &ObjectId) -> Result<&'a Recording> {
    edit.model.recording(id).ok_or_else(|| missing(types::RECORDING, id))
}

/// How long the recordings `model` has are together, in ticks.
pub fn recorded(model: &SongModel) -> i64 {
    model.recordings.iter().map(|held| held.duration.ticks()).sum()
}

/// `1:30`, or `0.25 seconds` for less than one.
pub fn shown(ticks: i64) -> String {
    let second = TICKS_PER_SECOND;
    if ticks < second {
        format!("{:.2} seconds", ticks as f64 / second as f64)
    } else {
        format!("{}:{:02}", ticks / second / 60, ticks / second % 60)
    }
}

/// Whether a file that sounds for `duration` is one a song takes: a refusal that says how long it is.
pub fn check_length(duration: i64) -> Result<()> {
    if duration < 1 {
        return Err(invalid("the audio file is empty: it holds no sound"));
    }
    if duration > MAX_RECORDING {
        return Err(invalid(format!("the audio file is {} long: a recording is at most 30 minutes; cut it into shorter files", shown(duration))));
    }
    Ok(())
}

/// The refusal of a file that is longer than what recordings of `held` leave of an hour.
pub fn no_room(held: i64) -> KitError {
    invalid(format!(
        "the song's recordings are {} long together with the files about to be added, and an hour is the most: this one is longer than what is left; delete a recording no clip plays, or add a shorter file",
        shown(held)
    ))
}

/// Whether the audio files of a song may have `size` bytes together. When `deleted` of them are not 0,
/// they are those of deleted recordings, which are held for an undo, and there is room without them.
pub fn check_sizes(size: u64, deleted: u64) -> Result<()> {
    if size <= MAX_FILES {
        return Ok(());
    }
    let most = "the song's audio files would be larger than 1 GB together";
    if deleted == 0 {
        return Err(invalid(format!("{most}: save them as FLAC, or delete a recording no clip plays")));
    }
    Err(invalid(format!(
        "{most} with {} MB of deleted recordings, which are held for an undo: save the song and open it again, which lets go of them",
        deleted.div_ceil(1 << 20)
    )))
}

/// Whether a file of `size` bytes is one that is added to a song, where `most` is the most: [`MAX_FILE`].
pub fn check_size(size: u64, most: u64) -> Result<()> {
    if size > most {
        return Err(invalid(format!("the audio file is larger than {} MB: save it as FLAC, or cut it into shorter files", most >> 20)));
    }
    Ok(())
}

/// `recording.add` of the audio file `asset`, which was read and sounds for `duration`. A file the song
/// has already is not added again: its recording is answered.
pub fn add(edit: &mut Edit<'_, '_>, given: Params<'_>, asset: &AssetRef, duration: i64) -> Result<Value> {
    let name = given.title("name")?;
    let answer = |id: &ObjectId, duration: i64, added: bool| json!({ "id": typed(types::RECORDING, id), "duration": duration, "added": added });
    if let Some(held) = edit.model.recordings.iter().find(|held| held.asset.asset == asset.asset) {
        return Ok(answer(&held.id, held.duration.ticks(), false));
    }
    check_length(duration)?;
    if edit.model.recordings.len() >= MAX_RECORDINGS {
        return Err(invalid(format!("the song has {MAX_RECORDINGS} recordings, the most there can be")));
    }
    let held = recorded(edit.model);
    if held + duration > MAX_RECORDED {
        return Err(invalid(format!(
            "the song's recordings are {} long together and would be {}: an hour is the most; delete one no clip plays, or add a shorter file",
            shown(held),
            shown(held + duration)
        )));
    }
    let sizes = edit.model.recordings.iter().map(|held| &held.asset).chain([asset]).filter_map(|asset| asset.size);
    check_sizes(sizes.fold(0, u64::saturating_add), 0)?;
    let id = edit.add(&root_id(), "recordings", types::RECORDING, json!({ "name": name, "asset": asset, "duration": duration }), None)?;
    Ok(answer(&id, duration, true))
}

pub fn rename(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let recording = recording(edit, &given.id("id")?)?;
    edit.put(&recording.id, "name", json!(given.title("name")?))?;
    Ok(json!({}))
}

/// The recording an instrument of the kind `kind` is given: a sampler has one, the others none.
pub(crate) fn of_instrument(edit: &Edit<'_, '_>, given: Params<'_>, kind: &str) -> Result<Option<ObjectId>> {
    match (kind == SAMPLER, given.opt_id("recording")?) {
        (true, Some(id)) => Ok(Some(recording(edit, &id)?.id.clone())),
        (true, None) => Err(given.wrong("recording", "is required for a sampler: the recording it plays, which recording.add adds")),
        (false, Some(_)) => Err(given.wrong("recording", format!("is for a sampler: the {kind} makes its own sound"))),
        (false, None) => Ok(None),
    }
}

/// From where in the song to where a recording sounds that a clip starts at `start` with `source_in`
/// of it passed over: the first beat unit at which it is over. It plays at its own speed, so how many
/// beats it takes follows from the tempos, whose `timing` is worked out once for all that are asked for.
pub fn end_of(timing: &Timing, start: i64, source_in: i64, duration: Tick) -> Result<i64> {
    let too_long = || invalid("the recording would end after 9.8 hours, the most there is a time for");
    let over = clock(timing, start - source_in).ok_or_else(too_long)? + duration.ticks();
    let over = Tick::new(over).map_err(|_| too_long())?;
    let last = timing.beat_at(over);
    let whole = timing.tick_at(last).map_err(|_| too_long())? >= over;
    Ok((last.units() + i64::from(!whole)).min(MAX_BEATS))
}

/// The recordings that are heard: of the tracks that are, or are in what they send, and that have a clip
/// that is not muted. Without the file of one of them the song cannot be heard as it is.
pub fn heard_of(model: &SongModel) -> impl Iterator<Item = &Recording> {
    let heard = play::heard(model);
    let plays = move |track: &&Track| {
        let is_heard = heard.get(&track.id) == Some(&true) || play::sent(model, track);
        is_heard && track.clips.iter().any(|clip| !clip.muted)
    };
    model.tracks.iter().filter(plays).flat_map(|track| played_by(model, track))
}

/// The recordings a track plays, in no order: its sampler's, or those of its clips that are not muted.
/// What the score of the song names of the track.
pub fn played_by<'a>(model: &'a SongModel, track: &'a Track) -> impl Iterator<Item = &'a Recording> {
    let clips = track.clips.iter().filter(|clip| !clip.muted).filter_map(|clip| clip.recording.as_ref());
    let sampler = track.instrument.as_ref().and_then(|instrument| instrument.recording.as_ref());
    clips.chain(sampler).filter_map(|id| model.recording(id))
}

/// The clips and the samplers that play a recording, as ids: clips first.
pub fn users(model: &SongModel, id: &ObjectId) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let clips = model.tracks.iter().flat_map(|track| &track.clips).filter(|clip| clip.recording.as_ref() == Some(id));
    let samplers = model.tracks.iter().filter(|track| track.instrument.as_ref().is_some_and(|instrument| instrument.recording.as_ref() == Some(id)));
    (clips.map(|clip| clip.id.clone()).collect(), samplers.map(|track| track.id.clone()).collect())
}
