//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through Kition Base's shared check, against
//! the backend `kition-music` serves, on the songs in `conformance/`.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

#[test]
fn passes_the_shared_agent_ready_check() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let checked = kition_headless::agent_ready::check(kition_music::MANIFEST, repo, || kition_music::backend(kition_music::info().unwrap()));
    if let Err(failures) = checked {
        panic!("{failures:#?}");
    }
}
