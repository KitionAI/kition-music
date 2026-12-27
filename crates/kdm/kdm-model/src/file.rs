//! The `.kmusic` file as a KDM state: the file holds the document's **content**, not its history
//! (`KitModel` M16b). [`save_file`] writes the state and nothing else; [`open_file`] loads it as the
//! same document (the same docId and object ids) and repairs it once; it never writes.
//!
//! The audio files of a song's recordings are assets, which the host keeps; the song names them by
//! their hash. Where no host keeps them ([`save_package`]) the file carries them itself, as entries
//! `assets/<sha256>` beside the content. An entry counts only while its bytes hash to its name: any other
//! is dropped, and the recording is missing. An entry whose packed data is broken is not dropped: the
//! whole file is refused as damaged. How large it is does not matter here: [`MAX_FILE`] and [`MAX_FILES`]
//! are for files that are added, and a song keeps those it came with.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kition_kit::kdm::asset::{AssetRef, is_asset_hash, sha256_hex};
use kition_kit::kdm::{ActorId, KDM_VERSION, KdmError, KdmState, Origin, Tx, Version};
use kition_kit::session::{KitError, Result};
use kition_music_kmusic::{self as kmusic, Container, MAX_ENTRY_BYTES, Meta, Written};

use crate::{KIT, root_id, schema};

/// The folder of the audio files a song carries itself, each named by its SHA-256.
pub const ASSETS: &str = "assets/";

/// The most bytes an audio file has that is added to a song. An entry of a file holds at most
/// [`MAX_ENTRY_BYTES`](kition_music_kmusic::MAX_ENTRY_BYTES), packed as well as unpacked, and what cannot be
/// packed gets a little larger: a tenth more still fits, which is far more than it is.
pub const MAX_FILE: u64 = 450 << 20;
/// The most all audio files of a song have together when one is added: as packed they leave the content of
/// the song its room in [`MAX_TOTAL_BYTES`](kition_music_kmusic::MAX_TOTAL_BYTES).
pub const MAX_FILES: u64 = 1 << 30;

/// Audio files by the SHA-256 of their bytes.
pub type Assets = BTreeMap<String, Arc<Vec<u8>>>;

/// What a document's file holds besides its content.
#[derive(Clone, Debug)]
pub struct FileBase {
    version: Version,
    doc_id: String,
    /// Entries this build does not know, written back as they were.
    extra: Vec<(String, Vec<u8>)>,
    /// The file itself, when a save wrote it and it carries audio files: the next save takes those that did
    /// not change from it, packed as they are, instead of compressing minutes of sound again.
    written: Option<Arc<Written>>,
}

impl FileBase {
    /// The KDM state's version the file holds.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// How many entries of the file the save that wrote it compressed: of its audio files those that are not
    /// packed already and were not in the save before it. `None` when no save wrote it, or it carries none.
    pub fn compressed(&self) -> Option<usize> {
        self.written.as_ref().map(|written| written.compressed())
    }
}

/// A `.kmusic` file, opened.
pub struct OpenedFile {
    /// The KDM state, repaired once when the file needed it.
    pub kdm_state: KdmState,
    pub base: FileBase,
    /// The audio files it carries.
    pub assets: Assets,
    /// Whether the file broke a rule of [`crate::validate`].
    pub repaired: bool,
}

/// A save: the file's bytes and what the file then holds.
pub struct SavedFile {
    pub bytes: Vec<u8>,
    pub base: FileBase,
}

fn damaged(error: impl std::fmt::Display) -> KitError {
    KitError::new(format!("damaged: {error}"))
}

/// The file's parts with the KDM state its content loads as, checked against `meta.json`.
fn read(bytes: &[u8], actor: ActorId) -> Result<(Container, KdmState)> {
    let parts = kmusic::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = load(&parts.content, actor)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((parts, kdm_state))
}

/// A snapshot loaded as a KDM state of `actor`.
fn load(snapshot: &[u8], actor: ActorId) -> Result<KdmState> {
    KdmState::load(schema(), snapshot, actor).map_err(|error| match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("newer-version: {error}")),
        KdmError::Schema(_) => KitError::new(format!("not-music: {error}")),
        other => damaged(other),
    })
}

/// Opens a `.kmusic` file. Answers `not-music: …`, `damaged: …` or `newer-version: …` for files it
/// does not open.
pub fn open_file(bytes: &[u8], actor: ActorId) -> Result<OpenedFile> {
    let (parts, mut kdm_state) = read(bytes, actor)?;
    let version = kdm_state.version();
    let doc_id = kdm_state.doc_id().to_string();
    let repaired = repair_once(&mut kdm_state)?;
    kdm_state.take_changed();
    let (assets, extra) = apart(parts.extra);
    Ok(OpenedFile { kdm_state, base: FileBase { version, doc_id, extra, written: None }, assets, repaired })
}

