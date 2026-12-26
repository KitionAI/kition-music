//! A score rendered once and told in numbers: the mix, stretches of it, and each strip.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use kition_media_audio_dsp::ParamSpec;
use kition_media_music::mixer::Tap;
use kition_media_music::synth::{Instrument, Note, Sound, instrument_info};
use kition_media_music::{Export, MakeInstrument, Part, Score, ScoreError, Sounds};

use crate::STEP;
use crate::measure::{Measures, Meter};

/// How a score sounds, in numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listened {
    pub sample_rate: u32,
    /// How many samples it is with what dies away after its end.
    pub length: u64,
    /// Whether something still sounded, or a sound still played that is silent just then, where it stops 30
    /// seconds after the end.
    pub is_cut: bool,
    /// The mix, in the stretch listened to.
    pub mix: Measures,
    /// The mix in each of the sections asked for, as far as they lie in the stretch.
    pub sections: Vec<Measures>,
    /// Each strip after its volume and pan, in the stretch, by its place; the master's is the mix.
    /// None when they were not asked for.
    pub strips: Vec<Measures>,
    /// The voices of each part that has an instrument, in the stretch.
    pub voices: Vec<Voices>,
}

/// How many notes of a part sound at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voices {
    /// The strip the part plays into, by place.
    pub strip: usize,
    /// The most.
    pub most: usize,
    /// How many ended early, because there were more than the instrument plays.
    pub stolen: usize,
}

/// What is to be measured of a score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// From which sample to before which; past the end is to the end.
    pub stretch: Range<u64>,
    pub sections: Vec<Range<u64>>,
    /// Whether each strip is measured as well, which takes as long as rendering them.
    pub strips: bool,
}

impl Ask {
    /// The whole mix and nothing else.
    #[must_use]
    pub fn mix() -> Ask {
        Ask { stretch: 0..u64::MAX, sections: Vec::new(), strips: false }
    }
}

/// Renders `score`, which has no recordings, from its start and measures what is asked for.
pub fn listen(score: &Score, ask: &Ask, make: MakeInstrument) -> Result<Listened, ScoreError> {
    listen_with(score, ask, make, &Sounds::new())
}

/// [`listen`] for a score that plays the recordings in `sounds`.
pub fn listen_with(score: &Score, ask: &Ask, make: MakeInstrument, sounds: &Sounds) -> Result<Listened, ScoreError> {
    let Ask { stretch, sections, strips: each } = ask;
    let rate = score.sample_rate;
    let played: Vec<&Part> = score.parts.iter().filter(|part| !part.instrument.is_empty()).collect();
    let counts: Vec<Arc<Count>> = played.iter().map(|_| Arc::default()).collect();
    let nth = AtomicUsize::new(0);
    // Instruments are made in the order of the parts, one for each that has one.
    let counted = |id: &str, rate: f32| -> Option<Box<dyn Instrument>> {
        let inner = make(id, rate)?;
        let count = counts.get(nth.fetch_add(1, Relaxed))?.clone();
        let limit = instrument_info(id).map_or(usize::MAX, |info| info.voices);
        let together = (rate * CHORD) as u64;
        Some(Box::new(Counted { inner, limit, count, stretch: stretch.clone(), at: 0, together, last: None }))
    };
    let mut export = Export::with_sounds(score, &counted, sounds)?;
    let mut strips: Vec<Meter> = score.mix.strips.iter().filter(|_| *each).map(|_| Meter::new(rate)).collect();
    let mut told = vec![Measures::default(); sections.len()];
    // A meter is large, and a song may have thousands of sections: one is there while its section sounds.
    let mut open: BTreeMap<usize, Meter> = BTreeMap::new();
    let mut mix = Meter::new(rate);
    let (mut left, mut right) = (vec![0.0; STEP], vec![0.0; STEP]);
    let mut length = 0;
    loop {
        let tap: Tap = &mut |strip, first, left, right| {
            if let Some(meter) = strips.get_mut(strip) {
                push(meter, stretch, first, left, right);
            }
        };
        let count = export.next_tapped(&mut left, &mut right, tap);
        let (left, right) = (left.get(..count).unwrap_or_default(), right.get(..count).unwrap_or_default());
        push(&mut mix, stretch, length, left, right);
        let until = length + count as u64;
        for (at, (section, told)) in sections.iter().zip(&mut told).enumerate() {
            let part = section.start.max(stretch.start)..section.end.min(stretch.end);
            if part.start < until && part.end > length && !part.is_empty() {
                push(open.entry(at).or_insert_with(|| Meter::new(rate)), &part, length, left, right);
            }
            if (part.end <= until || count < STEP)
                && let Some(meter) = open.remove(&at)
            {
                *told = meter.measures();
            }
        }
        length = until;
        if count < STEP {
            break;
        }
    }
    Ok(Listened {
        sample_rate: rate,
        length,
        is_cut: export.is_cut(),
        mix: mix.measures(),
        sections: told,
        strips: strips.iter().map(Meter::measures).collect(),
        voices: played
            .iter()
            .zip(&counts)
            .map(|(part, count)| Voices { strip: part.strip, most: count.most.load(Relaxed), stolen: count.stolen.load(Relaxed) })
            .collect(),
    })
}

