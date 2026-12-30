//! The rules every song keeps, and the repair of one that does not: run after a file opens, after an
//! import of changes, an undo or a redo, and at the end of a merge. Commands refuse to break a rule;
//! two edits that are each fine can still break one together. A healthy song writes nothing.
//!
//! What is written depends only on the state, and every choice between equals goes by id, so two KDM
//! states that see the same song write the same repair.
//!
//! | Rule | Broken | Repair |
//! | --- | --- | --- |
//! | V1 | a list names an object there is not, or one a second time | drop the entry |
//! | V2 | an object nothing holds | delete it |
//! | V3 | no master, or several | add one; all but the one whose id sorts first become submixes |
//! | V4 | the master is not the last track | move it there |
//! | V5 | a master with an output, sends, clips or an instrument; a submix with clips or an instrument; an audio track with an instrument | remove them |
//! | V6 | an instrument track without an instrument | give it one |
//! | V7 | an output or a send that goes to a track that is no submix | the output goes to the master, the send is deleted |
//! | V8 | tracks that play into each other in a circle | the output of the track whose id sorts first goes to the master; without an output in the circle, its send is deleted |
//! | V9 | tempos and meters that cannot be played | sort them, keep the ones that can |
//! | V10 | a section off the bar lines; one that is not made of phrases of whole bars | move its start and its end to the nearest ones, one bar at least; give it the nearest phrase it is made of, or none |
//! | V11 | sections or clips of one track that overlap | the earlier one ends where the later starts; of two that start together, the one whose id sorts later is deleted |
//! | V12 | a number out of its range | the nearest in range |
//! | V13 | two automations of one object for one parameter, or keys out of order | keep the one whose id sorts first; sort the keys |
//! | V14 | a clip that names what its track does not play: a recording on an instrument track, a pattern on an audio track | take it away; delete a clip that then names nothing |
//! | V15 | an instrument with a recording that is no sampler | take it away |
//!
//! A clip of a pattern or a recording there is not, a sampler of a recording there is not, and an
//! output or a send to a track there is not, are kept: they make no sound and `music_check` reports
//! them, so the undo of the deletion brings all back.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use kition_kit::kdm::{ObjectId, Tx};
use kition_kit::session::Result;
use serde_json::{Value, json};

use kition_kit::kdm::tick::TICKS_PER_SECOND;

use crate::{BEATS_PER_QUARTER, Beat, MAX_BEATS, Meter, MusicMap, Tempo, master_fields, master_id, root_id, stored_map, types};

/// What an instrument track without an instrument gets.
pub const DEFAULT_INSTRUMENT: &str = "subtractive";

/// The one instrument that plays a recording.
pub const SAMPLER: &str = "sampler";

/// The longest a recording is, in ticks: 30 minutes.
pub const MAX_RECORDING: i64 = 30 * 60 * TICKS_PER_SECOND;

/// The softest a note is stored.
pub const MIN_VELOCITY: f64 = 1.0 / 127.0;

/// Of rule V12: type, field, least, most, whole, and what a value that is no number becomes (none: it is
/// optional).
type Range = (&'static str, &'static str, f64, f64, bool, Option<f64>);

struct Repair<'a, 'b> {
    tx: &'a mut Tx<'b>,
    /// What changed since the song was last healthy; none when that is not known.
    changed: Option<&'a BTreeSet<ObjectId>>,
    wrote: bool,
}

/// Runs the rules on the transaction's state; answers whether it wrote anything. `changed` names what
/// changed since the song was last healthy: a song has many notes, and only those are looked at one by
/// one.
pub fn repair(tx: &mut Tx<'_>, changed: Option<&BTreeSet<ObjectId>>) -> Result<bool> {
    if !tx.exists(&root_id()) {
        return Ok(false);
    }
    let mut repair = Repair { tx, changed, wrote: false };
    repair.holders()?;
    let tracks = repair.masters()?;
    repair.strips(&tracks)?;
    repair.routes(&tracks)?;
    let map = repair.map()?;
    repair.sections(&map)?;
    for track in &tracks {
        repair.apart(track, "clips")?;
    }
    repair.numbers()?;
    repair.automations()?;
    Ok(repair.wrote)
}

fn beat(value: &Value) -> i64 {
    value.as_i64().unwrap_or(0)
}

impl Repair<'_, '_> {
    fn get(&self, id: &ObjectId, field: &str) -> Value {
        self.tx.get(id, field).unwrap_or(Value::Null)
    }

