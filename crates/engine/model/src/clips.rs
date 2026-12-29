//! Clips: which pattern or which recording plays when.

use std::collections::{BTreeSet, HashMap, HashSet};

use kition_kit::kdm::ObjectId;
use kition_music_kdm::{Clip, MAX_BEATS, Pattern, Track, TrackKind, root_id, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::counts::Counts;
use crate::notes::{check_total, pattern};
use crate::params::{Params, Result, invalid, missing, not_found, typed};
use crate::recordings::{end_of, recording};
use crate::song::quarters;
use crate::timeline::{copy_clip, source_in_at, timing_for};
use crate::tracks::{DB, track};

pub const MAX_CLIPS: usize = 20_000;

fn clip<'a>(edit: &Edit<'a, '_>, id: &ObjectId) -> Result<(&'a Track, &'a Clip)> {
    let found = edit.model.tracks.iter().find_map(|track| Some((track, track.clips.iter().find(|clip| clip.id == *id)?)));
    found.ok_or_else(|| missing(types::CLIP, id))
}

/// Whether a track has room from `start` to `end`, the clips `own` left out.
pub(crate) fn check_room(track: &Track, own: &[&ObjectId], start: i64, end: i64) -> Result<()> {
    check_ends(track, end)?;
    check_free(track, &|id| own.contains(&id), start, end)
}

/// Whether a clip on a track may end at `end`, whatever else is on it.
fn check_ends(track: &Track, end: i64) -> Result<()> {
    if !track.kind.has_clips() {
        return Err(invalid(format!(
            "the track {:?} is of kind {}: only tracks of kind instrument or audio play clips",
            track.name,
            track.kind.word()
        )));
    }
    if end > MAX_BEATS {
        return Err(invalid("the clip would end after 65536 quarter notes, the most a song has"));
    }
    Ok(())
}

/// Whether nothing but the clips `own` tells of is on a track from `start` to `end`.
fn check_free(track: &Track, own: &dyn Fn(&ObjectId) -> bool, start: i64, end: i64) -> Result<()> {
    let over = track.clips.iter().filter(|clip| !own(&clip.id)).find(|clip| {
        let (from, to) = (clip.start.units(), clip.start.units() + clip.duration.units());
        start < to && from < end
    });
    match over {
        Some(clip) => Err(invalid(format!(
            "it would lie over the clip {} of {:?}, which plays from {} to {}: clips of one track do not overlap",
            typed(types::CLIP, &clip.id).as_str().unwrap_or_default(),
            track.name,
            quarters(clip.start.units()),
            quarters(clip.start.units() + clip.duration.units())
        ))),
        None => Ok(()),
    }
}

/// What a clip on a track plays: a pattern on an instrument track, a recording on an audio track. A
/// refusal names the other.
fn check_played(track: &Track, recorded: bool) -> Result<()> {
    match (track.kind, recorded) {
        (TrackKind::Audio, false) => {
            Err(invalid(format!("the track {:?} is of kind audio, which plays recordings: a pattern goes on a track of kind instrument", track.name)))
        }
        (TrackKind::Instrument, true) => Err(invalid(format!(
            "the track {:?} is of kind instrument, which plays patterns: a recording goes on a track of kind audio, or into a sampler",
            track.name
        ))),
        _ => Ok(()),
    }
}

/// Whether a song may have `count` clips.
pub(crate) fn check_count(count: usize) -> Result<()> {
    if count > MAX_CLIPS {
        return Err(invalid(format!("the song would have more than {MAX_CLIPS} clips, the most there can be")));
    }
    Ok(())
}