/// Gives a meter what of the samples from `first` on lies in its stretch.
fn push(meter: &mut Meter, stretch: &Range<u64>, first: u64, left: &[f32], right: &[f32]) {
    let place = |sample: u64| (sample.saturating_sub(first) as usize).min(left.len());
    let inside = place(stretch.start)..place(stretch.end);
    if let (Some(left), Some(right)) = (left.get(inside.clone()), right.get(inside)) {
        meter.push(left, right);
    }
}

#[derive(Default)]
struct Count {
    most: AtomicUsize,
    stolen: AtomicUsize,
}

/// Notes that start within so many seconds of one another are meant to sound together.
const CHORD: f32 = 0.03;

/// An instrument, and how many of its notes sound in the stretch listened to.
struct Counted {
    inner: Box<dyn Instrument>,
    limit: usize,
    count: Arc<Count>,
    stretch: Range<u64>,
    /// The sample it is at: it is told of a note when it has rendered all before that.
    at: u64,
    /// [`CHORD`] in samples.
    together: u64,
    /// Where the last note started.
    last: Option<u64>,
}

impl Instrument for Counted {
    fn id(&self) -> &'static str {
        self.inner.id()
    }
    fn params(&self) -> &'static [ParamSpec] {
        self.inner.params()
    }
    fn set_param(&mut self, id: &str, value: f32) -> bool {
        self.inner.set_param(id, value)
    }
    fn note_on(&mut self, note: Note) {
        // One that plays a note at a time, as a flute, goes from each to the next: what it cannot play is a chord.
        let is_over =
            if self.limit == 1 { self.last.is_some_and(|last| self.at - last < self.together) } else { self.inner.active_voices() >= self.limit };
        self.last = Some(self.at);
        if is_over && self.stretch.contains(&self.at) {
            self.count.stolen.fetch_add(1, Relaxed);
        }
        self.inner.note_on(note);
    }
    fn note_off(&mut self, key: u64) {
        self.inner.note_off(key);
    }
    /// A score starts with a reset, so what was counted before is not part of it.
    fn reset(&mut self) {
        self.inner.reset();
        (self.at, self.last) = (0, None);
        self.count.most.store(0, Relaxed);
        self.count.stolen.store(0, Relaxed);
    }
    fn render(&mut self, start: u64, left: &mut [f32], right: &mut [f32]) {
        self.at = start + left.len() as u64;
        // What rings on from before the stretch sounds in it as well.
        if start < self.stretch.end && self.at > self.stretch.start {
            self.count.most.fetch_max(self.inner.active_voices(), Relaxed);
        }
        self.inner.render(start, left, right);
    }
    fn active_voices(&self) -> usize {
        self.inner.active_voices()
    }
    fn set_sound(&mut self, sound: Option<Arc<Sound>>) {
        self.inner.set_sound(sound);
    }
}