    fn set(&mut self, id: &ObjectId, field: &str, value: Value) -> Result<()> {
        self.wrote = true;
        Ok(self.tx.set(id, field, value)?)
    }

    fn delete(&mut self, id: &ObjectId) -> Result<()> {
        self.wrote = true;
        Ok(self.tx.delete(id)?)
    }

    fn of_type(&self, ty: &str) -> Vec<ObjectId> {
        let mut ids = self.tx.objects_of_type(ty);
        ids.sort();
        ids
    }

    /// The objects of a type whose numbers may be out of range.
    fn to_check(&self, ty: &str) -> Vec<ObjectId> {
        match self.changed {
            Some(changed) if ty == types::NOTE => {
                changed.iter().filter(|id| self.tx.object_type(id).is_ok_and(|ty| ty == types::NOTE)).cloned().collect()
            }
            _ => self.of_type(ty),
        }
    }

    fn reference(&self, id: &ObjectId, field: &str) -> Option<ObjectId> {
        self.get(id, field).as_str().map(ObjectId::from_string)
    }

    fn kind(&self, track: &ObjectId) -> String {
        self.get(track, "kind").as_str().unwrap_or_default().to_owned()
    }

    /// Takes the entries `drop` names out of a list, and deletes what they name when `delete`.
    fn filter(&mut self, owner: &ObjectId, field: &str, drop: impl Fn(&Self, &ObjectId) -> bool, delete: bool) -> Result<()> {
        let items = self.tx.list_items(owner, field)?;
        let doomed: Vec<(usize, ObjectId)> = items.into_iter().enumerate().filter(|(_, id)| drop(self, id)).collect();
        for (index, id) in doomed.into_iter().rev() {
            self.wrote = true;
            self.tx.list_remove(owner, field, index)?;
            if delete && self.tx.exists(&id) {
                self.delete(&id)?;
            }
        }
        Ok(())
    }

    /// V1 and V2, from the song down, so that what a deleted object held goes with it.
    fn holders(&mut self) -> Result<()> {
        const HELD: [(&str, &[(&str, &str)]); 5] = [
            (types::SECTION, &[(types::SONG, "sections")]),
            (types::TRACK, &[(types::SONG, "tracks")]),
            (types::PATTERN, &[(types::SONG, "patterns")]),
            (types::RECORDING, &[(types::SONG, "recordings")]),
            (types::NOTE, &[(types::PATTERN, "notes")]),
        ];
        const IN_TRACKS: [(&str, &[(&str, &str)]); 4] = [
            (types::CLIP, &[(types::TRACK, "clips")]),
            (types::EFFECT, &[(types::TRACK, "effects")]),
            (types::SEND, &[(types::TRACK, "sends")]),
            (types::INSTRUMENT, &[(types::TRACK, "instrument")]),
        ];
        const AUTOMATED: [(&str, &[(&str, &str)]); 1] = [(
            types::AUTOMATION,
            &[(types::TRACK, "automations"), (types::INSTRUMENT, "automations"), (types::EFFECT, "automations"), (types::SEND, "automations")],
        )];
        for (ty, holders) in HELD.into_iter().chain(IN_TRACKS).chain(AUTOMATED) {
            let live: HashSet<ObjectId> = self.tx.objects_of_type(ty).into_iter().collect();
            let mut held: HashSet<ObjectId> = HashSet::with_capacity(live.len());
            for (holder, field) in holders {
                for owner in self.of_type(holder) {
                    if *field == "instrument" {
                        if let Some(id) = self.reference(&owner, field)
                            && (!live.contains(&id) || !held.insert(id))
                        {
                            self.set(&owner, field, Value::Null)?;
                        }
                        continue;
                    }
                    let items = self.tx.list_items(&owner, field)?;
                    let extra: Vec<usize> = items
                        .into_iter()
                        .enumerate()
                        .filter(|(_, id)| !live.contains(id) || !held.insert(id.clone()))
                        .map(|(index, _)| index)
                        .collect();
                    for index in extra.into_iter().rev() {
                        self.wrote = true;
                        self.tx.list_remove(&owner, field, index)?;
                    }
                }
            }
            let mut lost: Vec<ObjectId> = live.into_iter().filter(|id| !held.contains(id)).collect();
            lost.sort();
            for id in lost {
                self.delete(&id)?;
            }
        }
        Ok(())
    }

