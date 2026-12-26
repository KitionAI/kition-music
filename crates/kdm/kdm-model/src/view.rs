//! The song as Rust values, read from the KDM state and patched from what changed.
//!
//! Patterns hold nearly all of a song's objects, so each is kept on its own ([`Arc`]) and read again
//! only when it or one of its notes changed; everything else is small and read as a whole.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::tick::Tick;
use kition_kit::kdm::{KdmState, ObjectId};
use kition_kit::session::Result;
use serde_json::Value;

use crate::{Beat, MusicMap, root_id, types};

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub id: ObjectId,
    pub name: String,
    pub start: Beat,
    pub duration: Beat,
    pub color: Option<Value>,
    /// Whether `song.fit` may add and drop phrases.
    pub repeats: bool,
    pub phrase: Option<Beat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Instrument,
    /// Its clips play recordings.
    Audio,
    Submix,
    Master,
}

impl TrackKind {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "instrument" => Self::Instrument,
            "audio" => Self::Audio,
            "submix" => Self::Submix,
            "master" => Self::Master,
            _ => return None,
        })
    }

    pub const fn word(self) -> &'static str {
        match self {
            Self::Instrument => "instrument",
            Self::Audio => "audio",
            Self::Submix => "submix",
            Self::Master => "master",
        }
    }

    /// Whether clips lie on such a track.
    pub const fn has_clips(self) -> bool {
        matches!(self, Self::Instrument | Self::Audio)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: ObjectId,
    pub name: String,
    pub kind: TrackKind,
    pub color: Option<Value>,
    pub volume: f64,
    pub pan: f64,
    pub muted: bool,
    pub solo: bool,
    pub instrument: Option<Instrument>,
    pub effects: Vec<Effect>,
    pub sends: Vec<Send>,
    /// In the order they start.
    pub clips: Vec<Clip>,
    /// The submix it plays into; none for the master. It may name a track there is not.
    pub output: Option<ObjectId>,
    pub automations: Vec<Automation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instrument {
    pub id: ObjectId,
    pub kind: String,
    pub preset: Option<String>,
    /// What a sampler plays. It may name a recording there is not.
    pub recording: Option<ObjectId>,
    pub params: BTreeMap<String, f64>,
    pub automations: Vec<Automation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: ObjectId,
    pub kind: String,
    pub enabled: bool,
    pub mix: f64,
    pub params: BTreeMap<String, f64>,
    pub automations: Vec<Automation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Send {
    pub id: ObjectId,
    /// It may name a track there is not.
    pub submix: Option<ObjectId>,
    pub level: f64,
    pub pre_fader: bool,
    pub automations: Vec<Automation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: ObjectId,
    pub start: Beat,
    pub duration: Beat,
    /// What it plays on an instrument track. It may name a pattern there is not.
    pub pattern: Option<ObjectId>,
    /// What it plays on an audio track. It may name a recording there is not.
    pub recording: Option<ObjectId>,
    pub source_in: Beat,
    pub gain: f64,
    pub fade_in: Beat,
    pub fade_out: Beat,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Automation {
    pub id: ObjectId,
    pub param: String,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub time: Beat,
    pub value: f64,
    /// `kdm.Easing`; none is a straight line.
    pub easing: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub id: ObjectId,
    pub name: String,
    pub duration: Beat,
    pub swing: Option<f64>,
    /// In the order they start, the lower of two first.
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: ObjectId,
    pub start: Beat,
    pub duration: Beat,
    pub pitch: u8,
    pub velocity: f64,
    pub muted: bool,
}

/// An audio file that clips and samplers play.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub id: ObjectId,
    pub name: String,
    /// The file, by its hash: the song does not hold its bytes.
    pub asset: AssetRef,
    pub duration: Tick,
}

/// Everything of a song but its notes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub name: String,
    pub tonic: Option<String>,
    pub scale: Option<String>,
    pub swing: f64,
    /// Whether `swing` moves sixteenths instead of eighths.
    pub swing_sixteenths: bool,
    pub sample_rate: u32,
    /// The tempos and the meters, without sections.
    pub map: MusicMap,
    /// In the order they start.
    pub sections: Vec<Section>,
    /// From top to bottom, the master last.
    pub tracks: Vec<Track>,
    pub recordings: Vec<Recording>,
}

/// The view of a song.
#[derive(Clone, Debug, Default)]
pub struct SongModel {
    song: Song,
    patterns: Vec<Arc<Pattern>>,
    /// The pattern each note is in.
    home: HashMap<ObjectId, ObjectId>,
}

impl std::ops::Deref for SongModel {
    type Target = Song;
    fn deref(&self) -> &Song {
        &self.song
    }
}

/// Reads fields of one object; a field that is missing or of another kind reads as its default.
struct Fields<'a> {
    state: &'a KdmState,
    id: &'a ObjectId,
}

