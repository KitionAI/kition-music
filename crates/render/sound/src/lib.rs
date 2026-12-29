//! `kition-music-sound`: a song's score as audio.
//!
//! * [`Sound::of`]: the score from its start until it has died away; a [`Rendering`] does it a little
//!   at a time.
//! * [`stems`], [`stem`]: the score taken apart into what plays into the master; the stems added
//!   together are the mix before the master's effects and volume.
//! * [`Sound::into_wav`]: a WAV file that carries the song's tempos, time signatures and sections, so
//!   an editor that cuts to it finds its beats.
//! * [`measure`]: loudness, peaks, balance and silence, as numbers.
//! * [`listen`]: the score rendered once and measured: the mix, its sections and each strip.
//!
//! The instruments are the caller's: everything here takes a [`MakeInstrument`], and for a score with
//! recordings their [`Sounds`]. One that is not among them is silent.

mod listen;
mod measure;

use kition_kit::kdm::tick::Tick;
use kition_media_music::mixer::{Lane, Strip};
use kition_media_music::{Export, MakeInstrument, Score, ScoreError, Sounds};
use kition_media_source::music::MusicTag;
use kition_media_source::pcm::{AudioFormat, file_bytes, planar_bytes, write_wav_f32};
use kition_music_kdm::MusicMap;

pub use listen::{Ask, Listened, Voices, listen, listen_with};
pub use measure::{Measures, Meter, measure};

/// How many samples are computed at a time; the sound is the same for any number.
const STEP: usize = 4_096;

/// How many samples there is room for at once before any is computed: what an hour and a half has.
const MOST_AHEAD: usize = 1 << 28;

/// How a sample is written in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Int16,
    Int24,
    Float32,
}

impl Depth {
    /// Bytes of a sample.
    #[must_use]
    pub fn bytes(self) -> u64 {
        match self {
            Depth::Int16 => 2,
            Depth::Int24 => 3,
            Depth::Float32 => 4,
        }
    }
}

/// Stereo sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub sample_rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Sound {
    /// All of `score`, with what dies away after its end.
    pub fn of(score: &Score, make: MakeInstrument) -> Result<Sound, ScoreError> {
        let mut rendering = Rendering::new(score, make)?;
        while !rendering.step(STEP) {}
        Ok(rendering.sound)
    }

    /// The highest sample of both sides, whichever way it goes.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.left.iter().chain(&self.right).fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    /// As a WAV file with the music of `map` in it. The first sample is the start of the song. Takes the
    /// sound: of a long song there is not room for much beside it, at most 16 bytes for each moment.
    pub fn into_wav(self, depth: Depth, map: &MusicMap) -> Result<Vec<u8>, String> {
        let Sound { sample_rate: rate, left, right } = self;
        let format = match depth {
            Depth::Int16 => AudioFormat::S16,
            Depth::Int24 => AudioFormat::S24,
            Depth::Float32 => AudioFormat::F32,
        };
        let mut wav = if format == AudioFormat::F32 {
            let mut samples = Vec::with_capacity(2 * left.len());
            left.iter().zip(&right).for_each(|(left, right)| samples.extend([*left, *right]));
            drop((left, right));
            write_wav_f32(&samples, 2, rate)
        } else {
            let pcm = planar_bytes(&[&left, &right], format, false).ok_or("the two sides are not equally long")?;
            drop((left, right));
            file_bytes(&pcm, 2, rate, format, false, false)
        };
        let tag = MusicTag { map: map.clone(), origin: Tick::ZERO };
        // Room for the music as well: a file that grows is there twice.
        wav.reserve_exact(4_096 + 1_024 * (map.sections.len() + map.tempos.len() + map.meters.len()));
        tag.write_into(wav, rate)
    }
}

/// A score on its way to be sound.
pub struct Rendering {
    export: Export,
    /// How long it is without what dies away after its end.
    length: u64,
    pub sound: Sound,
}

