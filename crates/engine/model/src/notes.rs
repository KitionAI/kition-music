//! Patterns and their notes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use kition_kit::kdm::ObjectId;
use kition_kit::session::KitError;
use kition_music_kdm::{BEATS_PER_QUARTER, MAX_BEATS, Note, Pattern, root_id, types, validate::MIN_VELOCITY};
use serde_json::{Value, json};

use crate::Edit;
use crate::counts::Counts;
use crate::params::{MAX_OBJECTS, Params, Result, invalid, missing, typed};

pub const MAX_PATTERNS: usize = 4_096;
pub const MAX_NOTES_IN_PATTERN: usize = 20_000;
pub const MAX_NOTES: usize = 200_000;
/// The most notes one command adds.
pub const MAX_ADDED: usize = 2_000;

pub(crate) fn pattern<'a>(edit: &Edit<'a, '_>, id: &ObjectId) -> Result<&'a Arc<Pattern>> {
    edit.model.pattern(id).ok_or_else(|| missing(types::PATTERN, id))
}

pub fn add_pattern(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    if edit.model.patterns().len() >= MAX_PATTERNS {
        return Err(invalid(format!("the song has {MAX_PATTERNS} patterns, the most there can be")));
    }
    let mut fields = json!({ "name": given.title("name")?, "duration": given.require("duration", given.length("duration")?)? });
    if let (Some(swing), Some(fields)) = (given.number("swing", 0.0, 1.0)?, fields.as_object_mut()) {
        fields.insert("swing".into(), json!(swing));
    }
    let id = edit.add(&root_id(), "patterns", types::PATTERN, fields, None)?;
    let notes = match given.objects("notes", MAX_ADDED)? {
        Some(notes) => create(edit, &id, 0, &notes)?,
        None => Vec::new(),
    };
    Ok(json!({ "id": typed(types::PATTERN, &id), "notes": notes }))
}

pub fn set_pattern(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let pattern = pattern(edit, &given.id("id")?)?;
    if let Some(duration) = given.length("duration")? {
        edit.put(&pattern.id, "duration", json!(duration))?;
    }
    if let Some(swing) = given.number("swing", 0.0, 1.0)? {
        edit.put(&pattern.id, "swing", json!(swing))?;
    } else if given.cleared("swing") {
        edit.put(&pattern.id, "swing", Value::Null)?;
    }
    Ok(json!({}))
}

pub fn rename_pattern(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let pattern = pattern(edit, &given.id("id")?)?;
    edit.put(&pattern.id, "name", json!(given.title("name")?))?;
    Ok(json!({}))
}

pub fn add(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let pattern = pattern(edit, &given.id("pattern")?)?;
    let notes = given.require("notes", given.objects("notes", MAX_ADDED)?)?;
    let ids = create(edit, &pattern.id, pattern.notes.len(), &notes)?;
    Ok(json!({ "ids": ids }))
}

/// Whether the song has room for `more` notes, all that a command adds. A song that has more than the most,
/// as when two people added at once, keeps them and takes no other.
pub(crate) fn check_total(edit: &Edit<'_, '_>, more: usize) -> Result<()> {
    let all = Counts::of(edit.model).notes + more;
    if more > 0 && all > MAX_NOTES { Err(too_many_notes(all)) } else { Ok(()) }
}

pub(crate) fn too_many_notes(all: usize) -> KitError {
    invalid(format!("the song would hold {all} notes: {MAX_NOTES} is the most"))
}

