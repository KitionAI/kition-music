//! A song to run commands on, and what must hold after each of them.
#![allow(dead_code)]

use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin, Tx};
use kition_music_kdm::{BEATS_PER_QUARTER, SongModel, create_kdm_state, fields, file, root_id};
use kition_music_model::params::Params;
use kition_music_model::{Edit, recordings};
use serde_json::{Value, json};

pub const QUARTER: i64 = BEATS_PER_QUARTER;
pub const BAR: i64 = 4 * QUARTER;

pub fn id(text: &str) -> ObjectId {
    ObjectId::from_string(text)
}

/// Creates an object in a list of another.
pub fn add(tx: &mut Tx<'_>, owner: &str, field: &str, ty: &str, name: &str, value: Value) {
    tx.create_with_id(ty, &id(name), fields(value)).unwrap();
    let at = tx.list_items(&id(owner), field).unwrap().len();
    tx.list_insert(&id(owner), field, at, &id(name)).unwrap();
}

pub fn track(kind: &str) -> Value {
    json!({ "name": kind, "kind": kind, "volume": -6, "pan": 0 })
}

pub fn clip(start: i64, duration: i64, pattern: &str) -> Value {
    json!({ "start": start, "duration": duration, "pattern": pattern, "sourceIn": 0 })
}

pub fn note(start: i64, pitch: u8) -> Value {
    json!({ "start": start, "duration": QUARTER, "pitch": pitch, "velocity": 0.8 })
}