/// Whether the fades of a clip are together no longer than it. Those of a part of a split clip may be
/// (`held`), and go on in the next part: they can stay, and be made shorter.
fn check_fades(given: Params<'_>, held: Option<&Clip>, duration: i64, fade_in: i64, fade_out: i64) -> Result<()> {
    let longer = |clip: &&Clip| {
        let (own_in, own_out) = (clip.fade_in.units(), clip.fade_out.units());
        own_in + own_out > clip.duration.units() && fade_in <= own_in && fade_out <= own_out
    };
    if fade_in + fade_out > duration && held.filter(longer).is_none() {
        return Err(
            given.wrong(if given.given("fadeIn").is_some() { "fadeIn" } else { "fadeOut" }, "and the other fade together are longer than the clip")
        );
    }
    Ok(())
}

pub fn add(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("track")?)?;
    let (what, id) = match (given.opt_id("pattern")?, given.opt_id("recording")?) {
        (Some(id), None) => ("pattern", id),
        (None, Some(id)) => ("recording", id),
        _ => return Err(invalid("give what the clip plays: either `pattern` or `recording`")),
    };
    check_played(track, what == "recording")?;
    let start = given.require("start", given.position("start")?)?;
    let source_in = given.position("sourceIn")?.unwrap_or(0);
    let asked = given.length("duration")?;
    let duration = if what == "pattern" {
        let pattern = pattern(edit, &id)?;
        asked.unwrap_or(pattern.duration.units())
    } else {
        let recording = recording(edit, &id)?;
        match asked {
            Some(duration) => duration,
            None => {
                let timing = edit.model.map.timing().map_err(invalid)?;
                let left = end_of(&timing, start, source_in, recording.duration)? - start;
                if left < 1 {
                    let over = "the recording is over by then, so nothing of it is left to play";
                    return Err(given.wrong("sourceIn", format!("is {}: {over}", quarters(source_in))));
                }
                left
            }
        }
    };
    check_room(track, &[], start, start + duration)?;
    check_count(Counts::of(edit.model).clips + 1)?;
    let mut fields = kition_music_kdm::fields(json!({ "start": start, "duration": duration, "sourceIn": source_in }));
    fields.insert(what.into(), json!(id.as_str()));
    let (fade_in, fade_out) = (given.position("fadeIn")?.unwrap_or(0), given.position("fadeOut")?.unwrap_or(0));
    check_fades(given, None, duration, fade_in, fade_out)?;
    for (field, value) in [("fadeIn", fade_in), ("fadeOut", fade_out)] {
        if value > 0 {
            fields.insert(field.into(), json!(value));
        }
    }
    if let Some(gain) = given.number("gain", DB.0, DB.1)?.filter(|gain| *gain != 0.0) {
        fields.insert("gain".into(), json!(gain));
    }
    if given.flag("muted")? == Some(true) {
        fields.insert("muted".into(), json!(true));
    }
    let id = edit.add(&track.id, "clips", types::CLIP, Value::Object(fields), None)?;
    Ok(json!({ "id": typed(types::CLIP, &id) }))
}

pub fn set(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (track, clip) = clip(edit, &given.id("id")?)?;
    let start = given.position("start")?.unwrap_or(clip.start.units());
    let duration = given.length("duration")?.unwrap_or(clip.duration.units());
    check_room(track, &[&clip.id], start, start + duration)?;
    let fade_in = given.position("fadeIn")?.unwrap_or(clip.fade_in.units());
    let fade_out = given.position("fadeOut")?.unwrap_or(clip.fade_out.units());
    check_fades(given, Some(clip), duration, fade_in, fade_out)?;
    if let Some(id) = given.opt_id("pattern")? {
        check_played(track, false)?;
        edit.put(&clip.id, "pattern", json!(pattern(edit, &id)?.id.as_str()))?;
    }
    if let Some(id) = given.opt_id("recording")? {
        check_played(track, true)?;
        edit.put(&clip.id, "recording", json!(recording(edit, &id)?.id.as_str()))?;
    }
    edit.put(&clip.id, "start", json!(start))?;
    edit.put(&clip.id, "duration", json!(duration))?;
    let source_in = match given.position("sourceIn")? {
        Some(source_in) => source_in,
        None if start == clip.start.units() => clip.source_in.units(),
        None => source_in_at(timing_for(edit, std::iter::once(clip))?.as_ref(), clip, start),
    };
    edit.put(&clip.id, "sourceIn", json!(source_in))?;
    for (field, value) in [("fadeIn", fade_in), ("fadeOut", fade_out)] {
        edit.put(&clip.id, field, if value > 0 { json!(value) } else { Value::Null })?;
    }
    if let Some(gain) = given.number("gain", DB.0, DB.1)? {
        edit.put(&clip.id, "gain", if gain == 0.0 { Value::Null } else { json!(gain) })?;
    }
    if let Some(muted) = given.flag("muted")? {
        edit.put(&clip.id, "muted", if muted { json!(true) } else { Value::Null })?;
    }
    Ok(json!({}))
}

