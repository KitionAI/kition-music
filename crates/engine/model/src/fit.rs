//! `song.fit`: the song made as long as a film needs it, by repeating and dropping whole phrases and a
//! small change of tempo.

use std::cmp::Reverse;

use kition_kit::kdm::tick::{MAX_TICKS, Tick};
use kition_music_kdm::{Beat, MAX_BEATS, MusicMap, Section, are_phrases, root_id, stored_map, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::params::{Params, Result, invalid, missing, typed};
use crate::song::quarters;
use crate::timeline::{Span, rearrange};

/// The most the tempo may change, whatever is asked for.
pub const MAX_TEMPO_CHANGE: f64 = 0.08;
const TICKS_PER_SECOND: f64 = 254_016_000_000.0;
/// How many ways to make the song are looked at: for all its sections, and for one of them. Where there are
/// more, as of several sections of very short phrases, ways of nearly the same length count as one, and not
/// every number of phrases is tried: the section with the shortest phrases makes up for what that leaves.
const MAX_TRIED: usize = 4_000_000;
const MAX_TRIED_AT_ONCE: usize = 500_000;

/// A section that may have more or fewer phrases.
struct Part<'a> {
    section: &'a Section,
    phrase: i64,
    /// How many it has.
    held: usize,
    /// How long it is with 1, 2, … phrases, up to those it has; one more is as long as the last.
    times: Vec<i64>,
}

impl Part<'_> {
    /// How long one phrase more is than those it has.
    fn step(&self) -> i64 {
        let all = self.times.last().copied().unwrap_or(0);
        all - self.times.len().checked_sub(2).and_then(|at| self.times.get(at)).copied().unwrap_or(0)
    }

    fn time(&self, count: usize) -> i64 {
        let held = count.checked_sub(1).and_then(|at| self.times.get(at)).or(self.times.last()).copied().unwrap_or(0);
        let more = i64::try_from(count.saturating_sub(self.held)).unwrap_or(i64::MAX);
        held.saturating_add(more.saturating_mul(self.step()))
    }

    /// The most phrases that are together no longer than `time`: 0 when one is.
    fn within(&self, time: i64) -> usize {
        match self.times.last() {
            Some(all) if time > *all => self.held + usize::try_from((time - all) / self.step().max(1)).unwrap_or(usize::MAX / 2),
            _ => self.times.partition_point(|own| *own <= time),
        }
    }
}

/// How long the song is, by the clock and in beat units.
#[derive(Clone, Copy)]
struct Length {
    time: i64,
    beats: i64,
}

impl Length {
    /// With `count` phrases of `part` more.
    fn with(self, part: &Part<'_>, count: usize) -> Length {
        let phrases = i64::try_from(count).unwrap_or(i64::MAX).saturating_mul(part.phrase);
        Length { time: self.time.saturating_add(part.time(count)), beats: self.beats.saturating_add(phrases) }
    }

    /// Without `count` phrases of `part`.
    fn without(self, part: &Part<'_>, count: usize) -> Length {
        let own = Length { time: 0, beats: 0 }.with(part, count);
        Length { time: self.time - own.time, beats: self.beats - own.beats }
    }

    /// The most phrases of `part` that end no later than `most`.
    fn within(self, part: &Part<'_>, most: Length) -> usize {
        let beats = usize::try_from((most.beats - self.beats) / part.phrase.max(1)).unwrap_or(0);
        part.within(most.time - self.time).min(beats)
    }
}

/// A way to make some of the parts.
#[derive(Clone, Copy)]
struct Way {
    length: Length,
    /// How many phrases were added or dropped.
    changes: usize,
    /// Its place among the ways to the same parts, ordered by how many phrases of the first part were added
    /// or dropped, then of the next: a lower one changes later parts.
    rank: u64,
    /// The number of its last [`Choice`], when it has one.
    choice: usize,
}

/// The number of phrases of one part, and the choice for the parts before it.
#[derive(Clone, Copy)]
struct Choice {
    before: usize,
    count: usize,
}

