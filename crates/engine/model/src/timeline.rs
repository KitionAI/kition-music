//! Rearranging time: the song is made again from stretches of itself, in another order, some left out
//! and some played again. Clips, automations, tempos and meters come along; sections are the
//! caller's, who knows which one grew.

use std::collections::HashSet;

use kition_kit::kdm::ObjectId;
use kition_kit::kdm::music_map::Timing;
use kition_kit::kdm::tick::{TICKS_PER_SECOND, Tick};
use kition_music_kdm::{Automation, BEATS_PER_QUARTER, Beat, Clip, Key, MAX_BEATS, Meter, MusicMap, Tempo, Track, root_id, stored_map, types};
use serde_json::{Value, json};

use crate::Edit;
use crate::clips::check_count;
use crate::counts::Counts;
use crate::params::{Result, invalid};
use crate::song::MAX_MAP;
use crate::tracks::MAX_KEYS;

/// A stretch of the song as it is: from a position up to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

impl Span {
    pub fn new(from: i64, to: i64) -> Span {
        Span { from, to }
    }
    fn length(self) -> i64 {
        (self.to - self.from).max(0)
    }
}

/// Where the first of `spans` that holds `at` puts it.
pub fn moved(spans: &[Span], at: i64) -> i64 {
    let mut start = 0;
    for span in spans {
        if (span.from..span.to).contains(&at) {
            return start + at - span.from;
        }
        start += span.length();
    }
    start
}

/// A stretch of the song as it is that the new one plays `times` in a row, from `start` on.
#[derive(Clone, Copy, Debug)]
struct Run {
    span: Span,
    start: i64,
    times: usize,
}

impl Run {
    /// Where each of them starts in the new song.
    fn starts(self) -> impl Iterator<Item = i64> {
        (0..self.times).map(move |nth| self.start + nth as i64 * self.span.length())
    }
}

/// `spans` with where each starts in the new song; two that follow each other in the song as it is are
/// one, and one that is played again and again is named once.
fn placed(spans: &[Span]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut start = 0;
    for span in spans.iter().filter(|span| span.length() > 0) {
        match out.last_mut() {
            Some(last) if last.span.to == span.from => {
                let joined = Span::new(last.span.from, span.to);
                if last.times == 1 {
                    last.span = joined;
                } else {
                    last.times -= 1;
                    let start = last.start + last.times as i64 * last.span.length();
                    out.push(Run { span: joined, start, times: 1 });
                }
            }
            Some(last) if last.span == *span => last.times += 1,
            _ => out.push(Run { span: *span, start, times: 1 }),
        }
        start += span.length();
    }
    out
}

/// A piece of a clip: from which clip, and from where to where in the song as it is.
#[derive(Clone, Copy)]
struct Piece<'a> {
    clip: &'a Clip,
    from: i64,
    to: i64,
}

/// What of `clips` lies in a stretch.
fn pieces(clips: &[Clip], span: Span) -> Vec<Piece<'_>> {
    let end = |clip: &Clip| clip.start.units() + clip.duration.units();
    let cut = clips.iter().map(|clip| Piece { clip, from: clip.start.units().max(span.from), to: end(clip).min(span.to) });
    cut.filter(|piece| piece.from < piece.to).collect()
}

/// Makes the song from `spans` of itself. What there would be too much of is counted before it is made: a
/// bar that is played ten thousand times plays all that is in it as often.
pub fn rearrange(edit: &mut Edit<'_, '_>, spans: &[Span]) -> Result<()> {
    let runs = placed(spans);
    if spans.iter().map(|span| span.length()).sum::<i64>() > MAX_BEATS {
        return Err(invalid("the song would be longer than 65536 quarter notes"));
    }
    let all: Vec<Vec<Vec<Piece<'_>>>> =
        edit.model.tracks.iter().map(|track| runs.iter().map(|run| pieces(&track.clips, run.span)).collect()).collect();
    // One that has more than the most already is moved, not made larger.
    let many = all.iter().flat_map(|track| track.iter().zip(&runs)).map(|(pieces, run)| pieces.len().saturating_mul(run.times));
    let many = many.fold(0, usize::saturating_add);
    if many > Counts::of(edit.model).clips {
        check_count(many)?;
    }
    let map = rearranged_map(&edit.model.map, &runs)?;
    map.check().map_err(|why| invalid(format!("the tempos and meters cannot be moved this way: {why}")))?;
    let clocks = (edit.model.map.timing().map_err(invalid)?, map.timing().map_err(invalid)?);
    for (track, pieces) in edit.model.tracks.iter().zip(&all) {
        write_pieces(edit, track, pieces, &runs, &clocks)?;
        let owners = [&track.automations]
            .into_iter()
            .chain(track.instrument.iter().map(|instrument| &instrument.automations))
            .chain(track.effects.iter().map(|effect| &effect.automations))
            .chain(track.sends.iter().map(|send| &send.automations));
        for automation in owners.flatten() {
            let keys = rearranged_keys(automation, &runs)?;
            edit.put(&automation.id, "keys", keys_value(&keys))?;
        }
    }
    edit.put(&root_id(), "map", stored_map(&map))?;
    Ok(())
}

