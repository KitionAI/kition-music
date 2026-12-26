//! What is read of a song: its structure, a pattern's notes, the sounds there are.

use std::collections::BTreeMap;

use kition_kit::kdm::ObjectId;
use kition_kit::kdm::beat::BEATS_PER_QUARTER;
use kition_kit::kdm::music_map::Timing;
use kition_kit::kdm::tick::{MAX_TICKS, Tick};
use kition_music_kdm::{Automation, Beat, MusicMap, SongModel, stored_map, types};
use serde_json::{Map, Value, json};

use crate::params::{Params, Result, missing, not_found, typed};
use crate::recordings::users as users_of;
use crate::sounds::{Family, all};
use crate::timeline::keys_value;

/// The most notes `pattern.get` answers at once.
pub const MAX_READ: usize = 2_000;

/// How long the music is up to `end`: in seconds (ticks) and in bars begun.
pub fn length(map: &MusicMap, end: Beat) -> Value {
    json!({ "duration": ticks(map.timing().ok().as_ref(), end), "bars": bars(map, end) })
}

/// A song that lasts longer than there is a time for is told as that long; `music_check` says so.
fn ticks(timing: Option<&Timing>, at: Beat) -> i64 {
    timing.and_then(|timing| timing.tick_at(at).ok()).map_or(MAX_TICKS, Tick::ticks)
}

fn bars(map: &MusicMap, end: Beat) -> i64 {
    let last = map.position(end);
    last.bar - i64::from(map.is_bar_line(end))
}

/// An object without the members that say nothing.
fn said<const N: usize>(members: [(&str, Value); N]) -> Value {
    let empty = |value: &Value| {
        value.is_null() || *value == json!(false) || value.as_array().is_some_and(Vec::is_empty) || value.as_object().is_some_and(Map::is_empty)
    };
    Value::Object(members.into_iter().filter(|(_, value)| !empty(value)).map(|(name, value)| (name.to_owned(), value)).collect())
}

fn automations(of: &[Automation]) -> Value {
    of.iter()
        .map(|automation| json!({ "id": typed(types::AUTOMATION, &automation.id), "param": automation.param, "keys": keys_value(&automation.keys) }))
        .collect()
}

fn reference(ty: &str, id: Option<&ObjectId>) -> Value {
    id.map_or(Value::Null, |id| typed(ty, id))
}

/// The structure of the song: everything but the notes, which `pattern.get` reads.
pub fn song(model: &SongModel) -> Value {
    let end = model.end();
    let mut users: BTreeMap<&ObjectId, usize> = BTreeMap::new();
    for pattern in model.tracks.iter().flat_map(|track| &track.clips).filter_map(|clip| clip.pattern.as_ref()) {
        *users.entry(pattern).or_default() += 1;
    }
    let recordings: Vec<Value> = model
        .recordings
        .iter()
        .map(|recording| {
            let (clips, samplers) = users_of(model, &recording.id);
            json!({
                "id": typed(types::RECORDING, &recording.id),
                "name": recording.name,
                "asset": recording.asset,
                "duration": recording.duration.ticks(),
                "clips": clips.len(),
                "samplers": samplers.len(),
            })
        })
        .collect();
    let map = stored_map(&model.map);
    let timing = model.map.timing().ok();
    let sections: Vec<Value> = model
        .sections
        .iter()
        .map(|section| {
            said([
                ("id", typed(types::SECTION, &section.id)),
                ("name", json!(section.name)),
                ("start", json!(section.start.units())),
                ("duration", json!(section.duration.units())),
                ("bar", json!(model.map.position(section.start).bar)),
                ("time", json!(ticks(timing.as_ref(), section.start))),
                ("color", json!(section.color)),
                ("fit", json!(if section.repeats { "repeat" } else { "fixed" })),
                ("phrase", json!(section.phrase.map(Beat::units))),
            ])
        })
        .collect();
    let tracks: Vec<Value> = model.tracks.iter().map(track).collect();
    let patterns: Vec<Value> = model
        .patterns()
        .iter()
        .map(|pattern| {
            said([
                ("id", typed(types::PATTERN, &pattern.id)),
                ("name", json!(pattern.name)),
                ("duration", json!(pattern.duration.units())),
                ("swing", json!(pattern.swing)),
                ("notes", json!(pattern.notes.len())),
                ("lowest", json!(pattern.notes.iter().map(|note| note.pitch).min())),
                ("highest", json!(pattern.notes.iter().map(|note| note.pitch).max())),
                ("clips", json!(users.get(&pattern.id).copied().unwrap_or(0))),
            ])
        })
        .collect();
    let mut out = said([
        ("name", json!(model.name)),
        ("tonic", json!(model.tonic)),
        ("scale", json!(model.scale)),
        ("swing", json!(model.swing)),
        ("swingGrid", json!(if model.swing_sixteenths { "sixteenth" } else { "eighth" })),
        ("sampleRate", json!(model.sample_rate)),
        ("end", json!(end.units())),
        ("duration", json!(ticks(timing.as_ref(), end))),
        ("bars", json!(bars(&model.map, end))),
        ("tempos", map.get("tempos").cloned().unwrap_or_default()),
        ("meters", map.get("meters").cloned().unwrap_or_default()),
    ]);
    if let Some(fields) = out.as_object_mut() {
        fields.insert("sections".into(), Value::Array(sections));
        fields.insert("tracks".into(), Value::Array(tracks));
        fields.insert("patterns".into(), Value::Array(patterns));
        fields.insert("recordings".into(), Value::Array(recordings));
    }
    out
}

