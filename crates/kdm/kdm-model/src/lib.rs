//! The Music kit's document on the Kit Data Model: schema `kit.music` 1 (`model/schema.json`).
//!
//! A song is one `Song` object (fixed id [`root_id`]) with ordered lists of sections, tracks, patterns
//! and recordings. A track is an instrument, the clips it plays and its strip of the mix; a clip plays
//! a pattern, or on an audio track a recording; a pattern holds notes; a recording names an audio file
//! whose bytes the song does not hold. Times in the music are beats (`kdm.Beat`, whole units, 10,080 to
//! a quarter note).
//!
//! - [`view`]: the song as Rust values ([`Song`]), patched from what changed.
//! - [`validate`]: the rules every song keeps, and the repair of one that does not.
//! - [`file`]: the `.kmusic` file as the document's content.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use kition_kit::kdm::asset::sha256_hex;
use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, Schema, Tx};
use kition_kit::session::{BlobSink, BlobSource, Damage, KitError, KitModel, Result};
use serde_json::{Map, Value, json};

pub mod file;
pub mod validate;
pub mod view;

pub use kition_kit::kdm::beat::{BEATS_PER_QUARTER, Beat, MAX_BEATS};
pub use kition_kit::kdm::music_map::{Meter, MusicMap, Tempo};
pub use validate::are_phrases;
pub use view::{Automation, Clip, Effect, Instrument, Key, Note, Pattern, Recording, Section, Send, Song, SongModel, Track, TrackKind};

/// Notes that start within so many seconds of one another are meant to sound together: no player goes from
/// one to the next as fast.
pub const CHORD: f64 = 0.03;

/// The kit id the schema names.
pub const KIT: &str = "kit.music";

/// The names of the schema's types.
pub mod types {
    pub const SONG: &str = "Song";
    pub const SECTION: &str = "Section";
    pub const TRACK: &str = "Track";
    pub const INSTRUMENT: &str = "Instrument";
    pub const EFFECT: &str = "Effect";
    pub const SEND: &str = "Send";
    pub const PATTERN: &str = "Pattern";
    pub const NOTE: &str = "Note";
    pub const CLIP: &str = "Clip";
    pub const RECORDING: &str = "Recording";
    pub const AUTOMATION: &str = "Automation";
}

const SCHEMA: &str = include_str!("../model/schema.json");

/// The `Song` object's id: one per document, so every reader finds it without an index.
pub fn root_id() -> ObjectId {
    ObjectId::from_string("song")
}

/// The id of the master a new song has, and of the one repair adds to a song without any.
pub fn master_id() -> ObjectId {
    ObjectId::from_string("master")
}

/// The kit's schema.
pub fn schema() -> Arc<Schema> {
    static PARSED: OnceLock<Arc<Schema>> = OnceLock::new();
    PARSED
        .get_or_init(|| {
            #[allow(clippy::expect_used)]
            Arc::new(Schema::parse(SCHEMA).expect("model/schema.json is a fixed, tested file"))
        })
        .clone()
}

/// The schema file's text, as the package ships it.
pub fn schema_json() -> &'static str {
    SCHEMA
}

/// What a master is made with.
pub(crate) fn master_fields() -> Map<String, Value> {
    fields(json!({ "name": "Master", "kind": "master", "volume": 0, "pan": 0 }))
}

/// The members of a JSON object, for [`Tx::create`].
pub fn fields(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// The tempos and the meters of `map` as the song stores them: its sections are objects of their own.
pub fn stored_map(map: &MusicMap) -> Value {
    MusicMap { sections: Vec::new(), ..map.clone() }.to_value()
}

/// Writes what every song starts as: 120 beats a minute in 4/4 and a master.
fn write_new(tx: &mut Tx<'_>, name: &str) -> std::result::Result<(), KdmError> {
    let song = json!({ "name": name, "swing": 0, "swingGrid": "eighth", "sampleRate": 48_000, "map": stored_map(&MusicMap::default()) });
    tx.create_with_id(types::SONG, &root_id(), fields(song))?;
    tx.create_with_id(types::TRACK, &master_id(), master_fields())?;
    tx.list_insert(&root_id(), "tracks", 0, &master_id())
}

/// A new, empty song called `name`, written in the creating commit (not an undo step).
pub fn create_kdm_state(name: &str, actor: ActorId, origin: &Origin) -> Result<KdmState> {
    let (kdm_state, ()) = KdmState::create_with(schema(), DocId::new(), actor, origin, |tx| write_new(tx, name))?;
    Ok(kdm_state)
}

impl KitModel for SongModel {
    fn schema() -> Arc<Schema> {
        schema()
    }

    fn load(kdm_state: &KdmState, _blobs: &dyn BlobSource) -> Result<Self> {
        Self::read(kdm_state)
    }

    fn apply(&mut self, kdm_state: &KdmState, changed: &BTreeSet<ObjectId>, _blobs: &dyn BlobSource) -> Result<Damage> {
        if changed.is_empty() {
            return Ok(Damage::None);
        }
        self.refresh(kdm_state, changed)?;
        Ok(Damage::Full)
    }

    fn validate(tx: &mut Tx<'_>, changed: &BTreeSet<ObjectId>) -> Result<bool> {
        validate::repair(tx, Some(changed))
    }

    /// Opens a `.kmusic` file: the KDM state, repaired once. The audio files it carries go to `blobs`.
    fn import(_name: &str, bytes: &[u8], blobs: &mut dyn BlobSink, actor: ActorId) -> Result<KdmState> {
        let opened = file::open_file(bytes, actor)?;
        for bytes in opened.assets.values() {
            blobs.put(bytes, "application/octet-stream");
        }
        Ok(opened.kdm_state)
    }

    /// The file with the audio files of its recordings that `blobs` holds. Refused when `blobs` answers other
    /// bytes for one than those it is named after: such an entry is dropped when the file is opened. One it does
    /// not hold is no error: the file names it only, and whoever has it can give it, as a host does.
    fn export(&self, kdm_state: &KdmState, _name: &str, blobs: &dyn BlobSource) -> Result<Vec<u8>> {
        let mut assets = file::Assets::new();
        for hash in file::named_assets(kdm_state)? {
            let Some(bytes) = blobs.get(&hash) else { continue };
            let own = sha256_hex(&bytes);
            if own != hash {
                return Err(KitError::new(format!("damaged: the audio file {hash} of a recording was given with the bytes of another, {own}")));
            }
            assets.insert(hash, Arc::new(bytes.to_vec()));
        }
        file::save_package(kdm_state, None, &assets).map(|saved| saved.bytes)
    }
}
