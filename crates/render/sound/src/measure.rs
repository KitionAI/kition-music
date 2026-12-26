//! Numbers for a sound, for one who cannot hear it. They tell what is technically wrong; whether it
//! sounds good they do not.

use kition_media_audio_dsp::biquad::{Biquad, Coeffs, FilterType};
use kition_media_audio_dsp::loudness::LoudnessMeter;

/// Between the low and the middle frequencies, and between those and the high ones, in hertz.
pub const BANDS: [f64; 2] = [250.0, 4_000.0];
/// Below this is silence: −60 dB.
const SILENT: f32 = 0.001;
/// A silence shorter than this many seconds is a rest.
const REST: f64 = 1.0;
/// The Q of each half of a fourth-order Butterworth filter.
const HALVES: [f64; 2] = [0.541_196_100_146_197, 1.306_562_964_876_377];

/// What is measured of a stretch of sound. A level is `None` where there is no sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    /// ITU-R BS.1770 integrated loudness, in LUFS. `None` also for less than 0.4 seconds.
    pub loudness: Option<f64>,
    /// The true peak in decibels, 0 the most a file of whole numbers holds.
    pub peak: Option<f64>,
    /// How much of the energy is below 250 Hz, between, and above 4 kHz; together 1.
    pub bands: Option<[f64; 3]>,
    /// How alike left and right are: 1 the same, 0 nothing in common, below 0 they cancel in mono.
    /// `None` when a side is silent.
    pub correlation: Option<f64>,
    /// How much of the energy is in what differs between left and right: 0 is mono.
    pub width: Option<f64>,
    /// The energy of both sides: the sum of the squares of the samples.
    pub energy: f64,
    /// The silences of a second or more, each from its first sample to the one after its last.
    pub silences: Vec<(usize, usize)>,
}

/// Measures a stretch of stereo sound; `right` is as long as `left`.
#[must_use]
pub fn measure(left: &[f32], right: &[f32], sample_rate: u32) -> Measures {
    let mut meter = Meter::new(sample_rate);
    meter.push(left, right);
    meter.measures()
}

/// Measures sound as it comes: the same in pieces of any size as in one.
pub struct Meter {
    loudness: LoudnessMeter,
    sides: [Bands; 2],
    /// The energy of the left, of the right, of what they share, and of what differs.
    energy: [f64; 4],
    samples: usize,
    /// The first sample after the last one that was heard.
    quiet: usize,
    rest: usize,
    silences: Vec<(usize, usize)>,
}

impl Meter {
    #[must_use]
    pub fn new(sample_rate: u32) -> Meter {
        let rate = f64::from(sample_rate);
        Meter {
            loudness: LoudnessMeter::new(rate, 2),
            sides: [Bands::new(rate), Bands::new(rate)],
            energy: [0.0; 4],
            samples: 0,
            quiet: 0,
            rest: ((rate * REST) as usize).max(1),
            silences: Vec::new(),
        }
    }

    /// The next samples; `right` is as long as `left`.
    pub fn push(&mut self, left: &[f32], right: &[f32]) {
        self.loudness.process(&[left, right]);
        for (side, sound) in self.sides.iter_mut().zip([left, right]) {
            sound.iter().for_each(|sample| side.pass(f64::from(*sample)));
        }
        let [lefts, rights, both, differ] = &mut self.energy;
        for (left, right) in left.iter().zip(right) {
            if left.abs() > SILENT || right.abs() > SILENT {
                if self.samples - self.quiet >= self.rest {
                    self.silences.push((self.quiet, self.samples));
                }
                self.quiet = self.samples + 1;
            }
            self.samples += 1;
            let (left, right) = (f64::from(*left), f64::from(*right));
            *lefts += left * left;
            *rights += right * right;
            *both += left * right;
            *differ += (left - right) * (left - right) / 2.0;
        }
    }

    /// What the sound so far measures.
    #[must_use]
    pub fn measures(&self) -> Measures {
        let level = |level: f64| level.is_finite().then_some(level);
        let ratio = |part: f64, whole: f64| (whole > 0.0).then_some(part / whole);
        let [lefts, rights, both, differ] = self.energy;
        let sums: [f64; 3] = std::array::from_fn(|band| self.sides.iter().filter_map(|side| side.energy.get(band)).sum());
        let sum: f64 = sums.iter().sum();
        let mut silences = self.silences.clone();
        if self.samples.saturating_sub(self.quiet) >= self.rest {
            silences.push((self.quiet, self.samples));
        }
        Measures {
            loudness: level(self.loudness.integrated()),
            peak: level(self.loudness.true_peak_dbtp()),
            bands: (sum > 0.0).then(|| sums.map(|band| band / sum)),
            correlation: ratio(both, (lefts * rights).sqrt()),
            width: ratio(differ, lefts + rights),
            energy: lefts + rights,
            silences,
        }
    }
}

/// A fourth-order filter in two halves.
type Filter = [(Biquad, Coeffs); 2];

/// One side's energy in each band.
struct Bands {
    lows: Filter,
    from_low: Filter,
    to_high: Filter,
    highs: Filter,
    energy: [f64; 3],
}

impl Bands {
    fn new(rate: f64) -> Bands {
        let [low, high] = BANDS;
        let filter = |kind, at: f64| HALVES.map(|q| (Biquad::new(), Coeffs::design(kind, rate, at.min(rate * 0.45), q, 0.0)));
        Bands {
            lows: filter(FilterType::LowPass, low),
            from_low: filter(FilterType::HighPass, low),
            to_high: filter(FilterType::LowPass, high),
            highs: filter(FilterType::HighPass, high),
            energy: [0.0; 3],
        }
    }

    fn pass(&mut self, sound: f64) {
        let through = |filter: &mut Filter, sound: f64| filter.iter_mut().fold(sound, |sound, (state, coeffs)| state.tick(coeffs, sound));
        let middle = through(&mut self.from_low, sound);
        let heard = [through(&mut self.lows, sound), through(&mut self.to_high, middle), through(&mut self.highs, sound)];
        self.energy.iter_mut().zip(heard).for_each(|(energy, sound)| *energy += sound * sound);
    }
}