fn track(track: &kition_music_kdm::Track) -> Value {
    let effects: Vec<Value> = track
        .effects
        .iter()
        .map(|effect| {
            let mut out = said([
                ("id", typed(types::EFFECT, &effect.id)),
                ("kind", json!(effect.kind)),
                ("mix", json!(effect.mix)),
                ("params", json!(effect.params)),
                ("automations", automations(&effect.automations)),
            ]);
            if let Some(fields) = out.as_object_mut() {
                fields.insert("enabled".into(), json!(effect.enabled));
            }
            out
        })
        .collect();
    let sends: Vec<Value> = track
        .sends
        .iter()
        .map(|send| {
            said([
                ("id", typed(types::SEND, &send.id)),
                ("submix", reference(types::TRACK, send.submix.as_ref())),
                ("level", json!(send.level)),
                ("preFader", json!(send.pre_fader)),
                ("automations", automations(&send.automations)),
            ])
        })
        .collect();
    let clips: Vec<Value> = track
        .clips
        .iter()
        .map(|clip| {
            let some = |units: i64| if units == 0 { Value::Null } else { json!(units) };
            said([
                ("id", typed(types::CLIP, &clip.id)),
                ("start", json!(clip.start.units())),
                ("duration", json!(clip.duration.units())),
                ("pattern", reference(types::PATTERN, clip.pattern.as_ref())),
                ("recording", reference(types::RECORDING, clip.recording.as_ref())),
                ("sourceIn", some(clip.source_in.units())),
                ("gain", if clip.gain == 0.0 { Value::Null } else { json!(clip.gain) }),
                ("fadeIn", some(clip.fade_in.units())),
                ("fadeOut", some(clip.fade_out.units())),
                ("muted", json!(clip.muted)),
            ])
        })
        .collect();
    let instrument = track.instrument.as_ref().map(|instrument| {
        said([
            ("id", typed(types::INSTRUMENT, &instrument.id)),
            ("kind", json!(instrument.kind)),
            ("preset", json!(instrument.preset)),
            ("recording", reference(types::RECORDING, instrument.recording.as_ref())),
            ("params", json!(instrument.params)),
            ("automations", automations(&instrument.automations)),
        ])
    });
    said([
        ("id", typed(types::TRACK, &track.id)),
        ("name", json!(track.name)),
        ("kind", json!(track.kind.word())),
        ("color", json!(track.color)),
        ("volume", json!(track.volume)),
        ("pan", json!(track.pan)),
        ("muted", json!(track.muted)),
        ("solo", json!(track.solo)),
        ("output", reference(types::TRACK, track.output.as_ref())),
        ("instrument", json!(instrument)),
        ("effects", json!(effects)),
        ("sends", json!(sends)),
        ("automations", automations(&track.automations)),
        ("clips", json!(clips)),
    ])
}

