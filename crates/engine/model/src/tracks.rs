//! Tracks and what is on them: instruments, effects, sends, automations.

use std::collections::{BTreeMap, BTreeSet};

use kition_kit::kdm::ObjectId;
use kition_music_kdm::{Automation, Effect, Instrument, Send, Track, TrackKind, root_id, types, validate};
use serde_json::{Map, Value, json};

use crate::Edit;
use crate::params::{Params, Result, invalid, missing, named, not_found, typed};
use crate::recordings::of_instrument;
use crate::sounds::{Family, Sound, find, need, preset_params};

pub const MAX_TRACKS: usize = 256;
/// The least and the most a fader, a send and a clip's gain take, in decibels.
pub const DB: (f64, f64) = (-96.0, 15.0);

pub(crate) fn track<'a>(edit: &Edit<'a, '_>, id: &ObjectId) -> Result<&'a Track> {
    edit.model.track(id).ok_or_else(|| missing(types::TRACK, id))
}

fn submix<'a>(edit: &Edit<'a, '_>, given: Params<'_>, key: &str, id: &ObjectId) -> Result<&'a Track> {
    let track = track(edit, id)?;
    if track.kind != TrackKind::Submix {
        return Err(given.wrong(key, format!("is {:?}, a track of kind {}: only a submix is played into", track.name, track.kind.word())));
    }
    Ok(track)
}

/// Where a track plays into, when it is given: a submix, or none for the master.
fn output(edit: &Edit<'_, '_>, given: Params<'_>) -> Result<Option<Option<ObjectId>>> {
    let Some(id) = given.opt_id("output")? else { return Ok(None) };
    if track(edit, &id)?.kind == TrackKind::Master {
        return Ok(Some(None));
    }
    submix(edit, given, "output", &id)?;
    Ok(Some(Some(id)))
}

/// The tracks each submix or track would play into, after `change` (a track and one more place it
/// goes to, instead of `without`).
fn check_no_circle(edit: &Edit<'_, '_>, from: &ObjectId, to: &ObjectId, without: Option<&ObjectId>) -> Result<()> {
    let mut into: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for track in &edit.model.tracks {
        let sends = track.sends.iter().filter(|send| Some(&send.id) != without).filter_map(|send| send.submix.clone());
        let output = track.output.clone().filter(|_| !(track.id == *from && without == Some(from)));
        into.insert(track.id.clone(), sends.chain(output).collect());
    }
    into.entry(from.clone()).or_default().push(to.clone());
    match validate::find_circle(&into) {
        Some(circle) => {
            let ids: Vec<String> = circle.iter().filter_map(|id| typed(types::TRACK, id).as_str().map(str::to_owned)).collect();
            Err(invalid(format!("these tracks would play into each other in a circle: {}", ids.join(" → "))))
        }
        None => Ok(()),
    }
}

