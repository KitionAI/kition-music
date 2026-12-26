//! Reading command parameters: what is missing or wrong is an `invalid-params` that names it.

use kition_kit::kdm::ObjectId;
use kition_kit::session::KitError;
use kition_music_kdm::{Beat, MAX_BEATS, types};
use serde_json::{Map, Value};

pub type Result<T> = std::result::Result<T, KitError>;

/// The most objects one command changes: all the notes of the fullest pattern.
pub const MAX_OBJECTS: usize = 20_000;

pub fn invalid(message: impl std::fmt::Display) -> KitError {
    KitError::new(format!("invalid-params: {message}"))
}

pub fn not_found(message: impl std::fmt::Display) -> KitError {
    KitError::new(format!("not-found: {message}"))
}

/// There is no object of the type `ty` with this id.
pub fn missing(ty: &str, id: &ObjectId) -> KitError {
    not_found(format!("there is no {}", named(ty, id)))
}

/// What is written before the id of an object where it is read and written: `note:…`.
pub const PREFIXES: [(&str, &str); 10] = [
    (types::SECTION, "section:"),
    (types::TRACK, "track:"),
    (types::INSTRUMENT, "instrument:"),
    (types::EFFECT, "effect:"),
    (types::SEND, "send:"),
    (types::PATTERN, "pattern:"),
    (types::NOTE, "note:"),
    (types::CLIP, "clip:"),
    (types::RECORDING, "recording:"),
    (types::AUTOMATION, "automation:"),
];

/// An id as it is read and written: `track:…` for the track `…`.
pub fn typed(ty: &str, id: &ObjectId) -> Value {
    Value::String(named(ty, id))
}

/// The id as commands and answers name the object: `track:…`.
pub fn named(ty: &str, id: &ObjectId) -> String {
    let prefix = PREFIXES.iter().find(|(of, _)| *of == ty).map_or("", |(_, prefix)| prefix);
    format!("{prefix}{}", id.as_str())
}

/// The object an id names, with or without what is written before it.
pub fn bare(text: &str) -> ObjectId {
    ObjectId::from_string(PREFIXES.iter().find_map(|(_, prefix)| text.strip_prefix(prefix)).unwrap_or(text))
}

/// A command's parameters, or one object among them.
#[derive(Clone, Copy)]
pub struct Params<'a> {
    map: &'a Map<String, Value>,
    /// Where the object is in the parameters, for messages: `notes[3].`.
    at: Option<(&'a str, usize)>,
}

impl<'a> Params<'a> {
    pub fn new(value: &'a Value) -> Result<Self> {
        Ok(Self { map: value.as_object().ok_or_else(|| invalid("params must be an object"))?, at: None })
    }

    fn name(&self, key: &str) -> String {
        self.at.map_or_else(|| format!("`{key}`"), |(list, index)| format!("`{list}[{index}].{key}`"))
    }