/// Creates notes in a pattern that holds `held`; answers their ids.
fn create(edit: &mut Edit<'_, '_>, pattern: &ObjectId, held: usize, notes: &[Params<'_>]) -> Result<Vec<Value>> {
    if held + notes.len() > MAX_NOTES_IN_PATTERN {
        return Err(invalid(format!("the pattern would hold {} notes: {MAX_NOTES_IN_PATTERN} is the most", held + notes.len())));
    }
    check_total(edit, notes.len())?;
    let mut ids = Vec::with_capacity(notes.len());
    let count = edit.tx.list_items(pattern, "notes")?.len();
    for (at, note) in (count..).zip(notes) {
        note.only(&["start", "duration", "pitch", "velocity", "muted"])?;
        let start = note.require("start", note.position("start")?)?;
        let duration = note.require("duration", note.length("duration")?)?;
        let pitch = note.require("pitch", note.whole("pitch", 0, 127)?)?;
        let mut fields = json!({ "start": start, "duration": duration, "pitch": pitch, "velocity": velocity(*note)?.unwrap_or(0.8) });
        if let (Some(true), Some(fields)) = (note.flag("muted")?, fields.as_object_mut()) {
            fields.insert("muted".into(), json!(true));
        }
        let id = edit.add(pattern, "notes", types::NOTE, fields, Some(at))?;
        ids.push(typed(types::NOTE, &id));
    }
    Ok(ids)
}

fn velocity(note: Params<'_>) -> Result<Option<f64>> {
    let velocity = note.number("velocity", 0.0, 1.0)?;
    if velocity == Some(0.0) {
        return Err(note.wrong("velocity", "is 0: a note that is not to be heard has `muted: true`, or is deleted"));
    }
    Ok(velocity.map(|velocity| velocity.max(MIN_VELOCITY)))
}

/// The notes with these ids.
fn notes<'a>(edit: &Edit<'a, '_>, ids: &[ObjectId]) -> Result<Vec<&'a Note>> {
    let mut wanted: HashMap<&ObjectId, Option<&Note>> = ids.iter().map(|id| (id, None)).collect();
    let mut homes: BTreeMap<&ObjectId, &Arc<Pattern>> = BTreeMap::new();
    for id in ids {
        let home = edit.model.pattern_of(id).ok_or_else(|| missing(types::NOTE, id))?;
        homes.insert(&home.id, home);
    }
    for note in homes.values().flat_map(|pattern| &pattern.notes) {
        if let Some(found) = wanted.get_mut(&note.id) {
            *found = Some(note);
        }
    }
    ids.iter().map(|id| wanted.get(id).copied().flatten().ok_or_else(|| missing(types::NOTE, id))).collect()
}

/// `note.set {notes: [{id, start?, duration?, pitch?, velocity?, muted?}]}`: each note its own values.
pub fn set(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let entries = given.require("notes", given.objects("notes", MAX_OBJECTS)?)?;
    let ids = entries.iter().map(|entry| entry.id("id")).collect::<Result<Vec<_>>>()?;
    let held = notes(edit, &ids)?;
    for (entry, note) in entries.iter().zip(held) {
        entry.only(&["id", "start", "duration", "pitch", "velocity", "muted"])?;
        for (field, value) in [
            ("start", entry.position("start")?.map(|value| json!(value))),
            ("duration", entry.length("duration")?.map(|value| json!(value))),
            ("pitch", entry.whole("pitch", 0, 127)?.map(|value| json!(value))),
            ("velocity", velocity(*entry)?.map(|value| json!(value))),
            ("muted", entry.flag("muted")?.map(|value| if value { json!(true) } else { Value::Null })),
        ] {
            if let Some(value) = value {
                edit.put(&note.id, field, value)?;
            }
        }
    }
    Ok(json!({}))
}

/// `note.move {ids, startBy?, pitchBy?}`: all by the same distance, or none. A note that a shorter pattern
/// left past its end may be moved back.
pub fn move_notes(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let start_by = given.distance("startBy")?.unwrap_or(0);
    let pitch_by = given.whole("pitchBy", -127, 127)?.unwrap_or(0);
    let ids = given.ids("ids")?;
    for (index, note) in notes(edit, &ids)?.into_iter().enumerate() {
        let start = note.start.units() + start_by;
        if start < 0 {
            return Err(invalid(format!(
                "`startBy` would take `ids[{index}]`, which starts at {}, before the start of its pattern",
                note.start.quarters_text()
            )));
        }
        let home = edit.model.pattern_of(&note.id);
        if let Some(pattern) = home.filter(|pattern| start_by > 0 && start >= pattern.duration.units()) {
            return Err(invalid(format!(
                "`startBy` would take `ids[{index}]`, which starts at {}, past the end of its pattern at {}, where it is not heard: make the pattern longer first, with pattern.set",
                note.start.quarters_text(),
                pattern.duration.quarters_text()
            )));
        }
        let pitch = i64::from(note.pitch) + pitch_by;
        if !(0..=127).contains(&pitch) {
            return Err(invalid(format!("`pitchBy` would take `ids[{index}]` from pitch {} to {pitch}: pitches go from 0 to 127", note.pitch)));
        }
        edit.put(&note.id, "start", json!(start))?;
        edit.put(&note.id, "pitch", json!(pitch))?;
    }
    Ok(json!({}))
}

/// The notes a command names: all of `pattern`, or `ids`.
fn chosen<'a>(edit: &Edit<'a, '_>, given: Params<'_>) -> Result<Vec<&'a Note>> {
    match (given.opt_id("pattern")?, given.given("ids")) {
        (Some(id), None) => Ok(pattern(edit, &id)?.notes.iter().collect()),
        (None, Some(_)) => notes(edit, &given.ids("ids")?),
        _ => Err(invalid("give either `pattern`, for all its notes, or `ids`")),
    }
}

