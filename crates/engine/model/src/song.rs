//! The song itself, its tempos and meters, and its sections.

use kition_music_kdm::{BEATS_PER_QUARTER, MusicMap, Section, root_id, stored_map, types};
use serde_json::{Value, json};

use crate::params::{Params, Result, invalid, missing, typed};
use crate::timeline::{self, Span};
use crate::{Edit, read};

pub const TONICS: &[&str] =
    &["c", "cSharp", "dFlat", "d", "dSharp", "eFlat", "e", "f", "fSharp", "gFlat", "g", "gSharp", "aFlat", "a", "aSharp", "bFlat", "b"];
pub const SCALES: &[&str] = &[
    "major",
    "minor",
    "harmonicMinor",
    "melodicMinor",
    "dorian",
    "phrygian",
    "lydian",
    "mixolydian",
    "locrian",
    "majorPentatonic",
    "minorPentatonic",
    "blues",
];

/// The most tempos, and the most meters, a song has.
pub(crate) const MAX_MAP: usize = 1_000;

pub fn set(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let root = root_id();
    for (field, words) in [("tonic", TONICS), ("scale", SCALES), ("swingGrid", &["eighth", "sixteenth"])] {
        if let Some(word) = given.word(field, words)? {
            edit.put(&root, field, json!(word))?;
        } else if given.cleared(field) && field != "swingGrid" {
            edit.put(&root, field, Value::Null)?;
        }
    }
    if let Some(swing) = given.number("swing", 0.0, 1.0)? {
        edit.put(&root, "swing", json!(swing))?;
    }
    if let Some(rate) = given.whole("sampleRate", 0, i64::MAX)? {
        if rate != 44_100 && rate != 48_000 {
            return Err(given.wrong("sampleRate", format!("is {rate}: it is 44100 or 48000")));
        }
        edit.put(&root, "sampleRate", json!(rate))?;
    }
    Ok(json!({}))
}

pub fn rename(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    edit.put(&root_id(), "name", json!(given.title("name")?))?;
    Ok(json!({}))
}

pub fn set_tempo(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    set_map(edit, given, "tempos")
}

pub fn set_meter(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    set_map(edit, given, "meters")
}

/// Writes the tempos or the meters, whole, and answers how long the song then is.
fn set_map(edit: &mut Edit<'_, '_>, given: Params<'_>, part: &str) -> Result<Value> {
    let entries = given.require(part, given.objects(part, usize::MAX)?)?;
    // A song that has more, as two people may make one, is still changed and made to have fewer.
    let had = if part == "tempos" { edit.model.map.tempos.len() } else { edit.model.map.meters.len() };
    if entries.len() > MAX_MAP.max(had) {
        return Err(given.wrong(part, format!("holds {}: a song has at most {MAX_MAP} {part}", entries.len())));
    }
    let known: &[&str] = if part == "tempos" { &["start", "bpm", "ramp"] } else { &["start", "numerator", "denominator"] };
    for entry in &entries {
        entry.only(known)?;
    }
    let mut stored = stored_map(&edit.model.map);
    if let (Some(map), Some(list)) = (stored.as_object_mut(), given.given(part)) {
        map.insert(part.into(), list.clone());
    }
    let map = MusicMap::from_value(&stored).map_err(|why| invalid(format!("`{part}`: {why}")))?;
    if part == "meters" {
        check_sections(&map, &edit.model.sections).map_err(|why| invalid(format!("`meters` {why}")))?;
    }
    edit.put(&root_id(), "map", stored_map(&map))?;
    Ok(read::length(&map, edit.model.end()))
}

/// Whether both ends lie on bar lines, or what is wrong with the one that does not.
pub(crate) fn on_bar_lines(map: &MusicMap, start: i64, end: i64) -> std::result::Result<(), String> {
    for (what, at) in [("start", start), ("end", end)] {
        let beat = kition_music_kdm::Beat::new(at)?;
        if !map.is_bar_line(beat) {
            let bar = map.position(beat);
            let near = bar_line_before(map, at);
            let next = near + timeline::meter_at(map, beat).bar();
            return Err(format!("its {what}, {}, is inside bar {}, which goes from {} to {}", quarters(at), bar.bar, quarters(near), quarters(next)));
        }
    }
    Ok(())
}

/// Whether every section still lies on bar lines under `map`, and is made of phrases of whole bars.
pub(crate) fn check_sections(map: &MusicMap, sections: &[Section]) -> std::result::Result<(), String> {
    sections.iter().try_for_each(|section| {
        let (start, duration) = (section.start.units(), section.duration.units());
        on_bar_lines(map, start, start + duration)
            .map_err(|why| format!("would leave the section {:?} off its bar lines ({why}): move or delete the section first", section.name))?;
        let Some(phrase) = section.phrase.map(kition_music_kdm::Beat::units) else { return Ok(()) };
        let bar = bar_at(map, start);
        if are_phrases(bar, duration, phrase) {
            return Ok(());
        }
        Err(format!(
            "would leave the section {:?} with phrases of {}, which are not whole bars of {}: give it another `phrase`, or null for none, with section.set first",
            section.name,
            quarters(phrase),
            quarters(bar)
        ))
    })
}

/// How long a bar is at a place.
fn bar_at(map: &MusicMap, start: i64) -> i64 {
    kition_music_kdm::Beat::new(start).map_or(1, |beat| timeline::meter_at(map, beat).bar())
}

/// Whether `duration` is made of phrases of whole bars.
fn are_phrases(bar: i64, duration: i64, phrase: i64) -> bool {
    phrase > 0 && phrase % bar == 0 && phrase <= duration && duration % phrase == 0
}

