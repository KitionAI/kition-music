//! A score as audio: whole, taken apart, in a file, and measured. What a measure must be is known
//! from the signal, not from the code.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::f64::consts::TAU;

use kition_kit::kdm::tick::{TICKS_PER_SECOND, Tick};
use kition_kit::kdm::{ActorId, Origin};
use kition_media_audio_dsp::ParamSpec;
use kition_media_music::mixer::{Graph, Insert, Lane, Send, Strip};
use kition_media_music::synth::{Instrument, Note};
use kition_media_music::{Part, PartNote, Score, Sounds, Take};
use kition_media_source::music::MusicTag;
use kition_music_kdm::SongModel;
use kition_music_sound::{Ask, Depth, Meter, Rendering, Sound, Voices, listen, listen_with, measure, stem, stems};

const RATE: u32 = 48_000;

/// A sine while a note is held.
#[derive(Default)]
struct Sine {
    rate: f64,
    held: Vec<(u64, f64, f64)>,
}

impl Instrument for Sine {
    fn id(&self) -> &'static str {
        "sine"
    }
    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }
    fn set_param(&mut self, _: &str, _: f32) -> bool {
        true
    }
    fn note_on(&mut self, note: Note) {
        self.held.push((note.key, 440.0 * 2f64.powf((f64::from(note.pitch) - 69.0) / 12.0), f64::from(note.velocity)));
    }
    fn note_off(&mut self, key: u64) {
        self.held.retain(|(held, ..)| *held != key);
    }
    fn reset(&mut self) {
        self.held.clear();
    }
    fn render(&mut self, start: u64, left: &mut [f32], right: &mut [f32]) {
        for (i, (left, right)) in left.iter_mut().zip(right).enumerate() {
            let time = (start + i as u64) as f64 / self.rate;
            let sound: f64 = self.held.iter().map(|(_, hertz, level)| (TAU * hertz * time).sin() * level * 0.2).sum();
            *left += sound as f32;
            *right += sound as f32 * 0.5;
        }
    }
    fn active_voices(&self) -> usize {
        self.held.len()
    }
}

fn make(_: &str, rate: f32) -> Option<Box<dyn Instrument>> {
    Some(Box::new(Sine { rate: f64::from(rate), held: Vec::new() }))
}

fn part(strip: usize, pitch: f32) -> Part {
    let note = |n: u64| PartNote { key: n, start: n * 12_000, end: n * 12_000 + 9_000, pitch: pitch + n as f32, velocity: 0.7 };
    Part { strip, instrument: "sine".into(), notes: (0..4).map(note).collect(), ..Part::default() }
}

/// 0 the master, turned down and with an effect; 1 plays into it and sends to 4; 2 and 3 play into
/// the submix 4, which has an effect that does not add up; 5 has nothing to play.
fn score() -> Score {
    let distortion = || Insert { effect: "distortion".into(), params: Vec::new(), enabled: true, mix: Lane::fixed(0.8) };
    let strips = vec![
        Strip { inserts: vec![distortion()], volume_db: Lane::fixed(-9.0), ..Strip::default() },
        Strip { sends: vec![Send { to: 4, level_db: Lane::fixed(-6.0), pre_fader: false }], ..Strip::default() },
        Strip { output: Some(4), ..Strip::default() },
        Strip { output: Some(4), pan: Lane::fixed(-0.4), ..Strip::default() },
        Strip { inserts: vec![distortion()], volume_db: Lane::fixed(-2.0), ..Strip::default() },
        Strip::default(),
    ];
    Score { sample_rate: RATE, length: 48_000, parts: vec![part(1, 60.0), part(2, 48.0), part(3, 67.0)], mix: Graph { strips, master: 0 } }
}