/// Creates an instrument from `{kind, preset?, params?, recording?}`; answers its id.
fn new_instrument(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<ObjectId> {
    let sound = need(Family::Instrument, given.text("kind")?)?;
    let recording = of_instrument(edit, given, sound.kind)?;
    let preset = given.opt_text("preset")?.map(|preset| sound.preset(preset)).transpose()?;
    let mut fields = kition_music_kdm::fields(json!({ "kind": sound.kind }));
    if let Some(preset) = preset {
        fields.insert("preset".into(), json!(preset.id));
    }
    if let Some(recording) = recording {
        fields.insert("recording".into(), json!(recording.as_str()));
    }
    let id = edit.tx.create(types::INSTRUMENT, fields)?;
    if let Some(preset) = preset {
        write_params(edit, &id, &sound, Some(&preset_params(preset)))?;
    }
    write_params(edit, &id, &sound, given.object("params")?)?;
    Ok(id)
}

fn write_params(edit: &mut Edit<'_, '_>, id: &ObjectId, sound: &Sound, params: Option<&Map<String, Value>>) -> Result<()> {
    for (param, value) in sound.check_all(params.unwrap_or(&Map::new()))? {
        match value {
            Some(value) => edit.tx.map_set(id, "params", param, json!(value))?,
            None if edit.tx.map_get(id, "params", param).is_ok_and(|held| !held.is_null()) => edit.tx.map_delete(id, "params", param)?,
            None => {}
        }
    }
    Ok(())
}

/// The place of `before` among the tracks; without it, the one before the master.
fn track_place(edit: &Edit<'_, '_>, given: Params<'_>) -> Result<usize> {
    let last = edit.model.tracks.iter().position(|track| track.kind == TrackKind::Master).unwrap_or(edit.model.tracks.len());
    match given.opt_id("before")? {
        Some(before) => edit.model.tracks.iter().position(|track| track.id == before).ok_or_else(|| missing(types::TRACK, &before)),
        None => Ok(last),
    }
}

pub fn add(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    if edit.model.tracks.len() >= MAX_TRACKS {
        return Err(invalid(format!("the song has {MAX_TRACKS} tracks, the most there can be")));
    }
    let name = given.title("name")?;
    let kind = given.word("kind", &["instrument", "audio", "submix"])?.unwrap_or("instrument");
    let at = track_place(edit, given)?;
    let volume = given.number("volume", DB.0, DB.1)?.unwrap_or(0.0);
    let pan = given.number("pan", -1.0, 1.0)?.unwrap_or(0.0);
    let mut fields = kition_music_kdm::fields(json!({ "name": name, "kind": kind, "volume": volume, "pan": pan }));
    if let Some(Some(output)) = output(edit, given)? {
        fields.insert("output".into(), json!(output.as_str()));
    }
    if let Some(color) = given.color("color")? {
        fields.insert("color".into(), color);
    }
    let mut made = Map::new();
    match (kind, given.given("instrument")) {
        ("instrument", Some(instrument)) => {
            let instrument = Params::new(instrument).map_err(|_| given.wrong("instrument", "must be { kind, preset?, params?, recording? }"))?;
            instrument.only(&["kind", "preset", "params", "recording"])?;
            let id = new_instrument(edit, instrument)?;
            fields.insert("instrument".into(), json!(id.as_str()));
            made.insert("instrument".into(), typed(types::INSTRUMENT, &id));
        }
        ("instrument", None) => {
            return Err(
                given.wrong("instrument", "is required for a track of kind instrument: { kind, preset?, params? }, with a kind preset.list answers")
            );
        }
        (_, Some(_)) => {
            return Err(given.wrong("instrument", format!("is for a track of kind instrument: one of kind {kind} has none")));
        }
        _ => {}
    }
    let id = edit.add(&root_id(), "tracks", types::TRACK, Value::Object(fields), Some(at))?;
    made.insert("id".into(), typed(types::TRACK, &id));
    Ok(Value::Object(made))
}

pub fn set(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("id")?)?;
    for (field, least, most) in [("volume", DB.0, DB.1), ("pan", -1.0, 1.0)] {
        if let Some(value) = given.number(field, least, most)? {
            edit.put(&track.id, field, json!(value))?;
        }
    }
    for field in ["muted", "solo"] {
        if let Some(on) = given.flag(field)? {
            edit.put(&track.id, field, if on { json!(true) } else { Value::Null })?;
        }
    }
    if let Some(output) = output(edit, given)? {
        if track.kind == TrackKind::Master {
            return Err(given.wrong("output", "cannot be set on the master: everything ends there"));
        }
        if let Some(output) = &output {
            check_no_circle(edit, &track.id, output, Some(&track.id))?;
        }
        edit.put(&track.id, "output", json!(output.as_ref().map(ObjectId::as_str)))?;
    }
    crate::song::set_color(edit, given, &track.id)?;
    Ok(json!({}))
}

pub fn rename(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("id")?)?;
    edit.put(&track.id, "name", json!(given.title("name")?))?;
    Ok(json!({}))
}

pub fn move_track(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("id")?)?;
    if track.kind == TrackKind::Master {
        return Err(invalid("the master is always the last track"));
    }
    let to = track_place(edit, given)?;
    move_in(edit, &root_id(), "tracks", &track.id, to)
}