/// The `sourceIn` of a clip of a recording that goes from `from`, where it was `source_in`, to `to`: it
/// begins at the moment of the recording at which it began. The tempos may be others there, and `before`
/// and `after` the change that moves it.
fn carried(source_in: i64, (before, from): (&Timing, i64), (after, to): (&Timing, i64)) -> i64 {
    let begins = |passed: i64| Some(clock(after, to)? - passed);
    let passed = || Some(clock(before, from)? - clock(before, from - source_in)?);
    // A recording is over long before the most there is.
    passed().filter(|passed| *passed != 0).and_then(begins).map_or(source_in, |at| to - beat_near(after, at)).clamp(0, MAX_BEATS)
}

/// The `sourceIn` of a clip that goes to `to`: that of a recording may change with the tempo there.
/// `timing` is what [`timing_for`] answered for the clips that go.
pub(crate) fn source_in_at(timing: Option<&Timing>, clip: &Clip, to: i64) -> i64 {
    let (from, source_in) = (clip.start.units(), clip.source_in.units());
    match timing.filter(|_| clip.recording.is_some() && from != to) {
        Some(timing) => carried(source_in, (timing, from), (timing, to)),
        None => source_in,
    }
}

/// The song's tempos by the clock, worked out once for all of `clips` and only when one is of a recording.
pub(crate) fn timing_for<'a>(edit: &Edit<'_, '_>, mut clips: impl Iterator<Item = &'a Clip>) -> Result<Option<Timing>> {
    clips.any(|clip| clip.recording.is_some()).then(|| edit.model.map.timing().map_err(invalid)).transpose()
}

/// The fields of a piece of a clip that goes to `start`. It fades in only where the clip began, and out only
/// where it ended: a fade that is longer than its piece goes on in the one that continues it
/// ([`crate::play::continues`]).
fn piece_fields(edit: &Edit<'_, '_>, piece: Piece<'_>, start: i64, (before, after): &(Timing, Timing)) -> Vec<(&'static str, Value)> {
    let clip = piece.clip;
    let mut source_in = clip.source_in.units() + piece.from - clip.start.units();
    if clip.recording.is_some() {
        source_in = carried(source_in, (before, piece.from), (after, start));
    } else if let Some(pattern) = clip.pattern.as_ref().and_then(|id| edit.model.pattern(id)) {
        source_in = source_in.rem_euclid(pattern.duration.units().max(1));
    }
    let length = piece.to - piece.from;
    let fade = |fade: Beat, kept: bool| if kept && fade.units() > 0 { json!(fade.units()) } else { Value::Null };
    vec![
        ("start", json!(start)),
        ("duration", json!(length)),
        ("sourceIn", json!(source_in)),
        ("fadeIn", fade(clip.fade_in, piece.from == clip.start.units())),
        ("fadeOut", fade(clip.fade_out, piece.to == clip.start.units() + clip.duration.units())),
    ]
}