impl Rendering {
    /// A score without recordings.
    pub fn new(score: &Score, make: MakeInstrument) -> Result<Rendering, ScoreError> {
        Rendering::with_sounds(score, make, &Sounds::new())
    }

    /// A score that plays the recordings in `sounds`.
    pub fn with_sounds(score: &Score, make: MakeInstrument, sounds: &Sounds) -> Result<Rendering, ScoreError> {
        // A song that has died away a second after its end needs no more.
        let room = usize::try_from(score.length).unwrap_or(usize::MAX).saturating_add(score.sample_rate as usize).min(MOST_AHEAD);
        let sound = Sound { sample_rate: score.sample_rate, left: Vec::with_capacity(room), right: Vec::with_capacity(room) };
        Ok(Rendering { export: Export::with_sounds(score, make, sounds)?, length: score.length, sound })
    }

    /// Renders the next `samples`; whether that was all of it.
    pub fn step(&mut self, samples: usize) -> bool {
        let (mut left, mut right) = (vec![0.0; samples], vec![0.0; samples]);
        let count = self.export.next(&mut left, &mut right);
        self.sound.left.extend(left.iter().take(count));
        self.sound.right.extend(right.iter().take(count));
        count < samples
    }

    /// Whether something still sounds where it stops, or an instrument still plays a recording. Known once
    /// [`Rendering::step`] said that was all.
    #[must_use]
    pub fn is_cut(&self) -> bool {
        self.export.is_cut()
    }

    /// How much of it is done, from 0 to 1, but for what dies away after its end.
    #[must_use]
    pub fn progress(&self) -> f64 {
        if self.length == 0 { 1.0 } else { (self.sound.left.len() as f64 / self.length as f64).min(1.0) }
    }
}

/// The strips that play into the master, by place: each is a [`stem`]. One that nothing plays into is
/// left out.
#[must_use]
pub fn stems(score: &Score) -> Vec<usize> {
    let master = score.mix.master;
    let count = score.mix.strips.len();
    let into = |at: usize| score.mix.strips.get(at).map(|strip| strip.output.unwrap_or(master));
    let fed = |at: usize| {
        score.parts.iter().any(|part| part.strip == at)
            || score
                .mix
                .strips
                .iter()
                .enumerate()
                .any(|(from, strip)| from != at && (from != master && into(from) == Some(at) || strip.sends.iter().any(|send| send.to == at)))
    };
    (0..count).filter(|at| *at != master && into(*at) == Some(master) && fed(*at)).collect()
}

/// The score for the strip `kept` alone, with all that plays into it or is sent to it, before the
/// master's effects, volume and pan.
#[must_use]
pub fn stem(score: &Score, kept: usize) -> Score {
    let master = score.mix.master;
    let count = score.mix.strips.len();
    let mut alone = score.clone();
    for (at, strip) in alone.mix.strips.iter_mut().enumerate() {
        if at == master {
            *strip = Strip::default();
        } else if at != kept && strip.output.unwrap_or(master) == master {
            // The others play beside it, so what they send is still heard in it and every stem
            // starts at the same sample.
            strip.output = Some(count);
        }
    }
    // What plays into none of it is not played at all.
    let mut heard = vec![false; count];
    let mut waiting = vec![kept];
    while let Some(at) = waiting.pop() {
        if heard.get_mut(at).is_some_and(|heard| !std::mem::replace(heard, true)) {
            let feeds = |strip: &Strip| strip.output == Some(at) || strip.sends.iter().any(|send| send.to == at);
            waiting.extend(score.mix.strips.iter().enumerate().filter(|(_, strip)| feeds(strip)).map(|(from, _)| from));
        }
    }
    alone.parts.retain(|part| heard.get(part.strip) == Some(&true));
    for (strip, heard) in alone.mix.strips.iter_mut().zip(&heard) {
        if !heard {
            strip.inserts.clear();
        }
    }
    alone.mix.strips.push(Strip { muted: Lane::fixed(1.0), ..Strip::default() });
    alone
}