#[test]
fn stems_add_up_to_what_plays_into_the_master() {
    let score = score();
    let stems = stems(&score);
    assert_eq!(stems, [1, 4], "a track, and a submix with what is in it");
    let sounds: Vec<Sound> = stems.iter().map(|at| Sound::of(&stem(&score, *at), &make).unwrap()).collect();
    let mut open = score;
    open.mix.strips[0] = Strip::default();
    let whole = Sound::of(&open, &make).unwrap();
    assert!(whole.left.iter().any(|sample| sample.abs() > 0.2));
    for (whole, side) in [(&whole.left, 0), (&whole.right, 1)] {
        for (at, whole) in whole.iter().enumerate() {
            let sum: f32 = sounds.iter().filter_map(|sound| [&sound.left, &sound.right][side].get(at)).sum();
            assert!((sum - whole).abs() < 1e-6, "{at}: {sum} {whole}");
        }
    }
    assert!(sounds.iter().all(|sound| sound.left.iter().any(|sample| sample.abs() > 0.05)));
}

#[test]
fn a_wav_file_carries_the_song() {
    let state = kition_music_kdm::create_kdm_state("Test", ActorId::random(), &Origin::system("create")).unwrap();
    let model = SongModel::read(&state).unwrap();
    let sound = Sound::of(&score(), &make).unwrap();
    for (depth, bytes, error) in [(Depth::Int16, 2, 1.0 / 32_000.0), (Depth::Int24, 3, 1.0 / 8_000_000.0), (Depth::Float32, 4, 0.0)] {
        let file = sound.clone().into_wav(depth, &model.map).unwrap();
        let tag = MusicTag::read(&Bytes(file.clone())).unwrap().unwrap();
        assert_eq!((&tag.map, tag.origin), (&model.map, Tick::ZERO));
        assert_eq!((&file[..4], u16::from_le_bytes([file[22], file[23]]), u16::from_le_bytes([file[34], file[35]])), (&b"RIFF"[..], 2, bytes * 8));
        // The sound begins at byte 44, left and right in turn.
        let size = usize::from(bytes);
        assert_eq!(u32::from_le_bytes(file[40..44].try_into().unwrap()) as usize, sound.left.len() * 2 * size);
        for at in (0..sound.left.len()).step_by(501) {
            let sample = &file[44 + at * 2 * size..][..size];
            let read = match depth {
                Depth::Int16 => f32::from(i16::from_le_bytes(sample.try_into().unwrap())) / 32_768.0,
                Depth::Int24 => i32::from_le_bytes([0, sample[0], sample[1], sample[2]]) as f32 / 2_147_483_648.0,
                Depth::Float32 => f32::from_le_bytes(sample.try_into().unwrap()),
            };
            assert!((read - sound.left[at]).abs() <= error * 1.01, "{depth:?} {at}: {read} {}", sound.left[at]);
        }
        // The beats an editor cuts to are the song's, to the tick: 120 a minute.
        let beats = tag.beats(Tick::ZERO, Tick::new(2 * TICKS_PER_SECOND).unwrap());
        assert_eq!(beats.iter().map(|beat| beat.ticks()).collect::<Vec<_>>(), [0, TICKS_PER_SECOND / 2, TICKS_PER_SECOND, TICKS_PER_SECOND * 3 / 2]);
    }
}

struct Bytes(Vec<u8>);

impl kition_media_source::ByteReader for Bytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&self, at: u64, out: &mut [u8]) -> std::io::Result<()> {
        out.copy_from_slice(&self.0[at as usize..][..out.len()]);
        Ok(())
    }
}

fn tone(hertz: f64, level: f64, seconds: f64) -> Vec<f32> {
    (0..(seconds * f64::from(RATE)) as usize).map(|n| ((TAU * hertz * n as f64 / f64::from(RATE)).sin() * level) as f32).collect()
}