    /// What is given for `key`; `null` is not given.
    pub fn given(&self, key: &str) -> Option<&'a Value> {
        self.map.get(key).filter(|value| !value.is_null())
    }

    /// Whether `key` is `null`: an optional value to take away.
    pub fn cleared(&self, key: &str) -> bool {
        self.map.get(key).is_some_and(Value::is_null)
    }

    pub fn wrong(&self, key: &str, is: impl std::fmt::Display) -> KitError {
        invalid(format!("{} {is}", self.name(key)))
    }

    fn need<T>(&self, key: &str, found: Option<T>, what: &str) -> Result<T> {
        found.ok_or_else(|| self.wrong(key, format!("is required: {what}")))
    }

    pub fn opt_text(&self, key: &str) -> Result<Option<&'a str>> {
        self.given(key).map(|value| value.as_str().ok_or_else(|| self.wrong(key, "must be a string"))).transpose()
    }

    pub fn text(&self, key: &str) -> Result<&'a str> {
        self.need(key, self.opt_text(key)?, "a string")
    }

    /// A name: 1 to 200 characters, not blank.
    pub fn title(&self, key: &str) -> Result<&'a str> {
        let name = self.text(key)?;
        if name.trim().is_empty() || name.chars().count() > 200 { Err(self.wrong(key, "must be 1 to 200 characters, not blank")) } else { Ok(name) }
    }

    pub fn word(&self, key: &str, words: &[&'static str]) -> Result<Option<&'static str>> {
        let Some(text) = self.opt_text(key)? else { return Ok(None) };
        words
            .iter()
            .find(|word| **word == text)
            .copied()
            .map(Some)
            .ok_or_else(|| self.wrong(key, format!("is one of {}, not {text:?}", words.join(", "))))
    }

    pub fn flag(&self, key: &str) -> Result<Option<bool>> {
        self.given(key).map(|value| value.as_bool().ok_or_else(|| self.wrong(key, "must be true or false"))).transpose()
    }

    pub fn number(&self, key: &str, least: f64, most: f64) -> Result<Option<f64>> {
        let Some(value) = self.given(key) else { return Ok(None) };
        value
            .as_f64()
            .filter(|number| (least..=most).contains(number))
            .map(Some)
            .ok_or_else(|| self.wrong(key, format!("is {value}: it is a number from {least} to {most}")))
    }

    pub fn whole(&self, key: &str, least: i64, most: i64) -> Result<Option<i64>> {
        let Some(value) = self.given(key) else { return Ok(None) };
        value
            .as_i64()
            .or_else(|| value.as_f64().filter(|number| number.fract() == 0.0).map(|number| number as i64))
            .filter(|number| (least..=most).contains(number))
            .map(Some)
            .ok_or_else(|| self.wrong(key, format!("is {value}: it is a whole number from {least} to {most}")))
    }

    fn units(&self, key: &str, least: i64) -> Result<Option<i64>> {
        let Some(value) = self.given(key) else { return Ok(None) };
        let units = value.as_i64().filter(|units| (least..=MAX_BEATS).contains(units));
        units.map(Some).ok_or_else(|| {
            let read = Beat::from_value(value).map_or_else(|_| value.to_string(), Beat::quarters_text);
            let bound = if least > 0 {
                "above 0"
            } else if least == 0 {
                "0 or later"
            } else {
                "within 65536 either way"
            };
            self.wrong(key, format!("is {read}: it is quarter notes, {bound}, at most 65536"))
        })
    }

    /// A position, from 0.
    pub fn position(&self, key: &str) -> Result<Option<i64>> {
        self.units(key, 0)
    }

    /// A length, above 0.
    pub fn length(&self, key: &str) -> Result<Option<i64>> {
        self.units(key, 1)
    }

    /// A distance, either way.
    pub fn distance(&self, key: &str) -> Result<Option<i64>> {
        self.units(key, -MAX_BEATS)
    }

    pub fn require<T>(&self, key: &str, found: Option<T>) -> Result<T> {
        found.ok_or_else(|| self.wrong(key, "is required"))
    }

    pub fn opt_id(&self, key: &str) -> Result<Option<ObjectId>> {
        Ok(self.opt_text(key)?.map(bare))
    }

    pub fn id(&self, key: &str) -> Result<ObjectId> {
        Ok(bare(self.text(key)?))
    }

    /// Ids, each once, at least one.
    pub fn ids(&self, key: &str) -> Result<Vec<ObjectId>> {
        let list = self.given(key).and_then(Value::as_array).ok_or_else(|| self.wrong(key, "must be a list of ids"))?;
        if list.is_empty() || list.len() > MAX_OBJECTS {
            return Err(self.wrong(key, format!("holds {} ids: it is 1 to {MAX_OBJECTS}", list.len())));
        }
        let mut seen = std::collections::HashSet::with_capacity(list.len());
        let mut ids = Vec::with_capacity(list.len());
        for (index, item) in list.iter().enumerate() {
            let id = item.as_str().map(bare).ok_or_else(|| invalid(format!("`{key}[{index}]` must be an id, a string")))?;
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    /// The objects of a list, each to be read with these same functions. None when it is not given.
    pub fn objects(&self, key: &'a str, most: usize) -> Result<Option<Vec<Params<'a>>>> {
        let Some(value) = self.given(key) else { return Ok(None) };
        let list = value.as_array().ok_or_else(|| self.wrong(key, "must be a list of objects"))?;
        if list.len() > most {
            return Err(self.wrong(key, format!("holds {} objects: one command takes at most {most}; send the rest in the next step", list.len())));
        }
        list.iter()
            .enumerate()
            .map(|(index, item)| {
                item.as_object()
                    .map(|map| Params { map, at: Some((key, index)) })
                    .ok_or_else(|| invalid(format!("`{key}[{index}]` must be an object")))
            })
            .collect::<Result<_>>()
            .map(Some)
    }

    pub fn object(&self, key: &str) -> Result<Option<&'a Map<String, Value>>> {
        self.given(key).map(|value| value.as_object().ok_or_else(|| self.wrong(key, "must be an object"))).transpose()
    }

    /// A color. A song has no theme and no palette to take one from, so it is red, green and blue.
    pub fn color(&self, key: &str) -> Result<Option<Value>> {
        let Some(given) = self.object(key)? else { return Ok(None) };
        let digits = |text: &&str| text.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
        match given.get("rgb").and_then(Value::as_str).filter(digits) {
            Some(rgb) if given.len() == 1 => Ok(Some(serde_json::json!({ "rgb": rgb.to_ascii_uppercase() }))),
            _ => Err(self.wrong(key, format!("must be {{\"rgb\": \"#RRGGBB\"}} and is {}", Value::Object(given.clone())))),
        }
    }

    /// Refuses a member that is not one of `known`.
    pub fn only(&self, known: &[&str]) -> Result<()> {
        match self.map.keys().filter(|key| !known.contains(&key.as_str())).min() {
            Some(key) => Err(self.wrong(key, format!("is not known here: {} are", known.join(", ")))),
            None => Ok(()),
        }
    }
}