/// `note.quantize {pattern | ids, grid, strength?, ends?}`: starts, and ends when asked, go toward the
/// nearest line of the grid.
pub fn quantize(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let grid = given.length("grid")?.unwrap_or(BEATS_PER_QUARTER / 4);
    let strength = given.number("strength", 0.0, 1.0)?.unwrap_or(1.0);
    let ends = given.flag("ends")?.unwrap_or(false);
    let held = chosen(edit, given)?;
    // Toward the nearest line that is at `most` or before.
    let snap = |at: i64, most: i64| {
        let line = ((at + grid / 2).div_euclid(grid) * grid).min(most.div_euclid(grid) * grid);
        at + ((line - at) as f64 * strength).round() as i64
    };
    let mut moved = 0;
    for note in held {
        // A note that is heard stays heard: the pattern's end is no line for it.
        let last = edit.model.pattern_of(&note.id).map_or(i64::MAX, |pattern| pattern.duration.units() - 1);
        let most = if note.start.units() <= last { last } else { i64::MAX };
        let start = snap(note.start.units(), most).max(0);
        let end = note.start.units() + note.duration.units();
        let duration = if ends { (snap(end, i64::MAX) - start).max(if strength == 1.0 { grid } else { 1 }) } else { note.duration.units() };
        let one = edit.put(&note.id, "start", json!(start))?;
        moved += usize::from(edit.put(&note.id, "duration", json!(duration))? || one);
    }
    Ok(json!({ "changed": moved }))
}

/// How far `note.humanize` moves a start at most when nothing is said, in beat units: 1/64 of a quarter
/// note, eight thousandths of a second at 120 beats a minute.
pub const HUMANIZE_TIME: i64 = BEATS_PER_QUARTER / 64;
/// How much it changes a velocity at most when nothing is said.
pub const HUMANIZE_VELOCITY: f64 = 0.1;
/// The largest seed: every whole number up to it is one a JSON number holds.
pub const MAX_SEED: i64 = (1 << 53) - 1;

