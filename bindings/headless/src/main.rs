//! `kition-music`: the Music kit for Kition's agent, the document of the in-page editor served over
//! the Kit Protocol.

fn main() -> std::process::ExitCode {
    if let Err(error) = kition_music::give_instruments() {
        eprintln!("kit: {error}");
        return std::process::ExitCode::from(2);
    }
    match kition_music::info() {
        Ok(kit) => kition_headless::serve_backend(&kit, kition_music::backend(kit.clone())),
        Err(error) => {
            eprintln!("kit: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