/// Writes the clips of a track: `pieces` says for each of `runs` what of them it holds. The first piece of
/// a clip stays that clip; the others are new ones.
fn write_pieces(edit: &mut Edit<'_, '_>, track: &Track, pieces: &[Vec<Piece<'_>>], runs: &[Run], clocks: &(Timing, Timing)) -> Result<()> {
    let mut used: HashSet<&ObjectId> = HashSet::new();
    let mut count = edit.tx.list_items(&track.id, "clips")?.len();
    for (run, pieces) in runs.iter().zip(pieces) {
        for start in run.starts() {
            for piece in pieces {
                let fields = piece_fields(edit, *piece, start + piece.from - run.span.from, clocks);
                if used.insert(&piece.clip.id) {
                    for (field, value) in fields {
                        edit.put(&piece.clip.id, field, value)?;
                    }
                } else {
                    copy_clip(edit, &track.id, piece.clip, &fields, Some(count))?;
                    count += 1;
                }
            }
        }
    }
    let gone: HashSet<&ObjectId> = track.clips.iter().map(|clip| &clip.id).filter(|id| !used.contains(id)).collect();
    if gone.is_empty() {
        return Ok(());
    }
    for (at, id) in edit.tx.list_items(&track.id, "clips")?.iter().enumerate().rev().filter(|(_, id)| gone.contains(id)) {
        edit.tx.list_remove(&track.id, "clips", at)?;
        edit.tx.delete(id)?;
    }
    Ok(())
}

/// A new clip like `clip`, with `changes` in place of its own fields: the track's clip number `at`, or its last.
pub(crate) fn copy_clip(edit: &mut Edit<'_, '_>, track: &ObjectId, clip: &Clip, changes: &[(&str, Value)], at: Option<usize>) -> Result<ObjectId> {
    let mut fields =
        kition_music_kdm::fields(json!({ "start": clip.start.units(), "duration": clip.duration.units(), "sourceIn": clip.source_in.units() }));
    for (field, played) in [("pattern", &clip.pattern), ("recording", &clip.recording)] {
        if let Some(played) = played {
            fields.insert(field.into(), json!(played.as_str()));
        }
    }
    for (field, value) in [("gain", clip.gain), ("fadeIn", clip.fade_in.units() as f64), ("fadeOut", clip.fade_out.units() as f64)] {
        if value != 0.0 {
            fields.insert(field.into(), if field == "gain" { json!(value) } else { json!(value as i64) });
        }
    }
    if clip.muted {
        fields.insert("muted".into(), json!(true));
    }
    for (field, value) in changes {
        if value.is_null() {
            fields.remove(*field);
        } else {
            fields.insert((*field).into(), value.clone());
        }
    }
    edit.add(track, "clips", types::CLIP, Value::Object(fields), at)
}

pub(crate) fn keys_value(keys: &[Key]) -> Value {
    Value::Array(
        keys.iter()
            .map(|key| {
                let mut out = json!({ "time": key.time.units(), "value": key.value });
                if let (Some(easing), Some(fields)) = (&key.easing, out.as_object_mut()) {
                    fields.insert("easing".into(), easing.clone());
                }
                out
            })
            .collect(),
    )
}

/// An automation's value at a position.
pub fn value_at(keys: &[Key], at: i64) -> f64 {
    let after = keys.partition_point(|key| key.time.units() <= at);
    let Some(before) = after.checked_sub(1).and_then(|index| keys.get(index)) else { return keys.first().map_or(0.0, |key| key.value) };
    let Some(next) = keys.get(after) else { return before.value };
    let into = (at - before.time.units()) as f64 / (next.time.units() - before.time.units()) as f64;
    let part = match &before.easing {
        Some(Value::String(word)) if word == "hold" => 0.0,
        Some(Value::Array(curve)) => {
            let curve: Vec<f64> = curve.iter().filter_map(Value::as_f64).collect();
            <[f64; 4]>::try_from(curve).map_or(into, |curve| bezier(curve, into))
        }
        _ => into,
    };
    before.value + (next.value - before.value) * part
}

/// How far a CSS cubic bezier has come at `x`.
fn bezier([x1, y1, x2, y2]: [f64; 4], x: f64) -> f64 {
    let at = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        if at(x1, x2, middle) < x { low = middle } else { high = middle }
    }
    at(y1, y2, (low + high) / 2.0)
}

/// The keys of an automation in the new song. One between two of its own value says nothing, and is left out
/// unless it is a key of the automation where it is played for the first time.
#[derive(Default)]
struct Kept {
    keys: Vec<Key>,
    /// The last one and whether it stays in any case, which the next decides on.
    last: Option<(Key, bool)>,
}

impl Kept {
    fn put(&mut self, next: Option<(Key, bool)>) {
        if let Some((key, stays)) = std::mem::replace(&mut self.last, next) {
            let same = |other: Option<&Key>| other.is_some_and(|other| other.value == key.value);
            if stays || !same(self.keys.last()) || !same(self.last.as_ref().map(|(next, _)| next)) {
                self.keys.push(key);
            }
        }
    }
}