/// `pattern.get {id, start?, duration?, offset?, limit?}`: the notes that start in a stretch of the
/// pattern, in the order they start, a page at a time.
pub fn pattern(model: &SongModel, given: Params<'_>) -> Result<Value> {
    let id = given.id("id")?;
    let pattern = model.pattern(&id).ok_or_else(|| missing(types::PATTERN, &id))?;
    let from = given.position("start")?.unwrap_or(0);
    let to = given.length("duration")?.map_or(i64::MAX, |duration| from + duration);
    let offset = given.whole("offset", 0, i64::MAX)?.unwrap_or(0) as usize;
    let limit = given.whole("limit", 1, MAX_READ as i64)?.unwrap_or(MAX_READ as i64) as usize;
    let chosen: Vec<_> = pattern.notes.iter().filter(|note| (from..to).contains(&note.start.units())).collect();
    let notes: Vec<Value> = chosen
        .iter()
        .skip(offset)
        .take(limit)
        .map(|note| {
            let mut out = said([
                ("id", typed(types::NOTE, &note.id)),
                ("duration", json!(note.duration.units())),
                ("pitch", json!(note.pitch)),
                ("velocity", json!(note.velocity)),
                ("muted", json!(note.muted)),
            ]);
            if let Some(fields) = out.as_object_mut() {
                fields.insert("start".into(), json!(note.start.units()));
            }
            out
        })
        .collect();
    let next = offset + notes.len();
    let mut out = json!({ "id": typed(types::PATTERN, &pattern.id), "name": pattern.name, "duration": pattern.duration.units(), "total": chosen.len(), "notes": notes });
    if let (true, Some(fields)) = (next < chosen.len(), out.as_object_mut()) {
        fields.insert("nextOffset".into(), json!(next));
    }
    Ok(out)
}

/// `page`, what [`pattern`] answers from note `offset` on, with no more notes than a caller of the
/// kit's tools is given of one answer ([`kition_kit::paging`]): they cut a longer one, and its
/// `nextOffset` would pass over the notes cut off.
pub fn fit_page(page: &mut Value, offset: usize) {
    let Some(notes) = page.get_mut("notes").map(Value::take) else { return };
    let Value::Array(mut notes) = notes else { return };
    page["nextOffset"] = json!(offset + notes.len());
    // The caller reads places and lengths in quarter notes, which can take more room than the units here.
    let read: Vec<Value> = notes
        .iter()
        .map(|note| {
            let mut note = note.clone();
            for place in ["start", "duration"] {
                if let Some(value) = note.get_mut(place) {
                    *value = json!(value.as_f64().unwrap_or_default() / BEATS_PER_QUARTER as f64);
                }
            }
            note
        })
        .collect();
    notes.truncate(kition_kit::paging::fitting(page, &read));
    let (next, total) = (offset + notes.len(), page["total"].as_u64().unwrap_or_default());
    page["notes"] = Value::Array(notes);
    if let Some(page) = page.as_object_mut() {
        if (next as u64) < total {
            page.insert("nextOffset".into(), json!(next))
        } else {
            page.remove("nextOffset")
        };
    }
}

/// `preset.list {family?, kind?}`: the instruments and the effects there are, or one with its parameters.
pub fn presets(given: Params<'_>) -> Result<Value> {
    let family = given.word("family", &["instrument", "effect"])?;
    let kind = given.opt_text("kind")?;
    let mut out = Map::new();
    for (word, name, of) in [("instrument", "instruments", Family::Instrument), ("effect", "effects", Family::Effect)] {
        if family.is_none_or(|family| family == word) {
            let sounds: Vec<Value> = match kind {
                Some(kind) => all(of).iter().filter(|sound| sound.kind == kind).map(crate::sounds::Sound::describe).collect(),
                None => all(of).iter().map(crate::sounds::Sound::brief).collect(),
            };
            out.insert(name.into(), Value::Array(sounds));
        }
    }
    if kind.is_some() && out.values().all(|sounds| sounds.as_array().is_some_and(Vec::is_empty)) {
        return Err(not_found(format!("no instrument or effect {}", kind.unwrap_or_default())));
    }
    Ok(Value::Object(out))
}
