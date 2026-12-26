//! `edit.delete` and `edit.duplicate`, for every kind of object.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use kition_kit::kdm::ObjectId;
use kition_music_kdm::{BEATS_PER_QUARTER, Clip, MAX_BEATS, Track, TrackKind, root_id, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::clips::{check_count, check_room, copy_pattern};
use crate::counts::Counts;
use crate::notes::check_total;
use crate::params::{self, Params, Result, invalid, missing, not_found, typed};
use crate::recordings;
use crate::timeline::{self, Span, copy_clip, keys_value, source_in_at, timing_for};

/// What is chosen, by kind, each in the song's order.
#[derive(Default)]
struct Chosen {
    sections: Vec<ObjectId>,
    tracks: Vec<ObjectId>,
    patterns: Vec<ObjectId>,
    recordings: Vec<ObjectId>,
    /// With the pattern each is in.
    notes: BTreeMap<ObjectId, HashSet<ObjectId>>,
    /// With the track each is on.
    clips: BTreeMap<ObjectId, HashSet<ObjectId>>,
    effects: Vec<(ObjectId, ObjectId)>,
    sends: Vec<(ObjectId, ObjectId)>,
    automations: Vec<(ObjectId, ObjectId)>,
}

fn choose(edit: &Edit<'_, '_>, ids: &[ObjectId]) -> Result<Chosen> {
    let mut chosen = Chosen::default();
    let mut placed: BTreeMap<&ObjectId, (&'static str, &ObjectId)> = BTreeMap::new();
    for track in &edit.model.tracks {
        placed.extend(track.clips.iter().map(|clip| (&clip.id, (types::CLIP, &track.id))));
        placed.extend(track.automations.iter().map(|automation| (&automation.id, (types::AUTOMATION, &track.id))));
        for effect in &track.effects {
            placed.insert(&effect.id, (types::EFFECT, &track.id));
            placed.extend(effect.automations.iter().map(|automation| (&automation.id, (types::AUTOMATION, &effect.id))));
        }
        for send in &track.sends {
            placed.insert(&send.id, (types::SEND, &track.id));
            placed.extend(send.automations.iter().map(|automation| (&automation.id, (types::AUTOMATION, &send.id))));
        }
        if let Some(instrument) = &track.instrument {
            placed.insert(&instrument.id, (types::INSTRUMENT, &track.id));
            placed.extend(instrument.automations.iter().map(|automation| (&automation.id, (types::AUTOMATION, &instrument.id))));
        }
    }
    for id in ids {
        if edit.model.section(id).is_some() {
            chosen.sections.push(id.clone());
        } else if let Some(track) = edit.model.track(id) {
            if track.kind == TrackKind::Master {
                return Err(invalid("the master cannot be deleted or duplicated: a song has exactly one"));
            }
            chosen.tracks.push(id.clone());
        } else if edit.model.pattern(id).is_some() {
            chosen.patterns.push(id.clone());
        } else if edit.model.recording(id).is_some() {
            chosen.recordings.push(id.clone());
        } else if let Some(pattern) = edit.model.pattern_of(id) {
            chosen.notes.entry(pattern.id.clone()).or_default().insert(id.clone());
        } else {
            match placed.get(id) {
                Some((types::CLIP, track)) => {
                    chosen.clips.entry((*track).clone()).or_default().insert(id.clone());
                }
                Some((types::EFFECT, track)) => chosen.effects.push(((*track).clone(), id.clone())),
                Some((types::SEND, track)) => chosen.sends.push(((*track).clone(), id.clone())),
                Some((types::AUTOMATION, owner)) => chosen.automations.push(((*owner).clone(), id.clone())),
                Some(_) => {
                    return Err(invalid(format!("{} is a track's instrument: instrument.change puts another in its place", id.as_str())));
                }
                None => return Err(not_found(format!("nothing in the song is {}", id.as_str()))),
            }
        }
    }
    Ok(chosen)
}

/// Deletes the entries `gone` names from a list, and what they are.
fn drop_all(edit: &mut Edit<'_, '_>, owner: &ObjectId, field: &str, gone: &HashSet<ObjectId>) -> Result<()> {
    let items = edit.tx.list_items(owner, field)?;
    for (at, id) in items.iter().enumerate().rev().filter(|(_, id)| gone.contains(*id)) {
        edit.tx.list_remove(owner, field, at)?;
        edit.tx.delete(id)?;
    }
    Ok(())
}

/// Deletes the automations of objects that are deleted, unless one is already gone.
fn drop_automations<'a>(edit: &mut Edit<'_, '_>, of: impl IntoIterator<Item = &'a kition_music_kdm::Automation>) -> Result<()> {
    for automation in of {
        if edit.tx.exists(&automation.id) {
            edit.tx.delete(&automation.id)?;
        }
    }
    Ok(())
}

pub fn delete(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let ids = given.ids("ids")?;
    let chosen = choose(edit, &ids)?;
    let gone_tracks: BTreeSet<&ObjectId> = chosen.tracks.iter().collect();
    for id in &chosen.patterns {
        let users: Vec<&Clip> = edit
            .model
            .tracks
            .iter()
            .filter(|track| !gone_tracks.contains(&track.id))
            .flat_map(|track| track.clips.iter().filter(|clip| clip.pattern.as_ref() == Some(id) && !ids.contains(&clip.id)))
            .collect();
        if !users.is_empty() {
            let named: Vec<String> = users.iter().take(20).filter_map(|clip| typed(types::CLIP, &clip.id).as_str().map(str::to_owned)).collect();
            return Err(invalid(format!(
                "the pattern {} is played by {} clips ({}): delete them in the same command, or give them another pattern with clip.set",
                id.as_str(),
                users.len(),
                named.join(", ")
            )));
        }
    }
    for id in &chosen.recordings {
        check_unused(edit, id, &ids)?;
    }
    for (owner, id) in &chosen.automations {
        edit.drop(owner, "automations", id)?;
    }
    for (track, id) in &chosen.effects {
        let effects = edit.model.track(track).map(|track| &track.effects);
        drop_automations(edit, effects.into_iter().flatten().filter(|effect| effect.id == *id).flat_map(|effect| &effect.automations))?;
        edit.drop(track, "effects", id)?;
    }
    for (track, id) in &chosen.sends {
        let sends = edit.model.track(track).map(|track| &track.sends);
        drop_automations(edit, sends.into_iter().flatten().filter(|send| send.id == *id).flat_map(|send| &send.automations))?;
        edit.drop(track, "sends", id)?;
    }
    for (track, clips) in &chosen.clips {
        drop_all(edit, track, "clips", clips)?;
    }
    for (pattern, notes) in &chosen.notes {
        drop_all(edit, pattern, "notes", notes)?;
    }
    for id in &chosen.tracks {
        delete_track(edit, id, &gone_tracks)?;
    }
    for id in &chosen.patterns {
        for note in edit.tx.list_items(id, "notes")? {
            edit.tx.delete(&note)?;
        }
        edit.drop(&root_id(), "patterns", id)?;
    }
    for id in &chosen.recordings {
        edit.drop(&root_id(), "recordings", id)?;
    }
    for id in &chosen.sections {
        edit.drop(&root_id(), "sections", id)?;
    }
    Ok(json!({}))
}

/// Refuses to delete a recording that clips or samplers play which are not deleted with it.
fn check_unused(edit: &Edit<'_, '_>, id: &ObjectId, gone: &[ObjectId]) -> Result<()> {
    let (mut clips, mut samplers) = recordings::users(edit.model, id);
    let on = |clip: &ObjectId| edit.model.tracks.iter().find(|track| track.clips.iter().any(|own| own.id == *clip)).map(|track| &track.id);
    clips.retain(|clip| !gone.contains(clip) && on(clip).is_none_or(|track| !gone.contains(track)));
    samplers.retain(|track| !gone.contains(track));
    if clips.is_empty() && samplers.is_empty() {
        return Ok(());
    }
    let named = |ty: &str, ids: &[ObjectId]| ids.iter().take(20).map(|id| params::named(ty, id)).collect::<Vec<_>>().join(", ");
    let mut users = Vec::new();
    if !clips.is_empty() {
        users.push(format!("{} clips ({})", clips.len(), named(types::CLIP, &clips)));
    }
    if !samplers.is_empty() {
        users.push(format!("the samplers of {} tracks ({})", samplers.len(), named(types::TRACK, &samplers)));
    }
    Err(invalid(format!(
        "the recording {} is played by {}: delete them in the same command, or give them another recording with clip.set or instrument.set",
        id.as_str(),
        users.join(" and ")
    )))
}

/// Deletes a track with all that is on it. What played into it plays into the master, and what was
/// sent to it is sent no more.
fn delete_track(edit: &mut Edit<'_, '_>, id: &ObjectId, gone: &BTreeSet<&ObjectId>) -> Result<()> {
    let Some(track) = edit.model.track(id) else { return Ok(()) };
    for other in edit.model.tracks.iter().filter(|other| !gone.contains(&other.id)) {
        if other.output.as_ref() == Some(id) {
            edit.put(&other.id, "output", Value::Null)?;
        }
        for send in other.sends.iter().filter(|send| send.submix.as_ref() == Some(id)) {
            if edit.tx.exists(&send.id) {
                drop_automations(edit, &send.automations)?;
                edit.drop(&other.id, "sends", &send.id)?;
            }
        }
    }
    let automations = track.automations.iter().chain(track.effects.iter().flat_map(|effect| &effect.automations));
    let automations = automations.chain(track.sends.iter().flat_map(|send| &send.automations));
    drop_automations(edit, automations.chain(track.instrument.iter().flat_map(|instrument| &instrument.automations)))?;
    let held = track.effects.iter().map(|effect| &effect.id).chain(track.sends.iter().map(|send| &send.id));
    for id in held.chain(track.clips.iter().map(|clip| &clip.id)).chain(track.instrument.iter().map(|instrument| &instrument.id)) {
        if edit.tx.exists(id) {
            edit.tx.delete(id)?;
        }
    }
    edit.drop(&root_id(), "tracks", id)
}

/// `edit.duplicate {ids}`: clips and notes again right after themselves, a section again after itself
/// with all that plays in it, a track or an effect below itself, a pattern as one more pattern.
pub fn duplicate(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let ids = given.ids("ids")?;
    let chosen = choose(edit, &ids)?;
    if let Some((_, id)) = chosen.automations.first().or(chosen.sends.first()) {
        return Err(invalid(format!("{} cannot be duplicated: there is one of each on an object; use automation.set or send.add", id.as_str())));
    }
    if let Some(id) = chosen.recordings.first() {
        return Err(invalid(format!("the recording {} is not duplicated: any number of clips and samplers play one", id.as_str())));
    }
    if !chosen.sections.is_empty() && chosen.sections.len() < ids.len() || chosen.sections.len() > 1 {
        return Err(invalid("duplicate one section at a time: it moves everything after it"));
    }
    // All that the copies bring, before the first is made; a section counts its own.
    let copied = chosen.patterns.iter().filter_map(|id| edit.model.pattern(id)).map(|pattern| pattern.notes.len());
    check_total(edit, copied.chain(chosen.notes.values().map(HashSet::len)).sum())?;
    let copied = chosen.tracks.iter().filter_map(|id| edit.model.track(id)).map(|track| track.clips.len());
    let copied: usize = copied.chain(chosen.clips.values().map(HashSet::len)).sum();
    if copied > 0 {
        check_count(Counts::of(edit.model).clips + copied)?;
    }
    let mut made: Vec<Value> = Vec::new();
    if let Some(id) = chosen.sections.first() {
        made.push(duplicate_section(edit, id)?);
    }
    for id in &chosen.tracks {
        made.push(duplicate_track(edit, id)?);
    }
    for id in &chosen.patterns {
        if let Some(pattern) = edit.model.pattern(id) {
            made.push(typed(types::PATTERN, &copy_pattern(edit, pattern)?));
        }
    }
    for (track, id) in &chosen.effects {
        let at = edit.tx.list_items(track, "effects")?.iter().position(|item| item == id).map(|at| at + 1);
        let effects = edit.model.track(track).map(|track| &track.effects);
        for effect in effects.into_iter().flatten().filter(|effect| effect.id == *id) {
            made.push(typed(types::EFFECT, &copy_effect(edit, track, effect, at)?));
        }
    }
    duplicate_clips(edit, &chosen.clips, &mut made)?;
    duplicate_notes(edit, &chosen.notes, &mut made)?;
    Ok(json!({ "ids": made }))
}

fn duplicate_clips(edit: &mut Edit<'_, '_>, chosen: &BTreeMap<ObjectId, HashSet<ObjectId>>, made: &mut Vec<Value>) -> Result<()> {
    let model = edit.model;
    let held: Vec<(&Track, &Clip)> = model
        .tracks
        .iter()
        .filter_map(|track| Some((track, chosen.get(&track.id)?)))
        .flat_map(|(track, ids)| track.clips.iter().filter(|clip| ids.contains(&clip.id)).map(move |clip| (track, clip)))
        .collect();
    let from = held.iter().map(|(_, clip)| clip.start.units()).min().unwrap_or(0);
    let to = held.iter().map(|(_, clip)| clip.start.units() + clip.duration.units()).max().unwrap_or(0);
    let timing = timing_for(edit, held.iter().map(|(_, clip)| *clip))?;
    for (track, clip) in held {
        let start = clip.start.units() + to - from;
        check_room(track, &[], start, start + clip.duration.units())?;
        let changes = [("start", json!(start)), ("sourceIn", json!(source_in_at(timing.as_ref(), clip, start)))];
        made.push(typed(types::CLIP, &copy_clip(edit, &track.id, clip, &changes, None)?));
    }
    Ok(())
}

fn duplicate_notes(edit: &mut Edit<'_, '_>, chosen: &BTreeMap<ObjectId, HashSet<ObjectId>>, made: &mut Vec<Value>) -> Result<()> {
    for (pattern, ids) in chosen {
        let Some(pattern) = edit.model.pattern(pattern) else { continue };
        let held: Vec<_> = pattern.notes.iter().filter(|note| ids.contains(&note.id)).collect();
        if pattern.notes.len() + held.len() > crate::notes::MAX_NOTES_IN_PATTERN {
            return Err(invalid(format!("the pattern would hold more than {} notes", crate::notes::MAX_NOTES_IN_PATTERN)));
        }
        let from = held.iter().map(|note| note.start.units()).min().unwrap_or(0);
        let to = held.iter().map(|note| note.start.units() + note.duration.units()).max().unwrap_or(0);
        // By whole quarter notes, so the copies keep their place in the beat.
        let by = ((to - from + BEATS_PER_QUARTER - 1) / BEATS_PER_QUARTER).max(1) * BEATS_PER_QUARTER;
        let count = edit.tx.list_items(&pattern.id, "notes")?.len();
        for (at, note) in (count..).zip(held) {
            if note.start.units() + by > MAX_BEATS {
                return Err(invalid("a copy would start after 65536 quarter notes"));
            }
            let mut fields = kition_music_kdm::fields(
                json!({ "start": note.start.units() + by, "duration": note.duration.units(), "pitch": note.pitch, "velocity": note.velocity }),
            );
            if note.muted {
                fields.insert("muted".into(), json!(true));
            }
            made.push(typed(types::NOTE, &edit.add(&pattern.id, "notes", types::NOTE, Value::Object(fields), Some(at))?));
        }
    }
    Ok(())
}

fn copy_automations(edit: &mut Edit<'_, '_>, to: &ObjectId, automations: &[kition_music_kdm::Automation]) -> Result<()> {
    for automation in automations {
        edit.add(to, "automations", types::AUTOMATION, json!({ "param": automation.param, "keys": keys_value(&automation.keys) }), None)?;
    }
    Ok(())
}

fn copy_params(edit: &mut Edit<'_, '_>, to: &ObjectId, params: &BTreeMap<String, f64>) -> Result<()> {
    for (param, value) in params {
        edit.tx.map_set(to, "params", param, json!(value))?;
    }
    Ok(())
}

fn copy_effect(edit: &mut Edit<'_, '_>, track: &ObjectId, effect: &kition_music_kdm::Effect, at: Option<usize>) -> Result<ObjectId> {
    let id = edit.add(track, "effects", types::EFFECT, json!({ "kind": effect.kind, "enabled": effect.enabled, "mix": effect.mix }), at)?;
    copy_params(edit, &id, &effect.params)?;
    copy_automations(edit, &id, &effect.automations)?;
    Ok(id)
}

/// The copy plays the same patterns and recordings: a change of a note is heard on both.
fn duplicate_track(edit: &mut Edit<'_, '_>, id: &ObjectId) -> Result<Value> {
    let model = edit.model;
    let track = crate::tracks::track(edit, id)?;
    let tracks = edit.tx.list_items(&root_id(), "tracks")?;
    if tracks.len() >= crate::tracks::MAX_TRACKS {
        return Err(invalid(format!("the song has {} tracks, the most there can be", crate::tracks::MAX_TRACKS)));
    }
    let mut fields = kition_music_kdm::fields(
        json!({ "name": format!("{} copy", track.name), "kind": track.kind.word(), "volume": track.volume, "pan": track.pan }),
    );
    for (field, value) in [("color", track.color.clone()), ("output", track.output.as_ref().map(|id| json!(id.as_str())))] {
        if let Some(value) = value {
            fields.insert(field.into(), value);
        }
    }
    for (field, on) in [("muted", track.muted), ("solo", track.solo)] {
        if on {
            fields.insert(field.into(), json!(true));
        }
    }
    if let Some(instrument) = &track.instrument {
        let mut own = kition_music_kdm::fields(json!({ "kind": instrument.kind }));
        if let Some(preset) = &instrument.preset {
            own.insert("preset".into(), json!(preset));
        }
        if let Some(recording) = &instrument.recording {
            own.insert("recording".into(), json!(recording.as_str()));
        }
        let copy = edit.tx.create(types::INSTRUMENT, own)?;
        copy_params(edit, &copy, &instrument.params)?;
        copy_automations(edit, &copy, &instrument.automations)?;
        fields.insert("instrument".into(), json!(copy.as_str()));
    }
    let at = tracks.iter().position(|item| item == id).map(|at| at + 1);
    let copy = edit.add(&root_id(), "tracks", types::TRACK, Value::Object(fields), at)?;
    for effect in &track.effects {
        copy_effect(edit, &copy, effect, None)?;
    }
    for send in &track.sends {
        let mut own = kition_music_kdm::fields(json!({ "level": send.level }));
        if let Some(submix) = send.submix.as_ref().filter(|id| model.track(id).is_some()) {
            own.insert("submix".into(), json!(submix.as_str()));
        } else {
            continue;
        }
        if send.pre_fader {
            own.insert("preFader".into(), json!(true));
        }
        let id = edit.add(&copy, "sends", types::SEND, Value::Object(own), None)?;
        copy_automations(edit, &id, &send.automations)?;
    }
    copy_automations(edit, &copy, &track.automations)?;
    for clip in &track.clips {
        copy_clip(edit, &copy, clip, &[], None)?;
    }
    Ok(typed(types::TRACK, &copy))
}

fn duplicate_section(edit: &mut Edit<'_, '_>, id: &ObjectId) -> Result<Value> {
    let model = edit.model;
    let section = model.section(id).ok_or_else(|| missing(types::SECTION, id))?;
    let (from, to) = (section.start.units(), section.start.units() + section.duration.units());
    let end = model.end().units().max(to);
    timeline::rearrange(edit, &[Span::new(0, to), Span::new(from, to), Span::new(to, end)])?;
    for later in model.sections.iter().filter(|other| other.start.units() >= to) {
        edit.put(&later.id, "start", json!(later.start.units() + to - from))?;
    }
    let mut fields = kition_music_kdm::fields(
        json!({ "name": format!("{} copy", section.name), "start": to, "duration": to - from, "fit": if section.repeats { "repeat" } else { "fixed" } }),
    );
    for (field, value) in [("color", section.color.clone()), ("phrase", section.phrase.map(|phrase| json!(phrase.units())))] {
        if let Some(value) = value {
            fields.insert(field.into(), value);
        }
    }
    Ok(typed(types::SECTION, &edit.add(&root_id(), "sections", types::SECTION, Value::Object(fields), None)?))
}