/// `clip.move {ids, startBy?, track?}`: all by the same distance, to another track when it is named. One
/// of a recording begins at the moment of it at which it began, whatever the tempo is there.
pub fn move_clips(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let start_by = given.distance("startBy")?.unwrap_or(0);
    let to = given.opt_id("track")?.map(|id| track(edit, &id)).transpose()?;
    let ids = given.ids("ids")?;
    // All clips of a song may move at once, so each is looked up among the others and not searched for.
    let all: HashMap<&ObjectId, (&Track, &Clip)> =
        edit.model.tracks.iter().flat_map(|track| track.clips.iter().map(move |clip| (&clip.id, (track, clip)))).collect();
    let held = ids.iter().map(|id| all.get(id).copied().ok_or_else(|| missing(types::CLIP, id))).collect::<Result<Vec<_>>>()?;
    let own: HashSet<&ObjectId> = ids.iter().collect();
    // From where to where the clips that stay on a track are, in order.
    let staying = |track: &Track| {
        let staying = track.clips.iter().filter(|clip| !own.contains(&clip.id));
        let mut places: Vec<(i64, i64)> = staying.map(|clip| (clip.start.units(), clip.start.units() + clip.duration.units())).collect();
        places.sort_unstable();
        places
    };
    let mut stay: HashMap<&ObjectId, Vec<(i64, i64)>> = HashMap::new();
    let mut places: Vec<(&ObjectId, i64, i64)> = Vec::with_capacity(held.len());
    for (from, clip) in &held {
        let target = to.unwrap_or(from);
        let start = clip.start.units() + start_by;
        if start < 0 {
            return Err(given.wrong("startBy", format!("would take the clip at {} before the start of the song", clip.start.quarters_text())));
        }
        if target.kind != from.kind && target.kind.has_clips() {
            check_played(target, clip.recording.is_some())?;
        }
        let end = start + clip.duration.units();
        check_ends(target, end)?;
        let beside = stay.entry(&target.id).or_insert_with(|| staying(target));
        if beside.get(beside.partition_point(|(_, to)| *to <= start)).is_some_and(|(from, _)| *from < end) {
            check_free(target, &|id| own.contains(id), start, end)?;
        }
        places.push((&target.id, start, end));
    }
    places.sort();
    if places.windows(2).any(|pair| matches!(pair, [(a, _, end), (b, start, _)] if a == b && start < end)) {
        return Err(given.wrong("track", "would put two of these clips over each other"));
    }
    let timing = timing_for(edit, held.iter().map(|(_, clip)| *clip))?;
    for (_, clip) in &held {
        let start = clip.start.units() + start_by;
        edit.put(&clip.id, "start", json!(start))?;
        edit.put(&clip.id, "sourceIn", json!(source_in_at(timing.as_ref(), clip, start)))?;
    }
    if let Some(to) = to {
        let others = held.iter().filter(|(from, _)| from.id != to.id);
        for from in others.clone().map(|(from, _)| &from.id).collect::<BTreeSet<_>>() {
            let clips = edit.tx.list_items(from, "clips")?;
            for (at, _) in clips.iter().enumerate().rev().filter(|(_, id)| own.contains(*id)) {
                edit.tx.list_remove(from, "clips", at)?;
            }
        }
        let count = edit.tx.list_items(&to.id, "clips")?.len();
        for (at, (_, clip)) in others.enumerate() {
            edit.tx.list_insert(&to.id, "clips", count + at, &clip.id)?;
        }
    }
    Ok(json!({}))
}