/// Moves an entry of a list so that it stands before the one at `to`.
fn move_in(edit: &mut Edit<'_, '_>, owner: &ObjectId, field: &str, id: &ObjectId, to: usize) -> Result<Value> {
    if let Some(from) = edit.tx.list_items(owner, field)?.iter().position(|item| item == id) {
        let to = if to > from { to - 1 } else { to };
        if to != from {
            edit.tx.list_move(owner, field, from, to)?;
        }
    }
    Ok(json!({}))
}

fn instrument_of<'a>(edit: &Edit<'a, '_>, given: Params<'_>) -> Result<(&'a Track, &'a Instrument)> {
    let track = track(edit, &given.id("id")?)?;
    let instrument = track.instrument.as_ref().ok_or_else(|| {
        given.wrong("id", format!("is {:?}, a track of kind {}: only a track of kind instrument has an instrument", track.name, track.kind.word()))
    })?;
    Ok((track, instrument))
}

/// How many notes a track's clips play that `sound` is not made for, each counted once.
fn foreign(edit: &Edit<'_, '_>, track: &Track, sound: &Sound) -> usize {
    let patterns: BTreeSet<&ObjectId> = track.clips.iter().filter_map(|clip| clip.pattern.as_ref()).collect();
    let notes = patterns.into_iter().filter_map(|id| edit.model.pattern(id)).flat_map(|pattern| &pattern.notes);
    notes.filter(|note| !note.muted && !sound.plays(note.pitch)).count()
}

/// `instrument.change {id, kind, preset?, params?, recording?}`: another instrument in place of the track's.
pub fn change_instrument(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (track, held) = instrument_of(edit, given)?;
    let id = new_instrument(edit, given)?;
    edit.tx.set(&track.id, "instrument", json!(id.as_str()))?;
    edit.tx.delete(&held.id)?;
    for automation in &held.automations {
        edit.tx.delete(&automation.id)?;
    }
    let outside = foreign(edit, track, &need(Family::Instrument, given.text("kind")?)?);
    Ok(json!({ "id": typed(types::INSTRUMENT, &id), "notesOutOfRange": outside }))
}

/// `instrument.set {id, params?, recording?}`: the parameters named, and what a sampler plays; the
/// others stay.
pub fn set_instrument(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (_, held) = instrument_of(edit, given)?;
    let sound = need(Family::Instrument, &held.kind)?;
    let (params, recording) = (given.object("params")?, given.given("recording"));
    if params.is_none() && recording.is_none() {
        return Err(given.wrong("params", "is required: the parameters to set, by name; or `recording` for a sampler"));
    }
    if recording.is_some()
        && let Some(recording) = of_instrument(edit, given, sound.kind)?
    {
        edit.put(&held.id, "recording", json!(recording.as_str()))?;
    }
    write_params(edit, &held.id, &sound, params)?;
    Ok(json!({}))
}

/// `effect.apply {id, effect: {kind, enabled?, mix?, params?}, before?}`.
pub fn apply_effect(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("id")?)?;
    let effect = Params::new(given.require("effect", given.given("effect"))?)
        .map_err(|_| given.wrong("effect", "must be { kind, enabled?, mix?, params? }"))?;
    effect.only(&["kind", "enabled", "mix", "params"])?;
    let sound = need(Family::Effect, effect.text("kind")?)?;
    let at = match given.opt_id("before")? {
        Some(before) => Some(
            track
                .effects
                .iter()
                .position(|effect| effect.id == before)
                .ok_or_else(|| not_found(format!("no {} on this track", named(types::EFFECT, &before))))?,
        ),
        None => None,
    };
    let fields =
        json!({ "kind": sound.kind, "enabled": effect.flag("enabled")?.unwrap_or(true), "mix": effect.number("mix", 0.0, 1.0)?.unwrap_or(1.0) });
    let id = edit.add(&track.id, "effects", types::EFFECT, fields, at)?;
    write_params(edit, &id, &sound, effect.object("params")?)?;
    Ok(json!({ "id": typed(types::EFFECT, &id) }))
}

fn effect<'a>(edit: &Edit<'a, '_>, given: Params<'_>) -> Result<(&'a Track, &'a Effect)> {
    let id = given.id("id")?;
    let found = edit.model.tracks.iter().find_map(|track| Some((track, track.effects.iter().find(|effect| effect.id == id)?)));
    found.ok_or_else(|| missing(types::EFFECT, &id))
}