/// EBU Tech 3341, case 1: a sine of 1 kHz at −23 dB in both channels is −23 LUFS.
#[test]
fn loudness_and_peak_are_the_standards() {
    let level = 10f64.powf(-23.0 / 20.0);
    let sound = tone(1_000.0, level, 20.0);
    let measured = measure(&sound, &sound, RATE);
    assert!((measured.loudness.unwrap() + 23.0).abs() < 0.1, "{measured:?}");
    assert!((measured.peak.unwrap() + 23.0).abs() < 0.2, "{measured:?}");
    // A quarter of the sample rate, a half step off: no sample is at the top, which is 3 dB higher.
    let between: Vec<f32> = (0..48_000).map(|n| ((TAU * (f64::from(n) / 4.0 + 0.125)).sin() * 0.5) as f32).collect();
    let peak = measure(&between, &between, RATE).peak.unwrap();
    assert!((peak + 6.02).abs() < 0.3, "{peak}");
}

#[test]
fn balance_is_told_in_parts() {
    let sum = |hertz: &[f64]| -> Vec<f32> {
        let tones: Vec<Vec<f32>> = hertz.iter().map(|hertz| tone(*hertz, 0.2, 4.0)).collect();
        (0..tones[0].len()).map(|at| tones.iter().map(|tone| tone[at]).sum()).collect()
    };
    for (hertz, bands) in [
        (vec![50.0], [1.0, 0.0, 0.0]),
        (vec![1_000.0], [0.0, 1.0, 0.0]),
        (vec![12_000.0], [0.0, 0.0, 1.0]),
        (vec![50.0, 1_000.0, 12_000.0], [1.0 / 3.0; 3]),
    ] {
        let sound = sum(&hertz);
        let measured = measure(&sound, &sound, RATE).bands.unwrap();
        assert!(measured.iter().zip(bands).all(|(measured, band)| (measured - band).abs() < 0.01), "{hertz:?}: {measured:?}");
    }
}

#[test]
fn left_and_right_are_compared() {
    let (sound, silence) = (tone(440.0, 0.3, 2.0), vec![0.0; 96_000]);
    let turned: Vec<f32> = sound.iter().map(|sample| -sample).collect();
    let near = |measured: Option<f64>, value: f64| (measured.unwrap() - value).abs() < 1e-6;
    let mono = measure(&sound, &sound, RATE);
    assert!(near(mono.correlation, 1.0) && near(mono.width, 0.0));
    let against = measure(&sound, &turned, RATE);
    assert!(near(against.correlation, -1.0) && near(against.width, 1.0));
    let one = measure(&sound, &silence, RATE);
    assert!(one.correlation.is_none() && near(one.width, 0.5));
    // A quarter of a turn apart: nothing in common.
    let apart: Vec<f32> = (0..96_000).map(|n| ((TAU * 440.0 * f64::from(n) / 48_000.0).cos() * 0.3) as f32).collect();
    assert!(measure(&sound, &apart, RATE).correlation.unwrap().abs() < 1e-3);
}

#[test]
fn silence_is_found_and_has_no_level() {
    let nothing = measure(&[0.0; 96_000], &[0.0; 96_000], RATE);
    assert_eq!((nothing.loudness, nothing.peak, nothing.bands, nothing.width), (None, None, None, None));
    assert_eq!(nothing.silences, [(0, 96_000)]);
    let mut sound = tone(1_000.0, 0.5, 6.0);
    sound[48_000..48_000 + 47_000].fill(0.0);
    sound[144_000..144_000 + 60_000].fill(0.0);
    let found = measure(&sound, &sound, RATE).silences;
    assert_eq!(found.len(), 1, "a rest is no silence: {found:?}");
    assert!(found[0].0.abs_diff(144_000) <= 1 && found[0].1.abs_diff(204_000) <= 1, "{found:?}");
    assert_eq!(measure(&[], &[], RATE), kition_music_sound::Measures::default());
}

