//! The instruments and the effects a song is made with, and their parameters.

use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_media_audio_dsp::effects::effect_info;
use kition_media_audio_dsp::{ParamSpec, Unit};
use kition_media_music::synth::{InstrumentInfo, Pitches, Preset, instrument_info, instruments};
use serde_json::{Map, Value, json};

use crate::params::{Result, invalid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Instrument,
    Effect,
}

/// An instrument or an effect as it is chosen.
#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub kind: &'static str,
    pub name: &'static str,
    pub params: &'static [ParamSpec],
    /// What only an instrument has: its presets, the pitches it is made for and how many notes it plays
    /// at once.
    pub instrument: Option<&'static InstrumentInfo>,
}

impl From<&'static InstrumentInfo> for Sound {
    fn from(info: &'static InstrumentInfo) -> Self {
        Sound { kind: info.id, name: info.name, params: info.params, instrument: Some(info) }
    }
}

/// The effects of Kition Base that music uses.
pub const EFFECTS: &[&str] =
    &["simpleEq", "parametricEq", "compressor", "gate", "limiter", "delay", "reverb", "chorusFlanger", "phaser", "distortion", "stereoWidth"];

/// The presets whose notes are not heard at once: about how many thousandths of a second pass from the start of
/// a note that begins a phrase until it has half the loudness it holds, on the pitches in the middle of the
/// instrument's range. A bow or a breath takes that long, and somebody who writes for a picture has to know it.
/// The test `a_preset_says_when_it_is_heard` measures them all, and that the others need less than 40.
const SLOW: &[(&str, i64)] = &[
    ("warmPad", 320),
    ("softStrings", 120),
    ("stringSection", 80),
    ("slowStrings", 200),
    ("darkStrings", 100),
    ("quickStrings", 80),
    ("soloFlute", 50),
    ("plainFlute", 50),
    ("softFlute", 50),
    ("singingFlute", 50),
    ("soloFiddle", 70),
    ("plainFiddle", 70),
    ("softFiddle", 70),
    ("cryingFiddle", 70),
];

pub fn all(family: Family) -> Vec<Sound> {
    match family {
        Family::Instrument => instruments().map(Sound::from).collect(),
        Family::Effect => EFFECTS.iter().filter_map(|kind| find(Family::Effect, kind)).collect(),
    }
}

pub fn find(family: Family, kind: &str) -> Option<Sound> {
    match family {
        Family::Instrument => instrument_info(kind).map(Sound::from),
        Family::Effect => {
            let info = EFFECTS.contains(&kind).then(|| effect_info(kind)).flatten();
            info.map(|info| Sound { kind: info.id, name: info.name, params: info.params, instrument: None })
        }
    }
}

/// The instrument or effect of this kind, or a refusal that names the ones there are.
pub fn need(family: Family, kind: &str) -> Result<Sound> {
    find(family, kind).ok_or_else(|| {
        let known: Vec<&str> = all(family).iter().map(|sound| sound.kind).collect();
        invalid(format!("`kind` is {kind:?}: it is one of {}", known.join(", ")))
    })
}