    /// V3 and V4. Answers the tracks.
    fn masters(&mut self) -> Result<Vec<ObjectId>> {
        let root = root_id();
        let tracks = self.tx.list_items(&root, "tracks")?;
        let mut masters: Vec<ObjectId> = tracks.iter().filter(|id| self.kind(id) == "master").cloned().collect();
        masters.sort();
        let mut masters = masters.into_iter();
        let master = match masters.next() {
            Some(master) => master,
            None => {
                self.wrote = true;
                // The id is taken only by a track that is no master: it becomes one.
                if self.tx.exists(&master_id()) {
                    self.set(&master_id(), "kind", json!("master"))?;
                } else {
                    self.tx.create_with_id(types::TRACK, &master_id(), master_fields())?;
                    self.tx.list_insert(&root, "tracks", tracks.len(), &master_id())?;
                }
                master_id()
            }
        };
        for other in masters {
            self.set(&other, "kind", json!("submix"))?;
        }
        let tracks = self.tx.list_items(&root, "tracks")?;
        let last = tracks.len().saturating_sub(1);
        if let Some(at) = tracks.iter().position(|id| *id == master).filter(|at| *at != last) {
            self.wrote = true;
            self.tx.list_move(&root, "tracks", at, last)?;
        }
        Ok(self.tx.list_items(&root, "tracks")?)
    }

    /// V5, V6, V14 and V15.
    fn strips(&mut self, tracks: &[ObjectId]) -> Result<()> {
        for track in tracks {
            let kind = self.kind(track);
            let instrument = self.reference(track, "instrument");
            if kind == "instrument" {
                self.plays(track, "pattern", "recording")?;
                if let Some(id) = &instrument
                    && self.get(id, "kind") != SAMPLER
                    && !self.get(id, "recording").is_null()
                {
                    self.set(id, "recording", Value::Null)?;
                }
                if instrument.is_none() {
                    let id = ObjectId::from_string(format!("{}-instrument", track.as_str()));
                    if !self.tx.exists(&id) {
                        self.tx.create_with_id(types::INSTRUMENT, &id, crate::fields(json!({ "kind": DEFAULT_INSTRUMENT })))?;
                    }
                    self.set(track, "instrument", json!(id.as_str()))?;
                }
                continue;
            }
            if let Some(instrument) = instrument {
                self.set(track, "instrument", Value::Null)?;
                self.delete(&instrument)?;
            }
            if kind == "audio" {
                self.plays(track, "recording", "pattern")?;
                continue;
            }
            self.filter(track, "clips", |_, _| true, true)?;
            if kind == "master" {
                self.filter(track, "sends", |_, _| true, true)?;
                if !self.get(track, "output").is_null() {
                    self.set(track, "output", Value::Null)?;
                }
            }
        }
        Ok(())
    }

    /// V14: the clips of a track name what the field `own` says, and nothing in `other`.
    fn plays(&mut self, track: &ObjectId, own: &str, other: &str) -> Result<()> {
        for clip in self.tx.list_items(track, "clips")? {
            if !self.get(&clip, own).is_null() && !self.get(&clip, other).is_null() {
                self.set(&clip, other, Value::Null)?;
            }
        }
        self.filter(track, "clips", |repair, clip| repair.get(clip, own).is_null(), true)
    }

    /// V7 and V8.
    fn routes(&mut self, tracks: &[ObjectId]) -> Result<()> {
        let submixes: BTreeSet<ObjectId> = tracks.iter().filter(|id| self.kind(id) == "submix").cloned().collect();
        let wrong = |repair: &Self, to: Option<ObjectId>| to.is_some_and(|to| repair.tx.exists(&to) && !submixes.contains(&to));
        for track in tracks {
            if wrong(self, self.reference(track, "output")) {
                self.set(track, "output", Value::Null)?;
            }
            self.filter(track, "sends", |repair, send| wrong(repair, repair.reference(send, "submix")), true)?;
        }
        // Only submixes are played into, so a circle is made of submixes.
        while let Some(circle) = self.circle(&submixes)? {
            let inside: BTreeSet<ObjectId> = circle.iter().cloned().collect();
            let goes_in = |repair: &Self, id: &ObjectId, field: &str| repair.reference(id, field).is_some_and(|to| inside.contains(&to));
            if let Some(track) = inside.iter().find(|id| goes_in(self, id, "output")) {
                self.set(track, "output", Value::Null)?;
            } else if let Some(track) = inside.first() {
                self.filter(track, "sends", |repair, send| goes_in(repair, send, "submix"), true)?;
            }
        }
        Ok(())
    }