pub fn set_effect(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (_, effect) = effect(edit, given)?;
    if let Some(on) = given.flag("enabled")? {
        edit.put(&effect.id, "enabled", json!(on))?;
    }
    if let Some(mix) = given.number("mix", 0.0, 1.0)? {
        edit.put(&effect.id, "mix", json!(mix))?;
    }
    if let Some(params) = given.object("params")? {
        write_params(edit, &effect.id, &need(Family::Effect, &effect.kind)?, Some(params))?;
    }
    Ok(json!({}))
}

pub fn move_effect(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let (track, effect) = effect(edit, given)?;
    let to = match given.opt_id("before")? {
        Some(before) => track
            .effects
            .iter()
            .position(|other| other.id == before)
            .ok_or_else(|| not_found(format!("no {} on the same track", named(types::EFFECT, &before))))?,
        None => track.effects.len(),
    };
    move_in(edit, &track.id, "effects", &effect.id, to)
}

pub fn add_send(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let track = track(edit, &given.id("track")?)?;
    if track.kind == TrackKind::Master {
        return Err(given.wrong("track", "is the master: it has no sends"));
    }
    let to = submix(edit, given, "submix", &given.id("submix")?)?;
    check_no_circle(edit, &track.id, &to.id, None)?;
    let mut fields = json!({ "submix": to.id.as_str(), "level": given.number("level", DB.0, DB.1)?.unwrap_or(0.0) });
    if let (Some(true), Some(fields)) = (given.flag("preFader")?, fields.as_object_mut()) {
        fields.insert("preFader".into(), json!(true));
    }
    let id = edit.add(&track.id, "sends", types::SEND, fields, None)?;
    Ok(json!({ "id": typed(types::SEND, &id) }))
}

pub fn set_send(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let id = given.id("id")?;
    let found: Option<(&Track, &Send)> = edit.model.tracks.iter().find_map(|track| Some((track, track.sends.iter().find(|send| send.id == id)?)));
    let (track, send) = found.ok_or_else(|| missing(types::SEND, &id))?;
    if let Some(to) = given.opt_id("submix")? {
        submix(edit, given, "submix", &to)?;
        check_no_circle(edit, &track.id, &to, Some(&send.id))?;
        edit.put(&send.id, "submix", json!(to.as_str()))?;
    }
    if let Some(level) = given.number("level", DB.0, DB.1)? {
        edit.put(&send.id, "level", json!(level))?;
    }
    if let Some(before) = given.flag("preFader")? {
        edit.put(&send.id, "preFader", if before { json!(true) } else { Value::Null })?;
    }
    Ok(json!({}))
}

/// What can change over time in an object, with its least and its most.
struct Automated<'a> {
    owner: &'a ObjectId,
    ty: &'static str,
    held: &'a [Automation],
    own: &'static [(&'static str, f64, f64)],
    sound: Option<Sound>,
}

impl Automated<'_> {
    /// The names of what can change, its own first.
    fn params(&self) -> Vec<&'static str> {
        let own = || self.own.iter().map(|(name, ..)| *name);
        let more = self.sound.iter().flat_map(|sound| sound.params).map(|param| param.id);
        own().chain(more.filter(|id| own().all(|name| name != *id))).collect()
    }

    /// What it is and its id, for a refusal.
    fn called(&self) -> String {
        let what = match self.ty {
            types::TRACK => "the track",
            types::INSTRUMENT => "the track's instrument",
            types::EFFECT => "the track's effect",
            _ => "the track's send",
        };
        format!("{what}, {}", named(self.ty, self.owner))
    }
}