/// The audio files among a file's other entries, and the entries this build does not know.
fn apart(entries: Vec<(String, Vec<u8>)>) -> (Assets, Vec<(String, Vec<u8>)>) {
    let (mut assets, mut extra) = (Assets::new(), Vec::new());
    for (name, bytes) in entries {
        match name.strip_prefix(ASSETS).filter(|hash| is_asset_hash(hash)) {
            Some(hash) if sha256_hex(&bytes) == hash => {
                assets.insert(hash.to_owned(), Arc::new(bytes));
            }
            Some(_) => {}
            None => extra.push((name, bytes)),
        }
    }
    (assets, extra)
}

/// The hashes of the audio files the recordings of a song name.
pub fn named_assets(kdm_state: &KdmState) -> Result<BTreeSet<String>> {
    let recordings = kdm_state.list(&root_id(), "recordings")?;
    let asset = |id| serde_json::from_value::<AssetRef>(kdm_state.get(id, "asset").ok()?).ok()?.hash().map(str::to_owned);
    Ok(recordings.iter().filter(|id| kdm_state.exists(id)).filter_map(asset).collect())
}

/// The KDM state a file embeds (`file.identity`, KitModel M7a): its content, or `None` for an empty
/// file. Never repairs, never writes.
pub fn embedded_kdm_state(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    Ok(Some(read(bytes, ActorId::random())?.0.content))
}

/// `bytes` (a `.kmusic` file) holding the document `snapshot` instead of its own (`file.fork`,
/// KitModel M7a). Entries this build does not know are kept.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let mut parts = kmusic::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = load(snapshot, ActorId::random())?;
    parts.meta.doc_id = kdm_state.doc_id().to_string();
    parts.content = kdm_state.content_snapshot()?;
    kmusic::write(&parts).map_err(|error| KitError::new(error.to_string()))
}

/// Runs the repair in a `system` transaction labelled `repair`, written only when there is something
/// to repair. Answers whether it wrote.
pub fn repair_once(kdm_state: &mut KdmState) -> Result<bool> {
    let mut failed = None;
    let result = kdm_state.transact(&Origin::system("repair"), |tx: &mut Tx<'_>| {
        crate::validate::repair(tx, None).map_err(|error| {
            let message = error.to_string();
            failed = Some(error);
            KdmError::Engine(message)
        })
    });
    match failed {
        Some(error) => Err(error),
        None => Ok(result?),
    }
}

/// The file `kdm_state` saves to. `base` is what its file holds, when it is the same document: its
/// unknown entries are kept. An unchanged document saves to the same bytes.
pub fn save_file(kdm_state: &KdmState, base: Option<&FileBase>) -> Result<SavedFile> {
    save_package(kdm_state, base, &Assets::new())
}

/// [`save_file`] with those of `assets` in it that the song's recordings name.
pub fn save_package(kdm_state: &KdmState, base: Option<&FileBase>, assets: &Assets) -> Result<SavedFile> {
    let doc_id = kdm_state.doc_id().to_string();
    let base = base.filter(|base| base.doc_id == doc_id);
    let extra = base.map(|base| base.extra.clone()).unwrap_or_default();
    let named = if assets.is_empty() { BTreeSet::new() } else { named_assets(kdm_state)? };
    let carried = assets.iter().filter(|(hash, _)| named.contains(*hash)).map(|(hash, bytes)| (format!("{ASSETS}{hash}"), bytes.to_vec()));
    let parts = Container {
        meta: Meta {
            kit: KIT.to_owned(),
            kdm: KDM_VERSION,
            schema_version: kdm_state.schema().schema_version,
            doc_id: doc_id.clone(),
            ..Default::default()
        },
        content: kdm_state.content_snapshot()?,
        extra: carried.chain(extra.iter().cloned()).collect(),
    };
    let last = base.and_then(|base| base.written.as_deref());
    let written = kmusic::write_over(&parts, last).map_err(|error| KitError::new(error.to_string()))?;
    let (bytes, written) =
        if parts.extra.len() > extra.len() { (written.bytes().to_vec(), Some(Arc::new(written))) } else { (written.into_bytes(), None) };
    // An audio file the song came with may be nearly as large as an entry can be, and one that cannot be
    // packed gets a little larger: rather no save than a file that does not open again.
    if bytes.len() as u64 > MAX_ENTRY_BYTES && parts.extra.iter().any(|(_, bytes)| bytes.len() as u64 > MAX_FILE) {
        kmusic::read(&bytes).map_err(|error| KitError::new(format!("the saved song would not open again: {error}")))?;
    }
    Ok(SavedFile { bytes, base: FileBase { version: kdm_state.version(), doc_id, extra, written } })
}