    /// Submixes that play into each other in a circle, when there are any.
    fn circle(&self, submixes: &BTreeSet<ObjectId>) -> Result<Option<Vec<ObjectId>>> {
        let mut into: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        for track in submixes {
            let sends = self.tx.list_items(track, "sends")?;
            let targets = sends.iter().filter_map(|send| self.reference(send, "submix")).chain(self.reference(track, "output"));
            into.insert(track.clone(), targets.filter(|to| submixes.contains(to)).collect());
        }
        Ok(find_circle(&into))
    }

    /// V9. Answers the map the song then has.
    fn map(&mut self) -> Result<MusicMap> {
        let stored = self.get(&root_id(), "map");
        if let Ok(map) = MusicMap::from_value(&stored) {
            if !map.sections.is_empty() {
                self.set(&root_id(), "map", stored_map(&map))?;
            }
            return Ok(map);
        }
        let map = playable(&stored);
        self.set(&root_id(), "map", stored_map(&map))?;
        Ok(map)
    }

    /// V10 and V11 for sections.
    fn sections(&mut self, map: &MusicMap) -> Result<()> {
        for id in self.of_type(types::SECTION) {
            let (start, duration) = (beat(&self.get(&id, "start")), beat(&self.get(&id, "duration")));
            let from = bar_near(map, start.max(0));
            let mut to = bar_near(map, start.saturating_add(duration).clamp(0, MAX_BEATS));
            if to <= from {
                to = from + map.meter_at_units(from).bar();
            }
            if from != start {
                self.set(&id, "start", json!(from))?;
            }
            if to - from != duration {
                self.set(&id, "duration", json!(to - from))?;
            }
        }
        self.apart(&root_id(), "sections")?;
        // Now that they are as long as they stay.
        for id in self.tx.list_items(&root_id(), "sections")? {
            let Some(length) = self.get(&id, "phrase").as_i64() else { continue };
            let (start, duration) = (beat(&self.get(&id, "start")), beat(&self.get(&id, "duration")));
            if !are_phrases(map, start, duration, length) {
                self.set(&id, "phrase", json!(phrase_near(map, start, duration, length)))?;
            }
        }
        Ok(())
    }

    /// V11: what a list holds, one after another in time.
    fn apart(&mut self, owner: &ObjectId, field: &str) -> Result<()> {
        let mut items: Vec<(i64, ObjectId)> = Vec::new();
        let mut empty = BTreeSet::new();
        for id in self.tx.list_items(owner, field)? {
            let start = beat(&self.get(&id, "start"));
            if start < 0 {
                self.set(&id, "start", json!(0))?;
            }
            if beat(&self.get(&id, "duration")) <= 0 {
                empty.insert(id);
            } else {
                items.push((start.max(0), id));
            }
        }
        items.sort();
        let mut kept: Option<(i64, ObjectId)> = None;
        for (start, id) in items {
            if let Some((before, earlier)) = &kept {
                if *before == start {
                    empty.insert(id);
                    continue;
                }
                if before + beat(&self.get(earlier, "duration")) > start {
                    let earlier = earlier.clone();
                    self.set(&earlier, "duration", json!(start - before))?;
                }
            }
            kept = Some((start, id));
        }
        self.filter(owner, field, |_, id| empty.contains(id), true)
    }

