//! The `.kmusic` file: the Kition document file of `KitModel` M25 to M27, read and written by
//! Kition Base's `kition-container` for this kit's format ([`MUSIC`]). A ZIP whose entries are, in
//! this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.music+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] |
//! | `content.json` | DEFLATE | the song: the KDM content encoding, its state and nothing else |
//!
//! The file holds no history, and no sound that is computed from the notes. A song with recordings
//! may carry their audio files as entries `assets/<sha256>`, which the kit reads and writes among
//! [`Container::extra`]. Any other entry with a safe name is kept byte for byte and written back.
//!
//! The reader refuses, opening nothing and never panicking, by name: `not-music`, `damaged` and
//! `newer-version`.

pub use kition_container::{Container, ContainerError, Format, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES, Meta, Parts, Written};

/// The file's media type (its stored `mimetype` entry).
pub const MIME: &str = "application/vnd.kition.music+zip";

/// Kition Music's file format.
pub const MUSIC: Format =
    Format { media_type: MIME, name: "kition.music", kit: "kit.music", product: "Kition Music", not_ours: "not-music", too_new: "newer-version" };

/// Reads a `.kmusic` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    MUSIC.read(bytes)
}

/// Writes a `.kmusic` file. The same parts give the same bytes (no entry carries a time).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    MUSIC.write(container)
}

/// [`write`], for a song that is saved more than once while it is open. `last` is what its last save wrote:
/// the audio files that did not change are taken from it as they are packed there. The bytes are the same.
pub fn write_over(parts: Parts<'_>, last: Option<&Written>) -> Result<Written, ContainerError> {
    MUSIC.write_parts(parts, last)
}