/// A track, its instrument, its effects and its sends.
fn automated(track: &Track) -> Vec<Automated<'_>> {
    const TRACK: &[(&str, f64, f64)] = &[("volume", DB.0, DB.1), ("pan", -1.0, 1.0)];
    let mut all = vec![Automated { owner: &track.id, ty: types::TRACK, held: &track.automations, own: TRACK, sound: None }];
    all.extend(track.instrument.iter().map(|instrument| Automated {
        owner: &instrument.id,
        ty: types::INSTRUMENT,
        held: &instrument.automations,
        own: &[],
        sound: find(Family::Instrument, &instrument.kind),
    }));
    all.extend(track.effects.iter().map(|effect| Automated {
        owner: &effect.id,
        ty: types::EFFECT,
        held: &effect.automations,
        own: &[("mix", 0.0, 1.0)],
        sound: find(Family::Effect, &effect.kind),
    }));
    all.extend(track.sends.iter().map(|send| Automated {
        owner: &send.id,
        ty: types::SEND,
        held: &send.automations,
        own: &[("level", DB.0, DB.1)],
        sound: None,
    }));
    all
}

/// The most keys one automation holds.
pub(crate) const MAX_KEYS: usize = 10_000;

/// `automation.set {id, param, keys}`: the whole list; an empty one takes the automation away.
pub fn set_automation(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let id = given.id("id")?;
    let on_track = edit.model.tracks.iter().map(automated).find(|all| all.iter().any(|one| *one.owner == id)).unwrap_or_default();
    let of = on_track.iter().find(|one| *one.owner == id);
    let of = of.ok_or_else(|| not_found(format!("no track, instrument, effect or send {}", id.as_str())))?;
    let param = given.text("param")?;
    let (known, own) = (of.params(), of.own.iter().find(|(name, ..)| *name == param));
    if !known.contains(&param) {
        let owners: Vec<String> = on_track.iter().filter(|other| other.params().contains(&param)).map(Automated::called).collect();
        let instead = if owners.is_empty() { String::new() } else { format!("; for {param:?} `id` is {}", owners.join(" or ")) };
        return Err(given.wrong("param", format!("is {param:?}: what can change over time here is {}{instead}", known.join(", "))));
    }
    let entries = given.require("keys", given.objects("keys", MAX_KEYS)?)?;
    let mut keys = Vec::with_capacity(entries.len());
    let mut before = -1;
    for entry in &entries {
        entry.only(&["time", "value", "easing"])?;
        let time = entry.require("time", entry.position("time")?)?;
        if time <= before {
            return Err(entry.wrong("time", "is not after the key before it: keys are in increasing time"));
        }
        before = time;
        let value = match (own, &of.sound) {
            (Some((_, least, most)), _) => entry.require("value", entry.number("value", *least, *most)?)?,
            (None, Some(sound)) => sound.check(param, entry.given("value").unwrap_or(&Value::Null))?,
            (None, None) => entry.require("value", entry.number("value", f64::MIN, f64::MAX)?)?,
        };
        let mut key = json!({ "time": time, "value": value });
        if let (Some(easing), Some(key)) = (entry.given("easing"), key.as_object_mut()) {
            key.insert("easing".into(), check_easing(*entry, easing)?);
        }
        keys.push(key);
    }
    let held = of.held.iter().find(|automation| automation.param == param);
    let id = match (held, keys.is_empty()) {
        (Some(held), true) => {
            edit.drop(of.owner, "automations", &held.id)?;
            None
        }
        (None, true) => None,
        (Some(held), false) => {
            edit.put(&held.id, "keys", Value::Array(keys))?;
            Some(held.id.clone())
        }
        (None, false) => Some(edit.add(of.owner, "automations", types::AUTOMATION, json!({ "param": param, "keys": keys }), None)?),
    };
    Ok(id.map_or_else(|| json!({}), |id| json!({ "id": typed(types::AUTOMATION, &id) })))
}

/// `"hold"`, or a cubic bezier whose times lie between the keys.
fn check_easing(entry: Params<'_>, easing: &Value) -> Result<Value> {
    let curve = easing.as_array().and_then(|curve| curve.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>());
    let good = easing == "hold" || matches!(curve.as_deref(), Some([x1, _, x2, _]) if (0.0..=1.0).contains(x1) && (0.0..=1.0).contains(x2));
    if good {
        Ok(easing.clone())
    } else {
        Err(entry.wrong("easing", "is \"hold\" or [x1, y1, x2, y2] with x1 and x2 from 0 to 1; left out, a straight line"))
    }
}