/// One rendering says what measuring the mix, a piece of it, and each stem by itself says.
#[test]
fn a_score_is_measured_in_one_rendering() {
    let score = score();
    let whole = Sound::of(&score, &make).unwrap();
    let part = 12_345..31_000;
    let ask = Ask { stretch: 0..u64::MAX, sections: vec![0..9_000, 12_345..31_000], strips: true };
    let heard = listen(&score, &ask, &make).unwrap();
    assert_eq!((heard.length, heard.sample_rate, heard.is_cut), (whole.left.len() as u64, RATE, false));
    assert_eq!(heard.mix, measure(&whole.left, &whole.right, RATE));
    let piece = measure(&whole.left[part.clone()], &whole.right[part.clone()], RATE);
    assert_eq!(heard.sections[1], piece);
    for at in stems(&score) {
        let stem = Sound::of(&stem(&score, at), &make).unwrap();
        let (alone, strip) = (measure(&stem.left, &stem.right, RATE), &heard.strips[at]);
        assert!((alone.energy / strip.energy - 1.0).abs() < 1e-6, "strip {at}: {alone:?} {strip:?}");
        assert!((alone.peak.unwrap() - strip.peak.unwrap()).abs() < 1e-3, "strip {at}");
    }
    assert_eq!(heard.strips[5].loudness, None);
    // Only a stretch of it, and only the mix.
    let part = 0..20_000;
    let ask = Ask { stretch: 12_345..31_000, sections: vec![part], strips: false };
    let some = listen(&score, &ask, &make).unwrap();
    assert_eq!((some.mix, some.strips.len()), (piece, 0));
    assert_eq!(some.sections[0], measure(&whole.left[12_345..20_000], &whole.right[12_345..20_000], RATE));
    assert_eq!(listen(&score, &Ask::mix(), &make).unwrap().mix, heard.mix);
}

/// The bass plays 16 notes at once: of 20 four end early, and none of 16.
#[test]
fn notes_at_once_are_counted() {
    let bass = kition_media_music::synth::instrument_info("bass").unwrap();
    assert_eq!(bass.voices, 16);
    let chord = |count: u64| {
        let note = |n: u64| PartNote { key: n, start: 100, end: 9_000, pitch: 30.0 + n as f32, velocity: 0.5 };
        let part = Part { strip: 1, instrument: "bass".into(), notes: (0..count).map(note).collect(), ..Part::default() };
        let score = Score { sample_rate: RATE, length: 9_000, parts: vec![part], mix: Graph { strips: vec![Strip::default(); 2], master: 0 } };
        listen(&score, &Ask::mix(), &kition_media_music::synth::create_instrument).unwrap().voices
    };
    assert_eq!(chord(16), [Voices { strip: 1, most: 16, stolen: 0 }]);
    assert_eq!(chord(20), [Voices { strip: 1, most: 16, stolen: 4 }]);
}

/// A flute plays one note at a time. A phrase of notes that run into one another is how it is played, and
/// of a chord it plays one note.
#[test]
fn a_phrase_of_one_voice_loses_no_note() {
    assert_eq!(kition_media_music::synth::instrument_info("flute").unwrap().voices, 1);
    let lost = |starts: &[u64]| {
        let note = |(n, start): (u64, &u64)| PartNote { key: n, start: *start, end: start + 13_000, pitch: 70.0 + n as f32, velocity: 0.5 };
        let part = Part { strip: 1, instrument: "flute".into(), notes: (0..).zip(starts).map(note).collect(), ..Part::default() };
        let score = Score { sample_rate: RATE, length: 60_000, parts: vec![part], mix: Graph { strips: vec![Strip::default(); 2], master: 0 } };
        listen(&score, &Ask::mix(), &kition_media_music::synth::create_instrument).unwrap().voices[0].stolen
    };
    assert_eq!(lost(&[0, 12_000, 24_000, 36_000]), 0);
    assert_eq!(lost(&[0, 100, 200, 24_000, 24_000]), 3);
}

