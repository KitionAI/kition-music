//! What `kition-music` tells its host about a `.kmusic` file.

use std::sync::Arc;

use kition_headless::{EmbeddedKdmState, FileIdentity, Headless, KitInfo, KitionVersion};
use kition_kit::kdm::Schema;
use kition_kit_server::{ErrorReason, RpcError};
use kition_music_kdm::file;
use kition_music_kit::MusicDocument;

/// The kit's manifest.
pub const MANIFEST: &str = include_str!("../../../kit.json");

/// The oldest Kition the kit works with: an older one does not know that a time of a song is in beats
/// (`kdm.Beat`), and gives an agent the file's own units, 10,080 to a quarter note, as if they were quarter
/// notes. It is refused when it starts the kit, with the version it needs. README.md says the same.
pub const OLDEST_KITION: KitionVersion = [0, 2, 12];

/// The recordings of the instruments that play some of their own, as the editor's page fetches them: which
/// one, what they are, and their audio file.
macro_rules! recordings {
    ($($kind:literal),*) => {
        &[$((
            $kind,
            include_str!(concat!("../../../web/public/instruments/", $kind, ".json")),
            include_bytes!(concat!("../../../web/public/instruments/", $kind, ".opus")),
        )),*]
    };
}
const RECORDINGS: &[(&str, &str, &[u8])] = recordings!("piano", "electricBass", "acousticDrums", "strings", "flute", "fiddle", "zither", "guitar");

/// Has the engine play them: read when a song first needs them.
///
/// # Errors
///
/// When one of them cannot be read, which a test of this repository rules out.
pub fn give_instruments() -> Result<(), String> {
    RECORDINGS.iter().try_for_each(|(kind, zones, bytes)| kition_music_kit::give_instrument(kind, zones, bytes.to_vec()))
}

/// Where a `.kmusic` file keeps its song's KDM state (`file.identity`, `file.fork`): it is the
/// file's content.
pub struct MusicFiles;

fn unsupported(error: impl std::fmt::Display) -> RpcError {
    RpcError::kit_detail(ErrorReason::UnsupportedFormat, error.to_string())
}

impl EmbeddedKdmState for MusicFiles {
    fn schema(&self) -> Arc<Schema> {
        kition_music_kdm::schema()
    }

    fn kdm_state(&self, bytes: &[u8]) -> Result<Option<Vec<u8>>, RpcError> {
        file::embedded_kdm_state(bytes).map_err(unsupported)
    }

    fn replace(&self, bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, RpcError> {
        file::replace_kdm_state(bytes, snapshot).map_err(unsupported)
    }
}

/// The kit as `kit.json` declares it.
///
/// # Errors
///
/// When the manifest cannot be read, which a test of this repository rules out.
pub fn info() -> Result<KitInfo, String> {
    KitInfo::from_manifest(MANIFEST, kition_music_kit::SANDBOXED, kition_music_kit::EDITOR_STATE)
}

/// The kit, serving songs, their object model and their identity.
pub fn backend(kit: KitInfo) -> Headless<MusicDocument> {
    Headless::with_kdm_state_port(kit).with_file_identity(FileIdentity::Embedded(Arc::new(MusicFiles))).with_oldest_kition(OLDEST_KITION)
}

#[cfg(test)]
mod tests {
    use kition_kit_server::KitBackend;

    use super::*;

    /// The kit says it to the server that refuses an older one, and the README to who reads it.
    #[test]
    fn an_older_kition_is_told_which_one_the_kit_needs() {
        assert_eq!(backend(info().unwrap()).oldest_kition(), Some(OLDEST_KITION));
        let [major, minor, patch] = OLDEST_KITION;
        let readme = include_str!("../../../README.md").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(readme.contains(&format!("It needs `kition` {major}.{minor}.{patch} or newer")), "README.md names another version");
    }
}