/// Where time is cut, a key holds the value there, so nothing slides toward a key that is gone. A
/// curve cut in two is a line in the part that has no key at one of its ends.
fn rearranged_keys(automation: &Automation, runs: &[Run]) -> Result<Vec<Key>> {
    let keys = &automation.keys;
    if keys.len() < 2 {
        return Ok(keys.clone());
    }
    let beat = |units: i64| Beat::new(units).unwrap_or_default();
    let before = |at: i64| keys.partition_point(|key| key.time.units() < at);
    let mut out = Kept::default();
    let mut played = vec![false; keys.len()];
    for (index, run) in runs.iter().enumerate() {
        let span = run.span;
        let from = before(span.from);
        let inside = keys.get(from..before(span.to)).unwrap_or_default();
        // One where it starts, those inside, and one where it ends.
        let first = (span.from > 0 && inside.first().is_none_or(|key| key.time.units() != span.from)).then(|| {
            let easing = from.checked_sub(1).and_then(|at| keys.get(at)).and_then(|key| key.easing.clone());
            Key { time: beat(0), value: value_at(keys, span.from), easing: easing.filter(|easing| easing == "hold") }
        });
        let own = inside.iter().map(|key| Key { time: beat(key.time.units() - span.from), ..key.clone() });
        // Each with its number in the automation, when it has one.
        let own: Vec<(Option<usize>, Key)> =
            first.into_iter().map(|key| (None, key)).chain(own.enumerate().map(|(at, key)| (Some(from + at), key))).collect();
        let end = span.length() - 1;
        let cut = (None, Key { time: beat(end), value: value_at(keys, span.to - 1), easing: Some(json!("hold")) });
        let mut nth = 0;
        while nth < run.times {
            let start = run.start + nth as i64 * span.length();
            let held = out.keys.len();
            let is_last = index + 1 == runs.len() && nth + 1 == run.times;
            let is_cut = !is_last && own.last().map_or(out.last.is_some(), |(_, key)| key.time.units() < end);
            for (at, key) in own.iter().chain(is_cut.then_some(&cut)) {
                let is_first = at.and_then(|at| played.get_mut(at)).is_some_and(|played| !std::mem::replace(played, true));
                out.put(Some((Key { time: beat(start + key.time.units()), ..key.clone() }, is_first)));
            }
            if out.keys.len() > MAX_KEYS.max(keys.len()) {
                return Err(invalid(format!("an automation would have more than {MAX_KEYS} keys, the most there can be")));
            }
            // Where playing it again adds nothing, the next times add nothing either, up to the last.
            nth = if nth > 0 && out.keys.len() == held { (nth + 1).max(run.times - 1) } else { nth + 1 };
        }
    }
    out.put(None);
    Ok(out.keys)
}

/// The tempos and the meters of the new song.
fn rearranged_map(map: &MusicMap, runs: &[Run]) -> Result<MusicMap> {
    let beat = |units: i64| Beat::new(units).unwrap_or_default();
    let timing = map.timing();
    let bpm = |at: i64| timing.as_ref().map_or(120_000, |timing| timing.milli_bpm_at(beat(at)));
    let (mut tempos, mut meters): (Vec<Tempo>, Vec<Meter>) = (Vec::new(), Vec::new());
    for run in runs {
        let span = run.span;
        let ramp = |at: i64| map.tempos.iter().rev().find(|tempo| tempo.start.units() <= at).is_some_and(|tempo| tempo.ramp);
        let first = Tempo { start: beat(0), milli_bpm: bpm(span.from), ramp: ramp(span.from) };
        let own = map.tempos.iter().filter(|tempo| tempo.start.units() > span.from && tempo.start.units() < span.to);
        let own = own.map(|tempo| Tempo { start: beat(tempo.start.units() - span.from), ..*tempo });
        let mut own_tempos: Vec<Tempo> = std::iter::once(first).chain(own).collect();
        // A ramp the cut goes through ends there.
        let end = span.length() - BEATS_PER_QUARTER / 4;
        match own_tempos.last_mut().filter(|tempo| tempo.ramp) {
            Some(last) if last.start.units() >= end => last.ramp = false,
            Some(_) => own_tempos.push(Tempo { start: beat(end), milli_bpm: bpm(span.to - 1), ramp: false }),
            None => {}
        }
        let first = Meter { start: beat(0), ..meter_at(map, beat(span.from)) };
        let own = map.meters.iter().filter(|meter| meter.start.units() > span.from && meter.start.units() < span.to);
        let own = own.map(|meter| Meter { start: beat(meter.start.units() - span.from), ..*meter });
        let own_meters: Vec<Meter> = std::iter::once(first).chain(own).collect();
        for (nth, start) in run.starts().enumerate() {
            let held = (tempos.len(), meters.len());
            for tempo in &own_tempos {
                let goes_on = |before: &Tempo| !before.ramp && !tempo.ramp && before.milli_bpm == tempo.milli_bpm;
                if !tempos.last().is_some_and(goes_on) {
                    tempos.push(Tempo { start: beat(start + tempo.start.units()), ..*tempo });
                }
            }
            for meter in &own_meters {
                if !meters.last().is_some_and(|before| (before.numerator, before.denominator) == (meter.numerator, meter.denominator)) {
                    meters.push(Meter { start: beat(start + meter.start.units()), ..*meter });
                }
            }
            for (what, count, had) in [("tempos", tempos.len(), map.tempos.len()), ("meters", meters.len(), map.meters.len())] {
                if count > MAX_MAP.max(had) {
                    return Err(invalid(format!("the song would have more than {MAX_MAP} {what}, the most there can be")));
                }
            }
            // What adds nothing the second time adds nothing after that.
            if nth > 0 && held == (tempos.len(), meters.len()) {
                break;
            }
        }
    }
    if tempos.is_empty() || meters.is_empty() {
        return Ok(MusicMap { sections: Vec::new(), ..map.clone() });
    }
    Ok(MusicMap { tempos, meters, sections: Vec::new() })
}

