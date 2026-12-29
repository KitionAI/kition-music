//! What a track plays: the notes of its clips, repeated, cut and swung, in song time.

use std::collections::BTreeMap;

use kition_kit::kdm::ObjectId;
use kition_music_kdm::{BEATS_PER_QUARTER, Beat, Clip, MusicMap, SongModel, Track};

use crate::params::{Result, invalid};
use crate::timeline::meter_at;

/// The most notes a track plays: a one-beat pattern under a clip as long as a song is a mistake.
pub const MAX_PLAYED: usize = 1_000_000;

/// Refuses a song whose tracks play `count` notes together, when that is more than there may be.
pub(crate) fn check_all_played(count: usize) -> Result<()> {
    if count > MAX_PLAYED {
        return Err(invalid(format!("the song would play more than {MAX_PLAYED} notes: clips repeat very short patterns")));
    }
    Ok(())
}

/// A note as it sounds, in beat units from the start of the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played {
    pub start: i64,
    /// After `start`, and not after the end of its clip and of those that continue it.
    pub end: i64,
    pub pitch: u8,
    pub velocity: f64,
    /// Which clip of the track plays it, the first of those that continue each other, and which of the
    /// clip's pattern's notes it is.
    pub clip: usize,
    pub note: usize,
    /// How often that clip and those that continue it had played the pattern before.
    pub pass: usize,
}

/// Moves positions the way a swing does: of each pair of grid notes the second starts later, and what
/// lies between moves along, so no note overtakes another.
#[derive(Clone, Copy, Debug)]
pub struct Swing<'a> {
    map: &'a MusicMap,
    grid: i64,
    delay: i64,
}

impl<'a> Swing<'a> {
    pub fn new(map: &'a MusicMap, amount: f64, sixteenths: bool) -> Self {
        let grid = if sixteenths { BEATS_PER_QUARTER / 4 } else { BEATS_PER_QUARTER / 2 };
        Self { map, grid, delay: (amount.clamp(0.0, 1.0) * grid as f64 / 3.0).round() as i64 }
    }

    pub fn at(&self, at: i64) -> i64 {
        if self.delay == 0 || at <= 0 {
            return at;
        }
        let meter = meter_at(self.map, Beat::new(at).unwrap_or_default());
        let bar = at - (at - meter.start.units()).rem_euclid(meter.bar());
        let into = (at - bar) % (2 * self.grid);
        let pair = at - into;
        // A pair the bar line cuts plays straight.
        if pair + 2 * self.grid > bar + meter.bar() {
            return at;
        }
        let long = self.grid + self.delay;
        let scaled = |part: i64, to: i64| (part * to + self.grid / 2) / self.grid;
        if into <= self.grid { pair + scaled(into, long) } else { pair + long + scaled(into - self.grid, self.grid - self.delay) }
    }
}

/// Whether `next` goes on with what `clip` plays, as the second part of a split clip does: it starts where
/// `clip` ends, and in the same pattern or recording at the place where `clip` stopped. The two sound as
/// one: a note held over the end of `clip`, and a fade that is longer than it, go on in `next`.
pub fn continues(model: &SongModel, clip: &Clip, next: &Clip) -> bool {
    let joined = next.start.units() == clip.start.units() + clip.duration.units() && !clip.muted && !next.muted;
    let same = next.pattern == clip.pattern && next.recording == clip.recording;
    if !joined || !same {
        return false;
    }
    let stopped = clip.source_in.units() + clip.duration.units();
    match clip.pattern.as_ref().and_then(|id| model.pattern(id)).map(|pattern| pattern.duration.units().max(1)) {
        Some(length) => (stopped - next.source_in.units()) % length == 0,
        None => clip.recording.is_some() && stopped == next.source_in.units(),
    }
}