impl Fields<'_> {
    fn value(&self, field: &str) -> Value {
        self.state.get(self.id, field).unwrap_or(Value::Null)
    }
    fn number(&self, field: &str, default: f64) -> f64 {
        self.value(field).as_f64().unwrap_or(default)
    }
    fn beat(&self, field: &str) -> Beat {
        Beat::from_value(&self.value(field)).unwrap_or_default()
    }
    fn flag(&self, field: &str) -> bool {
        self.value(field).as_bool().unwrap_or(false)
    }
    fn word(&self, field: &str) -> Option<String> {
        self.value(field).as_str().map(str::to_owned)
    }
    fn text(&self, field: &str) -> String {
        self.word(field).unwrap_or_default()
    }
    fn reference(&self, field: &str) -> Option<ObjectId> {
        self.value(field).as_str().map(ObjectId::from_string)
    }
    fn some(&self, field: &str) -> Option<Value> {
        Some(self.value(field)).filter(|value| !value.is_null())
    }
    fn numbers(&self, field: &str) -> BTreeMap<String, f64> {
        let entries = self.state.map_entries(self.id, field).unwrap_or_default();
        entries.into_iter().filter_map(|(name, value)| Some((name, value.as_f64()?))).collect()
    }
    /// The live objects of a list, each read by `read`.
    fn list<T>(&self, field: &str, read: impl Fn(&KdmState, ObjectId) -> T) -> Vec<T> {
        let ids = self.state.list(self.id, field).unwrap_or_default();
        ids.into_iter().filter(|id| self.state.exists(id)).map(|id| read(self.state, id)).collect()
    }
}

fn automation(state: &KdmState, id: ObjectId) -> Automation {
    let of = Fields { state, id: &id };
    let keys = match of.value("keys") {
        Value::Array(keys) => keys
            .iter()
            .filter_map(|key| {
                Some(Key { time: Beat::from_value(key.get("time")?).ok()?, value: key.get("value")?.as_f64()?, easing: key.get("easing").cloned() })
            })
            .collect(),
        _ => Vec::new(),
    };
    Automation { param: of.text("param"), keys, id }
}

fn instrument(state: &KdmState, id: ObjectId) -> Instrument {
    let of = Fields { state, id: &id };
    Instrument {
        kind: of.text("kind"),
        preset: of.word("preset"),
        recording: of.reference("recording"),
        params: of.numbers("params"),
        automations: of.list("automations", automation),
        id,
    }
}

fn effect(state: &KdmState, id: ObjectId) -> Effect {
    let of = Fields { state, id: &id };
    Effect {
        kind: of.text("kind"),
        enabled: of.flag("enabled"),
        mix: of.number("mix", 1.0),
        params: of.numbers("params"),
        automations: of.list("automations", automation),
        id,
    }
}

fn send(state: &KdmState, id: ObjectId) -> Send {
    let of = Fields { state, id: &id };
    Send {
        submix: of.reference("submix"),
        level: of.number("level", 0.0),
        pre_fader: of.flag("preFader"),
        automations: of.list("automations", automation),
        id,
    }
}

fn clip(state: &KdmState, id: ObjectId) -> Clip {
    let of = Fields { state, id: &id };
    Clip {
        start: of.beat("start"),
        duration: of.beat("duration"),
        pattern: of.reference("pattern"),
        recording: of.reference("recording"),
        source_in: of.beat("sourceIn"),
        gain: of.number("gain", 0.0),
        fade_in: of.beat("fadeIn"),
        fade_out: of.beat("fadeOut"),
        muted: of.flag("muted"),
        id,
    }
}

fn track(state: &KdmState, id: ObjectId) -> Track {
    let of = Fields { state, id: &id };
    let mut clips = of.list("clips", clip);
    clips.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    Track {
        name: of.text("name"),
        kind: TrackKind::parse(&of.text("kind")).unwrap_or(TrackKind::Submix),
        color: of.some("color"),
        volume: of.number("volume", 0.0),
        pan: of.number("pan", 0.0),
        muted: of.flag("muted"),
        solo: of.flag("solo"),
        instrument: of.reference("instrument").filter(|id| state.exists(id)).map(|id| instrument(state, id)),
        effects: of.list("effects", effect),
        sends: of.list("sends", send),
        clips,
        output: of.reference("output"),
        automations: of.list("automations", automation),
        id,
    }
}

fn section(state: &KdmState, id: ObjectId) -> Section {
    let of = Fields { state, id: &id };
    Section {
        name: of.text("name"),
        start: of.beat("start"),
        duration: of.beat("duration"),
        color: of.some("color"),
        repeats: of.word("fit").as_deref() == Some("repeat"),
        phrase: of.some("phrase").and_then(|phrase| Beat::from_value(&phrase).ok()),
        id,
    }
}

fn note(state: &KdmState, id: ObjectId) -> Note {
    let of = Fields { state, id: &id };
    Note {
        start: of.beat("start"),
        duration: of.beat("duration"),
        pitch: of.value("pitch").as_u64().and_then(|pitch| u8::try_from(pitch).ok()).unwrap_or(60),
        velocity: of.number("velocity", 0.0),
        muted: of.flag("muted"),
        id,
    }
}