    /// V12.
    fn numbers(&mut self) -> Result<()> {
        const RANGES: [Range; 18] = [
            (types::SONG, "swing", 0.0, 1.0, false, Some(0.0)),
            (types::TRACK, "volume", -96.0, 15.0, false, Some(0.0)),
            (types::TRACK, "pan", -1.0, 1.0, false, Some(0.0)),
            (types::EFFECT, "mix", 0.0, 1.0, false, Some(1.0)),
            (types::SEND, "level", -96.0, 15.0, false, Some(0.0)),
            (types::PATTERN, "duration", 1.0, MAX_BEATS as f64, true, Some(4.0 * BEATS_PER_QUARTER as f64)),
            (types::PATTERN, "swing", 0.0, 1.0, false, None),
            (types::CLIP, "start", 0.0, MAX_BEATS as f64, true, Some(0.0)),
            (types::CLIP, "sourceIn", 0.0, MAX_BEATS as f64, true, Some(0.0)),
            (types::CLIP, "gain", -96.0, 15.0, false, None),
            (types::CLIP, "fadeIn", 0.0, MAX_BEATS as f64, true, None),
            (types::CLIP, "fadeOut", 0.0, MAX_BEATS as f64, true, None),
            (types::NOTE, "start", 0.0, MAX_BEATS as f64, true, Some(0.0)),
            (types::NOTE, "duration", 1.0, MAX_BEATS as f64, true, Some(1.0)),
            (types::NOTE, "pitch", 0.0, 127.0, true, Some(60.0)),
            (types::NOTE, "velocity", MIN_VELOCITY, 1.0, false, Some(0.8)),
            (types::RECORDING, "duration", 1.0, MAX_RECORDING as f64, true, Some(1.0)),
            (types::SONG, "sampleRate", 44_100.0, 48_000.0, true, Some(48_000.0)),
        ];
        let mut of_type: BTreeMap<&str, Vec<ObjectId>> = BTreeMap::new();
        for (ty, field, least, most, whole, missing) in RANGES {
            let ids = of_type.entry(ty).or_insert_with(|| self.to_check(ty)).clone();
            for id in ids {
                let value = self.get(&id, field);
                let held = value.as_f64();
                let good = match held {
                    Some(number) if field == "sampleRate" => (if number == least || number == most { number } else { 48_000.0 }).into(),
                    Some(number) => Some(if whole { number.round() } else { number }.clamp(least, most)),
                    None if value.is_null() && missing.is_none() => None,
                    None => missing,
                };
                if good != held {
                    let good = good.map_or(Value::Null, |good| if whole { json!(good as i64) } else { json!(good) });
                    self.set(&id, field, good)?;
                }
            }
        }
        Ok(())
    }