impl Sound {
    pub fn param(&self, id: &str) -> Option<&'static ParamSpec> {
        self.params.iter().find(|param| param.id == id)
    }

    /// `value` for the parameter `id`, or a refusal that names the range or the parameters there are.
    pub fn check(&self, id: &str, value: &Value) -> Result<f64> {
        let param = self.param(id).ok_or_else(|| {
            let known: Vec<&str> = self.params.iter().map(|param| param.id).collect();
            invalid(format!("{} has no parameter `{id}`: it has {}", self.kind, known.join(", ")))
        })?;
        value
            .as_f64()
            .filter(|number| (exact(param.min)..=exact(param.max)).contains(number))
            .ok_or_else(|| invalid(format!("`params.{id}` is {value}: {} takes {} to {}{}", self.kind, param.min, param.max, unit_text(param))))
    }

    /// The parameters given, checked. `null` stands for the sound's own value.
    pub fn check_all<'a>(&self, params: &'a Map<String, Value>) -> Result<Vec<(&'a str, Option<f64>)>> {
        params.iter().map(|(id, value)| Ok((id.as_str(), if value.is_null() { self.known(id)? } else { Some(self.check(id, value)?) }))).collect()
    }

    fn known(&self, id: &str) -> Result<Option<f64>> {
        if self.param(id).is_some() { Ok(None) } else { self.check(id, &Value::Null).map(Some) }
    }

    /// The preset with this id, or a refusal that names the ones there are.
    pub fn preset(&self, id: &str) -> Result<&'static Preset> {
        let presets = self.instrument.map_or(&[][..], |info| info.presets);
        presets.iter().find(|preset| preset.id == id).ok_or_else(|| {
            let known: Vec<&str> = presets.iter().map(|preset| preset.id).collect();
            invalid(format!("`preset` is {id:?}: {} has {}", self.kind, known.join(", ")))
        })
    }

    /// Whether the sound is made for a pitch: a drum there is, or a note in an instrument's range.
    pub fn plays(&self, pitch: u8) -> bool {
        self.instrument.is_none_or(|info| info.pitches.contains(pitch))
    }

    /// The sound as `preset.list` answers it among all the others: what it is called, and what its presets
    /// are called in commands. With every parameter the list would be longer than what an agent is given of an
    /// answer.
    pub fn brief(&self) -> Value {
        let mut said = json!({ "kind": self.kind, "name": self.name });
        if let (Some(fields), Some(info)) = (said.as_object_mut(), self.instrument) {
            if let Pitches::Range(lowest, highest) = info.pitches {
                fields.insert("lowest".into(), json!(lowest));
                fields.insert("highest".into(), json!(highest));
            }
            tell_recorded(info, fields);
            fields.insert("presets".into(), info.presets.iter().map(|preset| json!({ "preset": preset.id })).collect());
        }
        said
    }

    /// The sound as `preset.list` answers it by itself, with its parameters.
    pub fn describe(&self) -> Value {
        let params: Vec<Value> = self
            .params
            .iter()
            .map(|param| {
                let mut said = json!({ "param": param.id, "name": param.name, "minimum": exact(param.min), "maximum": exact(param.max), "default": exact(param.default) });
                if let (Some(fields), Some(unit)) = (said.as_object_mut(), unit_word(param.unit)) {
                    fields.insert("unit".into(), json!(unit));
                }
                if let (Some(fields), false) = (said.as_object_mut(), param.choices.is_empty()) {
                    fields.insert("choices".into(), json!(param.choices));
                }
                said
            })
            .collect();
        let mut said = json!({ "kind": self.kind, "name": self.name, "params": params });
        if let (Some(fields), Some(info)) = (said.as_object_mut(), self.instrument) {
            match info.pitches {
                Pitches::Range(lowest, highest) => {
                    fields.insert("lowest".into(), json!(lowest));
                    fields.insert("highest".into(), json!(highest));
                }
                Pitches::Drums(drums) => {
                    fields.insert("drums".into(), drums.iter().map(|drum| json!({ "pitch": drum.pitch, "name": drum.name })).collect());
                }
            }
            tell_recorded(info, fields);
            let presets = info.presets.iter().map(|preset| {
                let said = json!({ "preset": preset.id, "name": preset.name, "params": preset_params(preset) });
                told(preset, said)
            });
            fields.insert("presets".into(), presets.collect());
        }
        said
    }
}

/// Says of an instrument that plays recordings of a real one that it does.
fn tell_recorded(info: &InstrumentInfo, fields: &mut Map<String, Value>) {
    if info.recorded {
        fields.insert("recorded".into(), json!(true));
    }
}

/// `said` of a preset, with `heardAfter` when its notes are not heard at once.
fn told(preset: &Preset, mut said: Value) -> Value {
    if let (Some(fields), Some((_, after))) = (said.as_object_mut(), SLOW.iter().find(|(id, _)| *id == preset.id)) {
        fields.insert("heardAfter".into(), json!(after * TICKS_PER_SECOND / 1_000));
    }
    said
}

/// A preset's parameters, by name.
pub fn preset_params(preset: &Preset) -> Map<String, Value> {
    preset.params.iter().map(|(id, value)| ((*id).to_owned(), json!(exact(*value)))).collect()
}

/// The number written in the table: `0.1`, not the nearest single-precision number to it.
fn exact(value: f32) -> f64 {
    value.to_string().parse().unwrap_or_else(|_| f64::from(value))
}

fn unit_word(unit: Unit) -> Option<&'static str> {
    Some(match unit {
        Unit::Decibels => "dB",
        Unit::Hertz => "Hz",
        Unit::Milliseconds => "ms",
        Unit::Seconds => "s",
        Unit::Percent => "%",
        Unit::Semitones => "semitone",
        Unit::Bpm => "bpm",
        _ => return None,
    })
}

fn unit_text(param: &ParamSpec) -> String {
    match unit_word(param.unit) {
        Some(unit) => format!(" {unit}"),
        None if !param.choices.is_empty() => {
            format!(" ({})", param.choices.iter().enumerate().map(|(at, choice)| format!("{at} {choice}")).collect::<Vec<_>>().join(", "))
        }
        None => String::new(),
    }
}