/// `clip.split {id, time}`: two clips that together sound as the one did. The second continues the first
/// ([`crate::play::continues`]), so a note held over the cut and a fade that is cut go on in it.
pub fn split(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (track, clip) = clip(edit, &given.id("id")?)?;
    let time = given.require("time", given.position("time")?)?;
    let (start, end) = (clip.start.units(), clip.start.units() + clip.duration.units());
    if time <= start || time >= end {
        return Err(given.wrong("time", format!("is {}: the clip plays from {} to {}", quarters(time), quarters(start), quarters(end))));
    }
    check_count(Counts::of(edit.model).clips + 1)?;
    let length =
        clip.pattern.as_ref().and_then(|id| edit.model.pattern(id)).map_or(i64::MAX, |pattern: &std::sync::Arc<Pattern>| pattern.duration.units());
    // A recording is not repeated: both parts are of the one it starts. It is over long before the most there is.
    let source_in = (clip.source_in.units() + time - start).rem_euclid(length.max(1)).min(MAX_BEATS);
    let second = [("start", json!(time)), ("duration", json!(end - time)), ("sourceIn", json!(source_in)), ("fadeIn", Value::Null)];
    let id = copy_clip(edit, &track.id, clip, &second, None)?;
    edit.put(&clip.id, "duration", json!(time - start))?;
    edit.put(&clip.id, "fadeOut", Value::Null)?;
    Ok(json!({ "ids": [typed(types::CLIP, &clip.id), typed(types::CLIP, &id)] }))
}

/// `clip.makeUnique {id}`: the clip gets a pattern of its own, a copy of the one it shares.
pub fn make_unique(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (_, clip) = clip(edit, &given.id("id")?)?;
    if clip.recording.is_some() {
        return Err(given.wrong("id", "is a clip of a recording, which nothing changes: its clips share it"));
    }
    let shared = clip.pattern.as_ref().and_then(|id| edit.model.pattern(id)).ok_or_else(|| not_found("the clip's pattern is gone"))?;
    let users = edit.model.tracks.iter().flat_map(|track| &track.clips).filter(|other| other.pattern.as_ref() == Some(&shared.id)).count();
    if users < 2 {
        return Ok(json!({ "pattern": typed(types::PATTERN, &shared.id) }));
    }
    check_total(edit, shared.notes.len())?;
    let copy = copy_pattern(edit, shared)?;
    edit.put(&clip.id, "pattern", json!(copy.as_str()))?;
    Ok(json!({ "pattern": typed(types::PATTERN, &copy) }))
}

/// A new pattern like `pattern`, with notes of its own; the caller has looked whether there is room for them.
pub(crate) fn copy_pattern(edit: &mut Edit<'_, '_>, pattern: &Pattern) -> Result<ObjectId> {
    if edit.tx.list_items(&root_id(), "patterns")?.len() >= crate::notes::MAX_PATTERNS {
        return Err(invalid("the song has as many patterns as there can be"));
    }
    let mut fields = kition_music_kdm::fields(json!({ "name": format!("{} copy", pattern.name), "duration": pattern.duration.units() }));
    if let Some(swing) = pattern.swing {
        fields.insert("swing".into(), json!(swing));
    }
    let id = edit.add(&root_id(), "patterns", types::PATTERN, Value::Object(fields), None)?;
    for (at, note) in pattern.notes.iter().enumerate() {
        let mut fields = kition_music_kdm::fields(
            json!({ "start": note.start.units(), "duration": note.duration.units(), "pitch": note.pitch, "velocity": note.velocity }),
        );
        if note.muted {
            fields.insert("muted".into(), json!(true));
        }
        edit.add(&id, "notes", types::NOTE, Value::Object(fields), Some(at))?;
    }
    Ok(id)
}