/// The notes a track plays, in the order they start. Muted notes and clips are left out; whether the
/// track itself is heard is not looked at.
pub fn played(model: &SongModel, track: &Track) -> Result<Vec<Played>> {
    let mut out = Vec::new();
    let clips: Vec<(usize, &Clip)> = track.clips.iter().enumerate().filter(|(_, clip)| !clip.muted).collect();
    let continued: Vec<bool> = clips.windows(2).map(|pair| matches!(pair, [(_, clip), (_, next)] if continues(model, clip, next))).collect();
    // Of each clip where the last of those that continue it ends.
    let mut ends: Vec<i64> = clips.iter().map(|(_, clip)| clip.start.units() + clip.duration.units()).collect();
    for at in (0..continued.len()).rev().filter(|at| continued.get(*at) == Some(&true)) {
        if let Some(end) = ends.get(at + 1).copied()
            && let Some(own) = ends.get_mut(at)
        {
            *own = end;
        }
    }
    // The first of those that continue each other, and from where on it counts how often its pattern played.
    let mut first_of = (0, 0);
    for (nth, ((clip_at, clip), last)) in clips.into_iter().zip(ends).enumerate() {
        let Some(pattern) = clip.pattern.as_ref().and_then(|id| model.pattern(id)) else { continue };
        let length = pattern.duration.units().max(1);
        let (from, to) = (clip.start.units(), clip.start.units() + clip.duration.units());
        let swing = Swing::new(&model.map, pattern.swing.unwrap_or(model.swing), model.swing_sixteenths);
        let first = clip.source_in.units().rem_euclid(length);
        if nth == 0 || continued.get(nth - 1) != Some(&true) {
            first_of = (clip_at, from - first);
        }
        let heard: Vec<_> = pattern.notes.iter().enumerate().filter(|(_, note)| !note.muted && note.start.units() < length).collect();
        if heard.is_empty() {
            continue;
        }
        let passes = (first + to - from + length - 1) / length;
        if out.len() as i64 + passes.saturating_mul(heard.len() as i64) > MAX_PLAYED as i64 {
            return Err(invalid(format!("the track {:?} would play more than {MAX_PLAYED} notes: a clip repeats a very short pattern", track.name)));
        }
        for pass in 0..passes {
            let begin = from - first + pass * length;
            for (note_at, note) in &heard {
                let start = begin + note.start.units();
                if start < from || start >= to {
                    continue;
                }
                let end = swing.at((start + note.duration.units()).min(last)).min(last);
                let start = swing.at(start).min(last - 1);
                out.push(Played {
                    start,
                    end: end.max(start + 1),
                    pitch: note.pitch,
                    velocity: note.velocity,
                    clip: first_of.0,
                    note: *note_at,
                    pass: ((begin - first_of.1) / length) as usize,
                });
            }
        }
    }
    out.sort_by_key(|note| (note.start, note.pitch, note.clip, note.note, note.pass));
    Ok(out)
}

/// The tracks that are heard: not muted, and when any is solo, only those that are, with what plays
/// into them and what they play into.
pub fn heard(model: &SongModel) -> BTreeMap<&ObjectId, bool> {
    let heard = crate::score::routes(model).heard();
    model.tracks.iter().zip(heard).map(|(track, heard)| (&track.id, heard && !track.muted)).collect()
}

/// The tracks that are heard, themselves or only in what they send: beside a solo reverb, what is sent there
/// still rings, and what is sent before the fader is sent of a muted track too, also of one that is solo.
pub fn heard_at_all(model: &SongModel) -> BTreeMap<&ObjectId, bool> {
    let (ways, master) = crate::score::open_ways(model);
    // What plays into each strip in a way that something comes along.
    let mut into: Vec<Vec<usize>> = vec![Vec::new(); ways.len()];
    for (from, (ways, track)) in ways.iter().zip(&model.tracks).enumerate() {
        let is_lost = track.output.as_ref().is_some_and(|id| model.track(id).is_none());
        for (to, _) in ways.iter().filter(|(_, before_fader)| *before_fader || !(track.muted || is_lost)) {
            if let Some(into) = into.get_mut(*to) {
                into.push(from);
            }
        }
    }
    let mut reaches = vec![false; into.len()];
    let mut waiting = vec![master];
    while let Some(at) = waiting.pop() {
        if let Some(reached) = reaches.get_mut(at).filter(|reached| !**reached) {
            *reached = true;
            waiting.extend(into.get(at).into_iter().flatten());
        }
    }
    let own = heard(model);
    model.tracks.iter().zip(reaches).map(|(track, reached)| (&track.id, reached || own.get(&track.id) == Some(&true))).collect()
}