    /// V13.
    fn automations(&mut self) -> Result<()> {
        for ty in [types::TRACK, types::INSTRUMENT, types::EFFECT, types::SEND] {
            for owner in self.of_type(ty) {
                let mut first: BTreeMap<String, ObjectId> = BTreeMap::new();
                let items = self.tx.list_items(&owner, "automations")?;
                for id in &items {
                    let param = self.get(id, "param").as_str().unwrap_or_default().to_owned();
                    let kept = first.entry(param).or_insert_with(|| id.clone());
                    if *id < *kept {
                        *kept = id.clone();
                    }
                }
                let kept: BTreeSet<ObjectId> = first.into_values().collect();
                if kept.len() < items.len() {
                    self.filter(&owner, "automations", |_, id| !kept.contains(id), true)?;
                }
                for id in kept {
                    let keys = self.get(&id, "keys");
                    let sorted = sorted_keys(&keys);
                    if sorted != keys {
                        self.set(&id, "keys", sorted)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// The keys that can be read, in increasing time; of two at one time, the later in the list.
fn sorted_keys(keys: &Value) -> Value {
    let mut by_time: BTreeMap<i64, &Value> = BTreeMap::new();
    for key in keys.as_array().into_iter().flatten() {
        if let Some(time) = key.get("time").and_then(Value::as_i64)
            && (0..=MAX_BEATS).contains(&time)
            && key.get("value").and_then(Value::as_f64).is_some()
        {
            by_time.insert(time, key);
        }
    }
    Value::Array(by_time.into_values().cloned().collect())
}

/// Tracks that play into each other in a circle: `into` names what each plays into.
pub fn find_circle(into: &BTreeMap<ObjectId, Vec<ObjectId>>) -> Option<Vec<ObjectId>> {
    let mut done: BTreeSet<&ObjectId> = BTreeSet::new();
    for start in into.keys() {
        // The way from `start`, each with the place of the next one to follow.
        let mut way: Vec<(&ObjectId, usize)> = vec![(start, 0)];
        while let Some((at, next)) = way.last_mut() {
            let Some(to) = into.get(*at).and_then(|targets| targets.get(*next)).filter(|_| !done.contains(*at)) else {
                done.insert(at);
                way.pop();
                continue;
            };
            *next += 1;
            if let Some(from) = way.iter().position(|(id, _)| *id == to) {
                return Some(way.into_iter().skip(from).map(|(id, _)| id.clone()).collect());
            }
            if !done.contains(to) {
                way.push((to, 0));
            }
        }
    }
    None
}

/// Whether a section is made of whole phrases: each of them ends on a bar line of `map`, whatever bars it has.
pub fn are_phrases(map: &MusicMap, start: i64, duration: i64, phrase: i64) -> bool {
    if phrase <= 0 || duration <= 0 || duration % phrase != 0 {
        return false;
    }
    let mut meters = map.meters.iter().peekable();
    let mut meter = map.meter_at_units(start);
    (1..=duration / phrase).all(|nth| {
        let end = start + nth * phrase;
        while let Some(next) = meters.next_if(|next| next.start.units() <= end) {
            meter = *next;
        }
        (end - meter.start.units()) % meter.bar() == 0
    })
}

/// The phrase nearest to `length` that a section is made of; of two as near, the shorter. `None` when it does not end
/// on a bar line itself.
fn phrase_near(map: &MusicMap, start: i64, duration: i64, length: i64) -> Option<i64> {
    let changes = map.meters.iter().skip(1).map(|next| next.start.units()).chain([i64::MAX]);
    let lines = map.meters.iter().zip(changes).flat_map(|(meter, change)| {
        let (from, bar) = (meter.start.units(), meter.bar());
        let first = from + (start - from).max(0) / bar * bar;
        (first..change.min(start + duration + 1)).step_by(usize::try_from(bar).unwrap_or(1))
    });
    let phrases = lines.map(|line| line - start).filter(|phrase| are_phrases(map, start, duration, *phrase));
    phrases.min_by_key(|phrase| (phrase.abs_diff(length), *phrase))
}

/// The bar line nearest to `at`; from the middle of a bar, the next one.
fn bar_near(map: &MusicMap, at: i64) -> i64 {
    let meter = map.meter_at_units(at);
    let bar = meter.bar();
    let into = (at - meter.start.units()).rem_euclid(bar);
    if into * 2 >= bar && into > 0 { at - into + bar } else { at - into }
}

trait MeterAt {
    fn meter_at_units(&self, at: i64) -> Meter;
}

impl MeterAt for MusicMap {
    fn meter_at_units(&self, at: i64) -> Meter {
        self.meters.iter().rev().find(|meter| meter.start.units() <= at).copied().unwrap_or(Meter { start: Beat::ZERO, numerator: 4, denominator: 4 })
    }
}

/// The tempos and meters of `stored` that can be played.
fn playable(stored: &Value) -> MusicMap {
    let entries = |field: &str| {
        let mut by_start: BTreeMap<i64, Value> = BTreeMap::new();
        for entry in stored.get(field).and_then(Value::as_array).into_iter().flatten() {
            if let Some(start) = entry.get("start").and_then(Value::as_i64)
                && start <= MAX_BEATS
            {
                by_start.entry(start.max(0)).or_insert_with(|| entry.clone());
            }
        }
        by_start
    };
    let at = |units: i64| Beat::new(units).unwrap_or_default();
    let mut map = MusicMap { tempos: Vec::new(), meters: Vec::new(), sections: Vec::new() };
    for (start, entry) in entries("tempos") {
        if let Some(bpm) = entry.get("bpm").and_then(Value::as_f64) {
            let milli_bpm = (bpm.clamp(20.0, 400.0) * 1_000.0).round() as u32;
            map.tempos.push(Tempo { start: at(start), milli_bpm, ramp: entry.get("ramp").and_then(Value::as_bool).unwrap_or(false) });
        }
    }
    for (start, entry) in entries("meters") {
        let part = |field: &str| entry.get(field).and_then(Value::as_u64).and_then(|part| u8::try_from(part).ok());
        let (Some(numerator), Some(denominator)) = (part("numerator"), part("denominator")) else { continue };
        let start = if map.meters.is_empty() { 0 } else { start };
        map.meters.push(Meter { start: at(start), numerator, denominator });
        let alone = MusicMap { meters: map.meters.clone(), ..MusicMap::default() };
        if alone.check().is_err() {
            map.meters.pop();
        }
    }
    let default = MusicMap::default();
    match map.tempos.first_mut() {
        Some(first) => first.start = Beat::ZERO,
        None => map.tempos = default.tempos.clone(),
    }
    if let Some(last) = map.tempos.last_mut() {
        last.ramp = false;
    }
    if map.meters.is_empty() {
        map.meters = default.meters.clone();
    }
    if map.check().is_ok() { map } else { default }
}