/// A limiter looks ahead, so what it is in is rendered from before the start: notes at the start are
/// still counted there, and not where that ended.
#[test]
fn a_note_is_counted_where_it_starts() {
    let note = |n: u64| PartNote { key: n, start: 0, end: 9_000, pitch: 30.0 + n as f32, velocity: 0.5 };
    let part = Part { strip: 1, instrument: "bass".into(), notes: (0..20).map(note).collect(), ..Part::default() };
    let limiter = Insert { effect: "limiter".into(), params: Vec::new(), enabled: true, mix: Lane::fixed(1.0) };
    let master = Strip { inserts: vec![limiter], ..Strip::default() };
    let score = Score { sample_rate: RATE, length: 9_000, parts: vec![part], mix: Graph { strips: vec![master, Strip::default()], master: 0 } };
    for (stretch, stolen) in [(0..48, 4), (240..288, 0), (0..u64::MAX, 4)] {
        let ask = Ask { stretch: stretch.clone(), sections: Vec::new(), strips: false };
        let heard = listen(&score, &ask, &kition_media_music::synth::create_instrument).unwrap();
        assert_eq!(heard.voices, [Voices { strip: 1, most: 16, stolen }], "{stretch:?}");
    }
}

#[test]
fn a_sound_measures_the_same_in_pieces() {
    let sound = Sound::of(&score(), &make).unwrap();
    let whole = measure(&sound.left, &sound.right, RATE);
    for cut in [1, 64, 4_801] {
        let mut meter = Meter::new(RATE);
        sound.left.chunks(cut).zip(sound.right.chunks(cut)).for_each(|(left, right)| meter.push(left, right));
        assert_eq!(meter.measures(), whole, "in pieces of {cut}");
    }
}

#[test]
fn a_score_is_rendered_a_little_at_a_time() {
    let whole = Sound::of(&score(), &make).unwrap();
    let mut rendering = Rendering::new(&score(), &make).unwrap();
    let mut last = rendering.progress();
    assert_eq!(last, 0.0);
    while !rendering.step(5_000) {
        assert!(rendering.progress() >= last && rendering.progress() <= 1.0);
        last = rendering.progress();
    }
    assert_eq!((rendering.progress(), &rendering.sound), (1.0, &whole));
}

/// A track of recordings is a stem like any other, sample for sample what the recording is, and has no
/// voices to count.
#[test]
fn recordings_are_rendered_and_measured() {
    let own = |side: f32| -> Vec<f32> { (0..20_000).map(|at| side * (TAU * 330.0 * f64::from(at) / f64::from(RATE)).sin() as f32).collect() };
    let sound = kition_media_music::synth::Sound { left: own(0.5), right: own(-0.25), ..Default::default() };
    let sounds: Sounds = [(7, std::sync::Arc::new(sound.clone()))].into();
    // 99 whole turns of the tone.
    let take = Take { key: 1, sound: 7, start: 10_000, end: 24_400, from: 1_600 };
    let mut score = score();
    score.parts.push(Part { strip: 5, takes: vec![take], ..Part::default() });
    assert_eq!(stems(&score), [1, 4, 5]);
    let alone = stem(&score, 5);
    let mut rendering = Rendering::with_sounds(&alone, &make, &sounds).unwrap();
    while !rendering.step(997) {}
    for (out, own) in [(&rendering.sound.left, &sound.left), (&rendering.sound.right, &sound.right)] {
        assert!(out[..10_000].iter().chain(&out[24_400..]).all(|sample| *sample == 0.0));
        assert_eq!(out[10_000..24_400], own[1_600..16_000]);
    }
    let ask = Ask { strips: true, ..Ask::mix() };
    let heard = listen_with(&score, &ask, &make, &sounds).unwrap();
    assert_eq!(heard.voices.iter().map(|voices| voices.strip).collect::<Vec<_>>(), [1, 2, 3]);
    // A sine at half of full scale peaks at -6 dB.
    assert!((heard.strips[5].peak.unwrap() + 6.02).abs() < 0.1, "{:?}", heard.strips[5].peak);
    let silent = listen(&score, &ask, &make).unwrap();
    assert_eq!(silent.strips[5].peak, None, "a sound that is not there is silence");
}