fn pattern(state: &KdmState, id: ObjectId) -> Pattern {
    let of = Fields { state, id: &id };
    let mut notes = of.list("notes", note);
    notes.sort_by(|a, b| (a.start, a.pitch, &a.id).cmp(&(b.start, b.pitch, &b.id)));
    Pattern { name: of.text("name"), duration: of.beat("duration"), swing: of.value("swing").as_f64(), notes, id }
}

fn recording(state: &KdmState, id: ObjectId) -> Recording {
    let of = Fields { state, id: &id };
    Recording {
        name: of.text("name"),
        asset: serde_json::from_value(of.value("asset")).unwrap_or_default(),
        duration: Tick::from_value(&of.value("duration")).unwrap_or_default(),
        id,
    }
}

fn song(state: &KdmState) -> Song {
    let root = root_id();
    let of = Fields { state, id: &root };
    let mut sections = of.list("sections", section);
    sections.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    Song {
        name: of.text("name"),
        tonic: of.word("tonic"),
        scale: of.word("scale"),
        swing: of.number("swing", 0.0),
        swing_sixteenths: of.word("swingGrid").as_deref() == Some("sixteenth"),
        sample_rate: of.value("sampleRate").as_u64().and_then(|rate| u32::try_from(rate).ok()).unwrap_or(48_000),
        map: MusicMap { sections: Vec::new(), ..MusicMap::from_value(&of.value("map")).unwrap_or_default() },
        sections,
        tracks: of.list("tracks", track),
        recordings: of.list("recordings", recording),
    }
}

impl SongModel {
    /// The view of the whole song.
    pub fn read(state: &KdmState) -> Result<Self> {
        let mut model = Self { song: song(state), ..Self::default() };
        for id in state.list(&root_id(), "patterns")? {
            if state.exists(&id) {
                model.patterns.push(Arc::new(pattern(state, id)));
            }
        }
        model.settle();
        Ok(model)
    }

    /// Reads again what `changed` names.
    pub fn refresh(&mut self, state: &KdmState, changed: &BTreeSet<ObjectId>) -> Result<()> {
        let mut stale: BTreeSet<ObjectId> = BTreeSet::new();
        let mut rest = false;
        for id in changed {
            if let Some(home) = self.home.get(id) {
                stale.insert(home.clone());
                continue;
            }
            match state.object_type(id).as_deref() {
                // A new note comes with the change of its pattern's list.
                Ok(types::NOTE) => {}
                Ok(types::PATTERN) => {
                    stale.insert(id.clone());
                }
                _ => rest = true,
            }
        }
        if rest {
            self.song = song(state);
        }
        if rest || !stale.is_empty() {
            let kept: HashMap<ObjectId, Arc<Pattern>> = self.patterns.drain(..).map(|pattern| (pattern.id.clone(), pattern)).collect();
            for id in state.list(&root_id(), "patterns")? {
                if !state.exists(&id) {
                    continue;
                }
                let held = kept.get(&id).filter(|_| !stale.contains(&id)).cloned();
                self.patterns.push(held.unwrap_or_else(|| Arc::new(pattern(state, id))));
            }
            self.settle();
        }
        Ok(())
    }

    fn settle(&mut self) {
        self.home.clear();
        for pattern in &self.patterns {
            self.home.extend(pattern.notes.iter().map(|note| (note.id.clone(), pattern.id.clone())));
        }
    }

    /// The song without its patterns.
    pub fn song(&self) -> &Song {
        &self.song
    }

    /// The patterns in the song's order.
    pub fn patterns(&self) -> &[Arc<Pattern>] {
        &self.patterns
    }

    pub fn pattern(&self, id: &ObjectId) -> Option<&Arc<Pattern>> {
        self.patterns.iter().find(|pattern| pattern.id == *id)
    }

    /// The pattern a note is in.
    pub fn pattern_of(&self, note: &ObjectId) -> Option<&Arc<Pattern>> {
        self.pattern(self.home.get(note)?)
    }

    pub fn track(&self, id: &ObjectId) -> Option<&Track> {
        self.tracks.iter().find(|track| track.id == *id)
    }

    pub fn recording(&self, id: &ObjectId) -> Option<&Recording> {
        self.recordings.iter().find(|recording| recording.id == *id)
    }

    pub fn section(&self, id: &ObjectId) -> Option<&Section> {
        self.sections.iter().find(|section| section.id == *id)
    }

    pub fn master(&self) -> Option<&Track> {
        self.tracks.iter().find(|track| track.kind == TrackKind::Master)
    }

    /// Where the music ends: the end of the last section or clip, whichever is later.
    pub fn end(&self) -> Beat {
        let sections = self.sections.iter().map(|section| section.start.units() + section.duration.units());
        let clips = self.tracks.iter().flat_map(|track| &track.clips).map(|clip| clip.start.units() + clip.duration.units());
        Beat::new(sections.chain(clips).max().unwrap_or(0).min(crate::MAX_BEATS)).unwrap_or_default()
    }
}