/// Chance for one note: two draws from -1 to 1, near 0 more often than far from it, that follow from
/// the seed and the note alone. So the same seed does the same again, and a note added beside it
/// changes nothing for the others. SplitMix64 on an FNV-1a hash of the id.
fn draws(seed: i64, note: &ObjectId) -> (f64, f64) {
    let hash = note.as_str().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    let mut state = hash ^ (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut draw = || next() + next() - 1.0;
    (draw(), draw())
}

/// Of the notes of one pitch, the one before: where it ends now, where it ended, and which it is of those
/// that are written, when it is one.
#[derive(Clone, Copy)]
struct Before {
    end: i64,
    ended: i64,
    written: Option<usize>,
}

/// `note.humanize {pattern | ids, time?, velocity?, seed}`: starts and velocities a little beside where
/// they are, as hands play them. A note keeps its order among those of its pitch: it moves by at most a
/// third of the way to the next of them on that side, chosen or not, and to the end of its pattern. It
/// keeps its length, but ends where the next of its pitch starts and with its pattern, when it did before.
pub fn humanize(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let seed = given
        .whole("seed", 0, MAX_SEED)?
        .ok_or_else(|| given.wrong("seed", "is required: any whole number; the same one does the same to the same notes"))?;
    let time = given.position("time")?.unwrap_or(HUMANIZE_TIME);
    if time > BEATS_PER_QUARTER {
        return Err(given.wrong("time", "is more than 1: a note moves by at most a quarter note"));
    }
    let loudness = given.number("velocity", 0.0, 1.0)?.unwrap_or(HUMANIZE_VELOCITY);
    let mut homes: BTreeMap<&ObjectId, (&Arc<Pattern>, HashSet<&ObjectId>)> = BTreeMap::new();
    for note in chosen(edit, given)? {
        if let Some(pattern) = edit.model.pattern_of(&note.id) {
            homes.entry(&pattern.id).or_insert_with(|| (pattern, HashSet::new())).1.insert(&note.id);
        }
    }
    let mut changed = 0;
    for (pattern, chosen) in homes.into_values() {
        for (note, start, end) in moved(pattern, &chosen, seed, time) {
            let velocity = louder(note.velocity, draws(seed, &note.id).1, loudness);
            let mut any = edit.put(&note.id, "start", json!(start))?;
            any |= edit.put(&note.id, "duration", json!((end - start).max(1)))?;
            any |= edit.put(&note.id, "velocity", json!(velocity))?;
            changed += usize::from(any);
        }
    }
    Ok(json!({ "changed": changed }))
}

/// A velocity moved by `drawn`, from -1 to 1, of `most`: to three decimals, unless that goes further than
/// `most`.
fn louder(velocity: f64, drawn: f64, most: f64) -> f64 {
    if most == 0.0 {
        return velocity;
    }
    let moved = velocity + drawn * most;
    let rounded = (moved * 1_000.0).round() / 1_000.0;
    // A hair for what the difference of two decimals is off.
    if (rounded - velocity).abs() <= most + 1e-12 { rounded } else { moved }.clamp(MIN_VELOCITY, 1.0)
}

/// How far it is from each note to the one of its pitch before it and to the one after it, or to where its
/// pattern ends.
fn gaps(pattern: &Pattern) -> Vec<(i64, i64)> {
    let mut last: BTreeMap<u8, usize> = BTreeMap::new();
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(pattern.notes.len());
    for (at, note) in pattern.notes.iter().enumerate() {
        let start = note.start.units();
        let to_end = if start < pattern.duration.units() { pattern.duration.units() - start } else { MAX_BEATS };
        let earlier = last.insert(note.pitch, at);
        let before = earlier.and_then(|at| pattern.notes.get(at)).map_or(MAX_BEATS, |earlier| start - earlier.start.units());
        if let Some((_, after)) = earlier.and_then(|at| out.get_mut(at)) {
            *after = (*after).min(before);
        }
        out.push((before, to_end));
    }
    out
}

/// Where the notes `chosen` of a pattern start and end when each is moved by at most `time`.
fn moved<'a>(pattern: &'a Pattern, chosen: &HashSet<&ObjectId>, seed: i64, time: i64) -> Vec<(&'a Note, i64, i64)> {
    let length = pattern.duration.units();
    let mut before: BTreeMap<u8, Before> = BTreeMap::new();
    let mut out: Vec<(&Note, i64, i64)> = Vec::new();
    for (note, (to_earlier, to_later)) in pattern.notes.iter().zip(gaps(pattern)) {
        let (from, to) = (note.start.units(), note.start.units() + note.duration.units());
        let earlier = before.get(&note.pitch).copied().filter(|earlier| earlier.ended <= from);
        let mut start = from;
        if chosen.contains(&note.id) {
            let drawn = draws(seed, &note.id).0;
            let most = time.min(if drawn < 0.0 { to_earlier } else { to_later } / 3);
            start = (from + (drawn * most as f64).round() as i64).max(0);
            // One that stays where it is is not cut short.
            if let Some(earlier) = earlier.filter(|earlier| earlier.written.is_none()) {
                start = start.max(earlier.end);
            }
        }
        if let Some((_, _, end)) = earlier.and_then(|earlier| earlier.written).and_then(|at| out.get_mut(at)) {
            *end = (*end).min(start);
        }
        let end = start + note.duration.units();
        let end = if to <= length { end.min(length) } else { end };
        let written = chosen.contains(&note.id).then_some(out.len());
        if written.is_some() {
            out.push((note, start, end));
        }
        before.insert(note.pitch, Before { end, ended: to, written });
    }
    out
}