pub(crate) fn bar_line_before(map: &MusicMap, at: i64) -> i64 {
    let meter = kition_music_kdm::Beat::new(at).map(|beat| timeline::meter_at(map, beat));
    meter.map_or(at, |meter| at - (at - meter.start.units()).rem_euclid(meter.bar()))
}

/// Beat units as an agent writes them.
pub(crate) fn quarters(units: i64) -> String {
    kition_music_kdm::Beat::new(units).map_or_else(|_| (units / BEATS_PER_QUARTER).to_string(), kition_music_kdm::Beat::quarters_text)
}

/// Whether a section from `start` to `end` lies on bar lines and beside the others.
fn check_place(edit: &Edit<'_, '_>, own: Option<&Section>, start: i64, end: i64) -> Result<()> {
    on_bar_lines(&edit.model.map, start, end).map_err(|why| invalid(format!("a section lies on bar lines: {why}")))?;
    let over = edit.model.sections.iter().filter(|other| own.is_none_or(|own| own.id != other.id)).find(|other| {
        let (from, to) = (other.start.units(), other.start.units() + other.duration.units());
        start < to && from < end
    });
    match over {
        Some(other) => Err(invalid(format!(
            "it would lie over the section {:?}, which goes from {} to {}",
            other.name,
            quarters(other.start.units()),
            quarters(other.start.units() + other.duration.units())
        ))),
        None => Ok(()),
    }
}

fn check_phrase(given: Params<'_>, map: &MusicMap, start: i64, duration: i64, phrase: i64) -> Result<()> {
    let bar = bar_at(map, start);
    if !are_phrases(bar, duration, phrase) {
        return Err(given.wrong(
            "phrase",
            format!(
                "is {}: it is whole bars ({} each), and the section, {}, is made of whole phrases",
                quarters(phrase),
                quarters(bar),
                quarters(duration)
            ),
        ));
    }
    Ok(())
}

pub fn add_section(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let name = given.title("name")?;
    let start = given.require("start", given.position("start")?)?;
    let duration = given.require("duration", given.length("duration")?)?;
    check_place(edit, None, start, start + duration)?;
    let mut fields =
        json!({ "name": name, "start": start, "duration": duration, "fit": given.word("fit", &["fixed", "repeat"])?.unwrap_or("fixed") });
    if let (Some(phrase), Some(fields)) = (given.length("phrase")?, fields.as_object_mut()) {
        check_phrase(given, &edit.model.map, start, duration, phrase)?;
        fields.insert("phrase".into(), json!(phrase));
    }
    if let (Some(color), Some(fields)) = (given.color("color")?, fields.as_object_mut()) {
        fields.insert("color".into(), color);
    }
    let id = edit.add(&root_id(), "sections", types::SECTION, fields, None)?;
    Ok(json!({ "id": typed(types::SECTION, &id) }))
}

fn section<'a>(edit: &Edit<'a, '_>, given: Params<'_>) -> Result<&'a Section> {
    let id = given.id("id")?;
    edit.model.section(&id).ok_or_else(|| missing(types::SECTION, &id))
}

pub fn set_section(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let section = section(edit, given)?;
    let start = given.position("start")?.unwrap_or(section.start.units());
    let duration = given.length("duration")?.unwrap_or(section.duration.units());
    check_place(edit, Some(section), start, start + duration)?;
    let phrase = if given.cleared("phrase") { None } else { given.length("phrase")?.or(section.phrase.map(|phrase| phrase.units())) };
    if let Some(phrase) = phrase {
        check_phrase(given, &edit.model.map, start, duration, phrase)?;
    }
    edit.put(&section.id, "start", json!(start))?;
    edit.put(&section.id, "duration", json!(duration))?;
    edit.put(&section.id, "phrase", json!(phrase))?;
    if let Some(fit) = given.word("fit", &["fixed", "repeat"])? {
        edit.put(&section.id, "fit", json!(fit))?;
    }
    set_color(edit, given, &section.id)?;
    Ok(json!({}))
}

pub(crate) fn set_color(edit: &mut Edit<'_, '_>, given: Params<'_>, id: &kition_kit::kdm::ObjectId) -> Result<()> {
    if let Some(color) = given.color("color")? {
        edit.put(id, "color", color)?;
    } else if given.cleared("color") {
        edit.put(id, "color", Value::Null)?;
    }
    Ok(())
}

pub fn rename_section(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let section = section(edit, given)?;
    edit.put(&section.id, "name", json!(given.title("name")?))?;
    Ok(json!({}))
}

/// `section.move {id, before?}`: the section with all that plays in it goes before another one, or
/// to the end; what lay between moves up.
pub fn move_section(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let section = section(edit, given)?;
    let (from, to) = (section.start.units(), section.start.units() + section.duration.units());
    let end = edit.model.end().units().max(to);
    let place = match given.opt_id("before")? {
        Some(before) => edit.model.section(&before).ok_or_else(|| missing(types::SECTION, &before))?.start.units(),
        None => edit.model.sections.last().map_or(end, |last| last.start.units() + last.duration.units()),
    };
    if (from..=to).contains(&place) {
        return Ok(json!({ "start": from }));
    }
    let spans = if place < from {
        vec![Span::new(0, place), Span::new(from, to), Span::new(place, from), Span::new(to, end)]
    } else {
        vec![Span::new(0, from), Span::new(to, place), Span::new(from, to), Span::new(place, end)]
    };
    let shift = |start: i64| timeline::moved(&spans, start);
    let sections: Vec<(Section, i64, i64)> =
        edit.model.sections.iter().map(|section| (section.clone(), shift(section.start.units()), section.duration.units())).collect();
    timeline::rearrange(edit, &spans)?;
    for (section, start, _) in &sections {
        edit.put(&section.id, "start", json!(start))?;
    }
    Ok(json!({ "start": shift(from) }))
}