/// When a position sounds, in ticks from the start of the song. Before the start, where a recording may
/// lie whose first part is cut off, the first tempo holds.
pub fn clock(timing: &Timing, at: i64) -> Option<i64> {
    if at >= 0 {
        return timing.tick_at(Beat::new(at).ok()?).ok().map(Tick::ticks);
    }
    let minute = 60 * 1_000 * i128::from(TICKS_PER_SECOND);
    let quarter = i128::from(timing.milli_bpm_at(Beat::ZERO).max(1)) * i128::from(BEATS_PER_QUARTER);
    i64::try_from((i128::from(at) * minute - quarter / 2) / quarter).ok()
}

/// The beat unit nearest to when it is `at`, the other way round than [`clock`].
fn beat_near(timing: &Timing, at: i64) -> i64 {
    let Ok(tick) = Tick::new(at.max(0)) else { return MAX_BEATS };
    if at < 0 {
        let minute = 60 * 1_000 * i128::from(TICKS_PER_SECOND);
        let quarter = i128::from(timing.milli_bpm_at(Beat::ZERO).max(1)) * i128::from(BEATS_PER_QUARTER);
        return i64::try_from((i128::from(at) * quarter - minute / 2) / minute).unwrap_or(-MAX_BEATS);
    }
    let before = timing.beat_at(tick).units();
    let far = |beat: i64| clock(timing, beat).map_or(i64::MAX, |tick| (tick - at).abs());
    if far(before + 1) < far(before) { before + 1 } else { before }
}

/// Where the tempo changes and what it is from there on, in thousandths of a beat a minute. A ramp is
/// the steps it sounds in, one every 16th note, each at the tempo of its middle.
pub fn tempo_steps(map: &MusicMap) -> Vec<(i64, u32)> {
    let Ok(timing) = map.timing() else { return Vec::new() };
    let mut out = Vec::new();
    for (at, tempo) in map.tempos.iter().enumerate() {
        let start = tempo.start.units();
        out.push((start, timing.milli_bpm_at(tempo.start)));
        let Some(next) = map.tempos.get(at + 1).filter(|_| tempo.ramp) else { continue };
        let steps = (start..next.start.units()).step_by((BEATS_PER_QUARTER / 4) as usize).skip(1);
        out.extend(steps.filter_map(|step| Beat::new(step).ok()).map(|step| (step.units(), timing.milli_bpm_at(step))));
    }
    out
}

/// The counted beats before `end`, each with whether it begins a bar.
pub fn bar_lines(map: &MusicMap, end: Beat) -> Vec<(Beat, bool)> {
    let four = [Meter { start: Beat::ZERO, numerator: 4, denominator: 4 }];
    let meters = if map.meters.is_empty() { &four[..] } else { &map.meters };
    let mut out = Vec::new();
    for (at, meter) in meters.iter().enumerate() {
        let stop = meters.get(at + 1).map_or(end, |next| next.start.min(end)).units();
        let beat = 4 * BEATS_PER_QUARTER / i64::from(meter.denominator).max(1);
        let lines = (meter.start.units()..stop).step_by(usize::try_from(beat).unwrap_or(1).max(1)).zip((0..meter.numerator.max(1)).cycle());
        out.extend(lines.filter_map(|(line, count)| Some((Beat::new(line).ok()?, count == 0))));
    }
    out
}

/// The meter at `at`.
pub fn meter_at(map: &MusicMap, at: Beat) -> Meter {
    let four = Meter { start: Beat::ZERO, numerator: 4, denominator: 4 };
    let after = map.meters.partition_point(|meter| meter.start <= at);
    map.meters.get(after.saturating_sub(1)).copied().unwrap_or(four)
}
