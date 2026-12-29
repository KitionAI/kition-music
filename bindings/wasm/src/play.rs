//! What the page's editor asks to show and to play the song while it is edited: its tempos, the notes
//! of patterns that changed, and the score as the player takes it.

use kition_media_music::{Click, Plan};
use kition_music_kdm::{Beat, Pattern, types};
use kition_music_model::params::typed;
use kition_music_model::score::{score, tail};
use kition_music_model::timeline::{bar_lines, tempo_steps};
use serde_json::{Map, Value, json};

use crate::MusicDocument;

/// FNV-1a, 64 bits: tells one list of notes, or one id, from another.
struct Print(u64);

impl Print {
    const fn new() -> Print {
        Print(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

fn print_of(pattern: &Pattern) -> String {
    let mut print = Print::new();
    for note in &pattern.notes {
        print.add(note.id.as_str().as_bytes());
        print.add(&note.start.units().to_le_bytes());
        print.add(&note.duration.units().to_le_bytes());
        print.add(&note.velocity.to_bits().to_le_bytes());
        print.add(&[note.pitch, u8::from(note.muted)]);
    }
    format!("{:016x}", print.0)
}

impl MusicDocument {
    /// The tempos as the song is played, a ramp step by step: from which beat on, in thousandths of a
    /// beat a minute.
    pub fn song_tempos(&self) -> Value {
        json!(tempo_steps(&self.model().map))
    }

    /// The notes of every pattern whose print is not the one in `known`: `{pattern: {print, notes}}`,
    /// each note as `[id, start, duration, pitch, velocity, muted]`.
    pub fn pattern_notes(&self, known: &Value) -> Value {
        let mut out = Map::new();
        for pattern in self.model().patterns() {
            let (Value::String(id), print) = (typed(types::PATTERN, &pattern.id), print_of(pattern)) else { continue };
            if known.get(&id).and_then(Value::as_str) == Some(&print) {
                continue;
            }
            let notes: Vec<Value> = pattern
                .notes
                .iter()
                .map(|note| json!([typed(types::NOTE, &note.id), note.start.units(), note.duration.units(), note.pitch, note.velocity, note.muted]))
                .collect();
            out.insert(id, json!({ "print": print, "notes": notes }));
        }
        Value::Object(out)
    }

    /// The song as the player takes it: the score an export renders, each strip known by its track, and
    /// where the metronome clicks.
    pub fn play_plan(&self) -> Result<Vec<u8>, String> {
        let model = self.model();
        let keys = model.tracks.iter().map(|track| {
            let mut print = Print::new();
            print.add(track.id.as_str().as_bytes());
            print.0
        });
        let end = model.end().max(Beat::new(1).unwrap_or_default());
        let rate = model.sample_rate;
        let timing = crate::sound::timing(model)?;
        let clicks = bar_lines(&model.map, end).into_iter().map(|(beat, strong)| Click { at: crate::sound::beat_at(&timing, beat, rate), strong });
        Ok(Plan { score: score(model, rate)?, keys: keys.collect(), clicks: clicks.collect() }.to_bytes())
    }

    /// What the player waits for when the song is over and nothing is heard, in samples: `rings`, up to where a
    /// sampler is at a recording it plays to its end, and `echo`, the longest silence the delays leave between a
    /// sound and what is still to come of it. An export waits for both too.
    pub fn play_tail(&self) -> Result<Value, String> {
        let model = self.model();
        let tail = tail(model, &score(model, model.sample_rate)?);
        Ok(json!({ "rings": tail.rings, "echo": tail.echo }))
    }
}