/// What is asked for, and what a song can be.
struct Asked {
    target: i64,
    tolerance: i64,
    /// The most the tempo may change.
    most: f64,
    longest: Length,
}

impl Asked {
    /// How far a song that is `time` long is from what is asked, which the tempo makes up for: 0 when it is
    /// near enough, and `None` when that is more than the tempo may change.
    fn off(&self, time: i64) -> Option<i64> {
        let off = (time - self.target).abs();
        if off <= self.tolerance {
            return Some(0);
        }
        ((time as f64 / self.target as f64 - 1.0).abs() <= self.most).then_some(off)
    }
}

/// A way to make the whole song.
struct Best {
    time: i64,
    /// How much the tempo makes up for, in ticks, and how many phrases were added or dropped.
    change: (i64, usize),
    /// How many phrases each part has.
    counts: Vec<usize>,
}

/// The best way there is, and the nearest lengths on both sides of the one that was asked for.
#[derive(Default)]
struct Found {
    best: Option<Best>,
    shorter: Option<i64>,
    longer: Option<i64>,
}

impl Found {
    /// Looks at a song that is `time` long, for which `changes` phrases were added or dropped; `counts` says how
    /// many each part has. Little change of the tempo is best, then few phrases, then those of later parts.
    fn look(&mut self, asked: &Asked, parts: &[Part<'_>], (time, changes): (i64, usize), counts: impl FnOnce() -> Vec<usize>) {
        if time <= asked.target {
            self.shorter = self.shorter.max(Some(time));
        }
        if time >= asked.target {
            self.longer = Some(self.longer.map_or(time, |longer| longer.min(time)));
        }
        let Some(change) = asked.off(time).map(|off| (off, changes)) else { return };
        if self.best.as_ref().is_some_and(|best| best.change < change) {
            return;
        }
        let new = Best { time, change, counts: counts() };
        let order = |way: &Best| {
            let changed: Vec<usize> = way.counts.iter().zip(parts).map(|(count, part)| count.abs_diff(part.held)).collect();
            (changed, way.time, Reverse(way.counts.iter().rev().copied().collect::<Vec<_>>()))
        };
        if self.best.as_ref().is_none_or(|best| change < best.change || order(&new) < order(best)) {
            self.best = Some(new);
        }
    }
}

pub fn fit(edit: &mut Edit<'_, '_>, given: Params<'_>) -> Result<Value> {
    let target = given.require("duration", given.whole("duration", 1, 1 << 53)?)?;
    let tolerance = given.whole("tolerance", 0, 1 << 53)?.unwrap_or((0.02 * TICKS_PER_SECOND) as i64);
    let most = given.number("tempoChange", 0.0, MAX_TEMPO_CHANGE)?.unwrap_or(0.03);
    let model = edit.model;
    let last = model.sections.last().ok_or_else(|| invalid("the song has no sections: song.fit works on sections, add them with section.add"))?;
    let end = last.start.units() + last.duration.units();
    let timing = model.map.timing().map_err(invalid)?;
    let tick = |at: i64| Beat::new(at).and_then(|beat| timing.tick_at(beat)).map(Tick::ticks).map_err(invalid);
    let now = tick(end)?;
    let chosen = given.given("ids").map(|_| given.ids("ids")).transpose()?;
    for id in chosen.iter().flatten() {
        let section = model.section(id).ok_or_else(|| missing(types::SECTION, id))?;
        if !section.repeats {
            return Err(invalid(format!("the section {:?} is `fit: \"fixed\"`: section.set it to \"repeat\" to let it change", section.name)));
        }
    }
    let mut parts = Vec::new();
    for section in model.sections.iter().filter(|section| section.repeats && chosen.as_ref().is_none_or(|ids| ids.contains(&section.id))) {
        let duration = section.duration.units();
        let phrase = section.phrase.map_or(duration, Beat::units);
        // What is left over would be neither a phrase nor beside the parts, and one that is cut inside a bar no section.
        if !are_phrases(&model.map, section.start.units(), duration, phrase) {
            return Err(invalid(format!(
                "the section {:?}, {}, is not made of whole phrases of {}: give it another `phrase` with section.set",
                section.name,
                quarters(duration),
                quarters(phrase)
            )));
        }
        let held = (duration / phrase) as usize;
        let from = tick(section.start.units())?;
        let times = (1..=held).map(|count| Ok(tick(section.start.units() + count as i64 * phrase)? - from)).collect::<Result<Vec<_>>>()?;
        parts.push(Part { section, phrase, held, times });
    }
    // What there is beside the parts. What comes after the last section goes along with it.
    let beats = end - parts.iter().map(|part| part.held as i64 * part.phrase).sum::<i64>();
    let fixed = Length { time: now - parts.iter().map(|part| part.time(part.held)).sum::<i64>(), beats };
    let longest = Length { time: MAX_TICKS, beats: MAX_BEATS - (model.end().units() - end).max(0) };
    let asked = Asked { target, tolerance, most, longest };
    let found = ways(&parts, fixed, &asked);
    let Some(Best { time, change, counts }) = &found.best else { return Err(out_of_reach(&found, &asked)) };
    apply(edit, &parts, counts, end)?;
    // The tempo takes up the rest.
    let mut map = MusicMap::from_value(&edit.tx.get(&root_id(), "map")?).map_err(invalid)?;
    let scale = if change.0 == 0 { 1.0 } else { *time as f64 / target as f64 };
    if scale != 1.0 {
        for tempo in &mut map.tempos {
            tempo.milli_bpm = (f64::from(tempo.milli_bpm) * scale).round() as u32;
        }
        map.check().map_err(|why| invalid(format!("the tempo cannot change by {:.1}%: {why}", (scale - 1.0) * 100.0)))?;
        edit.put(&root_id(), "map", stored_map(&map))?;
    }
    let grown: i64 = parts.iter().zip(counts).map(|(part, count)| (*count as i64 - part.held as i64) * part.phrase).sum();
    let reached = map.timing().and_then(|timing| timing.tick_at(Beat::new(end + grown)?)).map_err(invalid)?.ticks();
    let off = (reached - target).abs();
    if off > tolerance {
        let micros = (off as f64 / TICKS_PER_SECOND * 1e6).ceil() / 1e6;
        return Err(invalid(format!(
            "the tempo is kept to a thousandth, which leaves the song at {:.6} s: a `tolerance` of {micros:.6} allows it",
            reached as f64 / TICKS_PER_SECOND
        )));
    }
    let sections: Vec<Value> = parts
        .iter()
        .zip(counts)
        .filter(|(part, count)| part.held != **count)
        .map(|(part, count)| {
            json!({ "id": typed(types::SECTION, &part.section.id), "name": part.section.name, "before": part.section.duration.units(), "after": *count as i64 * part.phrase })
        })
        .collect();
    Ok(json!({ "duration": reached, "error": reached - target, "tempoChange": scale - 1.0, "sections": sections }))
}

/// The best way to make the song as long as is asked, and the nearest lengths there are, with at least one
/// phrase of each part and in no more time and beats than a song has. The work is bounded, whatever the song.
fn ways(parts: &[Part<'_>], fixed: Length, asked: &Asked) -> Found {
    let mut found = Found::default();
    let mut look = |counts: Vec<usize>| {
        let long = counts.iter().zip(parts).fold(fixed, |long, (count, part)| long.with(part, *count));
        let changes = counts.iter().zip(parts).map(|(count, part)| count.abs_diff(part.held)).sum();
        found.look(asked, parts, (long.time, changes), || counts);
    };
    // What the song has now is always a way.
    look(parts.iter().map(|part| part.held).collect());
    let shortest = parts.iter().fold(fixed, |long, part| long.with(part, 1));
    if shortest.time > asked.longest.time || shortest.beats > asked.longest.beats {
        return found;
    }
    look(vec![1; parts.len()]);
    // The shortest song that is long enough of those in which one part alone grows: the nearest length above
    // is no further, so nothing beyond it has to be looked at, but for what the tempo may make up for.
    let mut most = asked.longest;
    for (at, part) in parts.iter().enumerate() {
        let rest = shortest.without(part, 1);
        let count = part.within(asked.target - 1 - rest.time) + 1;
        let long = rest.with(part, count);
        if long.time <= most.time && long.beats <= most.beats {
            most.time = long.time;
            look((0..parts.len()).map(|other| if other == at { count } else { 1 }).collect());
        }
    }
    let reach = (asked.target as f64 * (1.0 + asked.most)) as i64 + 1;
    most.time = most.time.max(reach).max(asked.target.saturating_add(asked.tolerance)).min(asked.longest.time);
    // The one with the shortest phrases comes last: how many of them fit best is worked out.
    let Some((last, fine)) = parts.iter().enumerate().min_by_key(|(_, part)| part.step()) else { return found };
    let others: Vec<&Part<'_>> = parts.iter().enumerate().filter(|(at, _)| *at != last).map(|(_, part)| part).collect();
    let tried = (MAX_TRIED / others.len().max(1)).min(MAX_TRIED_AT_ONCE);
    let mut choices: Vec<Choice> = Vec::new();
    let mut ways = vec![Way { length: fixed, changes: 0, rank: 0, choice: usize::MAX }];
    // What the parts that are still to come take at least comes off what there is.
    let mut left = others.iter().fold(most.without(fine, 1), |left, part| left.without(part, 1));
    for part in others {
        left = left.with(part, 1);
        ways = with_part(ways, part, left, tried, &mut choices);
    }
    for way in &ways {
        let within = |time: i64| way.length.within(fine, Length { time, ..most });
        // The nearest on both sides, and of those that are near enough the one that changes least.
        let near = within(asked.target);
        let first = within(asked.target.saturating_sub(asked.tolerance).saturating_sub(1)) + 1;
        let enough = within(asked.target.saturating_add(asked.tolerance)).max(first);
        let mut few = vec![near, near + 1, fine.held.clamp(first, enough)];
        few.sort_unstable();
        few.dedup();
        for count in few.into_iter().filter(|count| (1..=within(most.time)).contains(count)) {
            let counts = || {
                let mut counts: Vec<usize> =
                    std::iter::successors(choices.get(way.choice), |choice| choices.get(choice.before)).map(|choice| choice.count).collect();
                counts.reverse();
                counts.insert(last, count);
                counts
            };
            found.look(asked, parts, (way.length.with(fine, count).time, way.changes + count.abs_diff(fine.held)), counts);
        }
    }
    found
}

/// The ways that the phrases of `part` make of `ways`, those that end no later than `most`: of several that
/// are equally long the best. About `tried` are looked at.
fn with_part(ways: Vec<Way>, part: &Part<'_>, most: Length, tried: usize, choices: &mut Vec<Choice>) -> Vec<Way> {
    let all = ways.iter().map(|way| way.length.within(part, most)).max().unwrap_or(0);
    let ways = if ways.len().saturating_mul(all) > tried { fewer(ways, (tried / all.max(1)).max(tried.isqrt())) } else { ways };
    let counts = numbers(part.held, all, tried / ways.len().max(1));
    let mut next: Vec<(Way, Choice)> = Vec::new();
    for way in &ways {
        let within = way.length.within(part, most);
        for count in counts.iter().copied().take_while(|count| *count <= within) {
            let changed = count.abs_diff(part.held);
            // More than any part changes, and less than would be too much for all the ways.
            let rank = (way.rank << 32) + changed as u64;
            let length = way.length.with(part, count);
            next.push((Way { length, changes: way.changes + changed, rank, choice: 0 }, Choice { before: way.choice, count }));
        }
    }
    next.sort_by_key(|(way, _)| (way.length.time, way.changes, way.rank));
    next.dedup_by_key(|(way, _)| way.length.time);
    let mut ranks: Vec<u64> = next.iter().map(|(way, _)| way.rank).collect();
    ranks.sort_unstable();
    ranks.dedup();
    let mut out = Vec::with_capacity(next.len());
    for (way, choice) in next {
        let rank = ranks.partition_point(|rank| *rank < way.rank) as u64;
        out.push(Way { rank, choice: choices.len(), ..way });
        choices.push(choice);
    }
    out
}

/// About `few` of `ways`, which are ordered by their length: of those within a hair of each other the best, for
/// the tempo makes up for the difference.
fn fewer(ways: Vec<Way>, few: usize) -> Vec<Way> {
    let (Some(first), Some(last)) = (ways.first().map(|way| way.length.time), ways.last().map(|way| way.length.time)) else { return ways };
    let hair = (last - first) / few.max(1) as i64 + 1;
    let mut out: Vec<Way> = Vec::with_capacity(few + 1);
    for way in ways {
        match out.last_mut().filter(|held| (held.length.time - first) / hair == (way.length.time - first) / hair) {
            Some(held) if (held.changes, held.rank) <= (way.changes, way.rank) => {}
            Some(held) => *held = way,
            None => out.push(way),
        }
    }
    out
}

/// The numbers of phrases from 1 to `all` that are tried of a part that has `held`: every one, or when there
/// are more than `few` those around `held` and some all along.
fn numbers(held: usize, all: usize, few: usize) -> Vec<usize> {
    if all <= few {
        return (1..=all).collect();
    }
    let half = (few / 2).max(1);
    let from = held.min(all).saturating_sub(half / 2).max(1);
    let mut out: Vec<usize> = (from..=all).take(half).chain((1..=all).step_by(all.div_ceil(half))).chain([all]).collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn seconds(ticks: i64) -> String {
    let text = format!("{:.3}", ticks as f64 / TICKS_PER_SECOND);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Says the nearest lengths on both sides, and what tempo change would reach the one asked for.
fn out_of_reach(found: &Found, asked: &Asked) -> kition_kit::session::KitError {
    let lengths = || [found.shorter, found.longer].into_iter().flatten();
    let near: Vec<String> = lengths().map(|time| format!("{} s", seconds(time))).collect();
    let need = lengths().map(|time| (time as f64 / asked.target as f64 - 1.0).abs()).fold(f64::INFINITY, f64::min);
    let hint = if need <= MAX_TEMPO_CHANGE {
        format!("; `tempoChange: {}` reaches it", (need * 1_000.0).ceil() / 1_000.0)
    } else {
        "; a shorter `phrase` on a section, or `fit: \"repeat\"` on more of them, gives more lengths".to_owned()
    };
    invalid(format!(
        "whole phrases and a tempo change of {}% do not reach {} s: the nearest lengths at the song's own tempo are {}{hint}",
        (asked.most * 1_000.0).round() / 10.0,
        seconds(asked.target),
        near.join(" and ")
    ))
}

/// Plays each part as many phrases as `counts` says: the last ones are dropped, or the last one again.
fn apply(edit: &mut Edit<'_, '_>, parts: &[Part<'_>], counts: &[usize], end: i64) -> Result<()> {
    if parts.iter().zip(counts).all(|(part, count)| part.held == *count) {
        return Ok(());
    }
    let model = edit.model;
    let mut spans = Vec::new();
    let mut at = 0;
    let mut places: Vec<(&Section, i64, i64)> = Vec::new();
    let mut shift = 0;
    for section in &model.sections {
        let (start, to) = (section.start.units(), section.start.units() + section.duration.units());
        spans.push(Span::new(at, start));
        let part = parts.iter().zip(counts).find(|(part, _)| part.section.id == section.id);
        let length = match part {
            Some((part, count)) => {
                let kept = (*count).min(part.held) as i64 * part.phrase;
                spans.push(Span::new(start, start + kept));
                spans.extend((part.held..*count).map(|_| Span::new(to - part.phrase, to)));
                *count as i64 * part.phrase
            }
            None => {
                spans.push(Span::new(start, to));
                to - start
            }
        };
        places.push((section, start + shift, length));
        shift += length - (to - start);
        at = to;
    }
    spans.push(Span::new(at, model.end().units().max(end)));
    rearrange(edit, &spans)?;
    for (section, start, length) in places {
        edit.put(&section.id, "start", json!(start))?;
        edit.put(&section.id, "duration", json!(length))?;
    }
    Ok(())
}