pub fn write(state: &mut KdmState, write: impl FnOnce(&mut Tx<'_>)) {
    state
        .transact(&Origin::person("person:test"), |tx| {
            write(tx);
            Ok(())
        })
        .unwrap();
}

/// A healthy song: lead and bass into the submix `room`, each with an instrument, an effect with an
/// automation, a send, two sections and a pattern both tracks play.
pub fn song() -> KdmState {
    let mut state = create_kdm_state("Test", ActorId::random(), &Origin::system("create")).unwrap();
    write(&mut state, |tx| {
        for (name, kind) in [("lead", "instrument"), ("bass", "instrument"), ("room", "submix")] {
            tx.create_with_id("Track", &id(name), fields(track(kind))).unwrap();
            let at = tx.list_items(&root_id(), "tracks").unwrap().len() - 1;
            tx.list_insert(&root_id(), "tracks", at, &id(name)).unwrap();
        }
        for name in ["lead", "bass"] {
            let instrument = format!("{name}-sound");
            tx.create_with_id("Instrument", &id(&instrument), fields(json!({ "kind": "subtractive" }))).unwrap();
            tx.map_set(&id(&instrument), "params", "cutoff", json!(800)).unwrap();
            tx.set(&id(name), "instrument", json!(instrument)).unwrap();
        }
        tx.set(&id("bass"), "output", json!("room")).unwrap();
        add(tx, "lead", "effects", "Effect", "echo", json!({ "kind": "delay", "enabled": true, "mix": 0.3 }));
        add(
            tx,
            "echo",
            "automations",
            "Automation",
            "swell",
            json!({ "param": "mix", "keys": [{ "time": 0, "value": 0 }, { "time": BAR, "value": 1, "easing": "hold" }] }),
        );
        add(tx, "lead", "sends", "Send", "to-room", json!({ "submix": "room", "level": -12 }));
        add(tx, "song", "sections", "Section", "intro", json!({ "name": "Intro", "start": 0, "duration": 2 * BAR, "fit": "fixed" }));
        add(
            tx,
            "song",
            "sections",
            "Section",
            "main",
            json!({ "name": "Main", "start": 2 * BAR, "duration": 4 * BAR, "fit": "repeat", "phrase": BAR }),
        );
        add(tx, "song", "patterns", "Pattern", "riff", json!({ "name": "Riff", "duration": BAR }));
        for (at, pitch) in [(0, 60), (1, 64), (2, 67)] {
            add(tx, "riff", "notes", "Note", &format!("n{at}"), note(at * QUARTER, pitch));
        }
        add(tx, "lead", "clips", "Clip", "c1", clip(0, 2 * BAR, "riff"));
        add(tx, "lead", "clips", "Clip", "c2", clip(2 * BAR, BAR, "riff"));
        add(tx, "bass", "clips", "Clip", "c3", clip(0, 6 * BAR, "riff"));
    });
    state
}

/// How many ticks a second has.
pub const SECOND: i64 = 254_016_000_000;

/// A song commands run on. After every one: what it was given and what it answers are as the
/// catalogue says, the song's rules hold without repair, undo gives the song back as it was and redo
/// the song the command made; a command that refuses changes nothing.
pub struct Bench {
    pub state: KdmState,
    pub model: SongModel,
}

impl Bench {
    pub fn new() -> Bench {
        Bench::on(song())
    }

    pub fn on(state: KdmState) -> Bench {
        let model = SongModel::read(&state).unwrap();
        Bench { state, model }
    }

    pub fn try_run(&mut self, command: &str, params: Value) -> Result<Value, String> {
        let known = kition_music_model::catalogue::commands(true, true).into_iter().find(|known| known.id == command).unwrap();
        let schema = known.schema.unwrap();
        kition_kit::schema::refuse_unknown(command, &schema, &params).unwrap();
        let before = self.state.state_json().unwrap();
        let model = &self.model;
        let done = self.state.transact(&Origin::person("person:test"), |tx| {
            kition_music_model::run(model, tx, command, &params).map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
        });
        let answer = match done {
            Ok(answer) => answer,
            Err(error) => {
                assert_eq!(self.state.state_json().unwrap(), before, "{command} refused and changed the song");
                return Err(error.to_string());
            }
        };
        kition_kit::schema::check_params(&schema, params.as_object().unwrap()).unwrap_or_else(|why| panic!("{command} {params}: {why}"));
        check_answer(command, &answer);
        let after = self.state.state_json().unwrap();
        assert!(!file::repair_once(&mut self.state).unwrap(), "{command} left something to repair");
        if after != before {
            self.state.undo().unwrap();
            assert_eq!(self.state.state_json().unwrap(), before, "undo of {command}");
            self.state.redo().unwrap();
            assert_eq!(self.state.state_json().unwrap(), after, "redo of {command}");
        }
        self.model = SongModel::read(&self.state).unwrap();
        Ok(answer)
    }

    /// `recording.add` of a file the host keeps, 64 times `digit` its hash, that sounds for `duration`
    /// ticks. The open document runs this command, as it reads the file.
    pub fn try_record(&mut self, name: &str, digit: char, duration: i64) -> Result<Value, String> {
        let asset = AssetRef::new(&digit.to_string().repeat(64), "audio/wav").with_size(1_000);
        let (model, params) = (&self.model, json!({ "name": name }));
        let done = self.state.transact(&Origin::person("person:test"), |tx| {
            recordings::add(&mut Edit { model, tx }, Params::new(&params).unwrap(), &asset, duration)
                .map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))
        });
        let answer = done.map_err(|error| error.to_string())?;
        check_answer("recording.add", &answer);
        assert!(!file::repair_once(&mut self.state).unwrap());
        self.model = SongModel::read(&self.state).unwrap();
        Ok(answer)
    }

    pub fn run(&mut self, command: &str, params: Value) -> Value {
        self.try_run(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
    }

    /// The command refuses, and says each of `words`.
    pub fn refuses(&mut self, command: &str, params: Value, words: &[&str]) {
        let Err(error) = self.try_run(command, params.clone()) else { panic!("{command} {params} is refused") };
        for word in words {
            assert!(error.contains(word), "{command} {params}: {error:?} says {word:?}");
        }
    }

    pub fn read(&self, command: &str, params: Value) -> Value {
        let answer = kition_music_model::read(&self.model, command, &params).unwrap();
        check_answer(command, &answer);
        answer
    }

    /// The clips of a track: start and length in quarter notes, and the pattern.
    pub fn clips(&self, track: &str) -> Vec<(f64, f64, String)> {
        let quarters = |units: i64| units as f64 / QUARTER as f64;
        let track = self.model.track(&id(track)).unwrap();
        let mut clips: Vec<_> = track
            .clips
            .iter()
            .map(|clip| (quarters(clip.start.units()), quarters(clip.duration.units()), clip.pattern.as_ref().unwrap().as_str().to_owned()))
            .collect();
        clips.sort_by(|a, b| a.0.total_cmp(&b.0));
        clips
    }

    /// The sections: name, start and length in bars.
    pub fn sections(&self) -> Vec<(String, i64, i64)> {
        self.model.sections.iter().map(|section| (section.name.clone(), section.start.units() / BAR, section.duration.units() / BAR)).collect()
    }

    /// What is heard: when every note of every track starts and stops, by the clock.
    pub fn heard(&self) -> Vec<(String, i64, i64, u8)> {
        let timing = self.model.map.timing().unwrap();
        let mut heard = Vec::new();
        for track in &self.model.tracks {
            for clip in track.clips.iter().filter(|clip| !clip.muted) {
                let pattern = self.model.pattern(clip.pattern.as_ref().unwrap()).unwrap();
                let (start, length) = (clip.start.units(), clip.duration.units());
                let mut pass = start - clip.source_in.units();
                while pass < start + length {
                    for note in pattern.notes.iter().filter(|note| !note.muted && note.start < pattern.duration) {
                        let at = pass + note.start.units();
                        if at >= start && at < start + length {
                            let end = (at + note.duration.units()).min(start + length);
                            let tick = |at: i64| timing.tick_at(kition_music_kdm::Beat::new(at).unwrap()).unwrap().ticks();
                            heard.push((track.name.clone(), tick(at), tick(end), note.pitch));
                        }
                    }
                    pass += pattern.duration.units();
                }
            }
        }
        heard.sort();
        heard
    }
}

fn check_answer(command: &str, answer: &Value) {
    let known = kition_music_model::catalogue::commands(true, true).into_iter().find(|known| known.id == command).unwrap();
    match known.output_schema {
        Some(output) => kition_kit::schema::check_params(&json!({ "answer": output }), json!({ "answer": answer }).as_object().unwrap())
            .unwrap_or_else(|why| panic!("{command} answers {answer}: {why}")),
        None => assert_eq!(*answer, json!({}), "{command} answers what its catalogue entry does not say"),
    }
}

/// The id an answer gives, without what is written before it.
pub fn bare(answer: &Value) -> String {
    answer["id"].as_str().unwrap().split_once(':').unwrap().1.to_owned()
}
