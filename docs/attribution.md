# Attribution

The Music kit is Kition's own code (Apache-2.0, [LICENSE](../LICENSE)). The engine and the player link
these libraries; every one is in one of the kit's WebAssembly modules or in the headless `kition-music`
executable.

| Library | License | Through |
|---|---|---|
| Kition Base: `kition-kit`, `kition-container`, `kition-headless`, `kition-kit-server`, `kition-media-music`, `kition-media-music-worklet`, `kition-media-source`, `kition-media-playback`, `kition-media-audio-dsp` | Apache-2.0 | direct, pinned by commit in `Cargo.toml` |
| Kition Base: `kition-kdm`, `kition-package`, `kition-kit-process-protocol`, `kition-media-synth`, `kition-media-mixer` and the other `kition-media-*` crates in `Cargo.lock` | Apache-2.0 | the crates of Kition Base above |
| symphonia and its 13 crates named in [NOTICE](../NOTICE) | MPL-2.0 | `kition-media-playback` (decoding audio files), unmodified |
| serde_json | MIT OR Apache-2.0 | direct |
| base64 | MIT OR Apache-2.0 | direct (files in command answers) |
| png | MIT OR Apache-2.0 | direct (pictures of a song) |

The tests also use Kition Base's `kition-kit-host` and `kition-kits`, which are in no build of the kit.

The papers, standards and textbooks that the instruments, the effects and the measurements follow are cited
where they are used, in the sources of Kition Base's
[`synth`](https://github.com/KitionPkg/kition-base/tree/main/crates/media/synth) and
[`audio-dsp`](https://github.com/KitionPkg/kition-base/tree/main/crates/media/audio-dsp).

The recordings of instruments in `web/public/instruments` are in the editor's page and in the headless
executable. `tools/instruments` makes them from these, all under CC0 1.0:

| Instrument | From |
|---|---|
| Piano, zither | [sgossner/VCSL](https://github.com/sgossner/VCSL) |
| String section, flute | [sgossner/VSCO-2-CE](https://github.com/sgossner/VSCO-2-CE) |
| Acoustic drums | [sfzinstruments/virtuosity_drums](https://github.com/sfzinstruments/virtuosity_drums) |
| Electric bass | [sfzinstruments/karoryfer.black-and-blue-basses](https://github.com/sfzinstruments/karoryfer.black-and-blue-basses) |
| Two-string fiddle | [sfzinstruments/aliexpress-erhu](https://github.com/sfzinstruments/aliexpress-erhu) |
| Classical guitar | [freepats/spanish-classical-guitar](https://github.com/freepats/spanish-classical-guitar) |

The full dependency list with versions is `Cargo.lock`; `cargo tree -e normal` shows which crate
brings in which. When a dependency is added, add its row here in the same change.

The editor in `web/` is built on `@kition/base` (kition-base, Apache-2.0), React and React DOM (MIT), and
draws Kition Tessera's icons from `@kition/tessera` (Apache-2.0; some of them are drawn from Lucide's,
under the ISC License, as Tessera's own NOTICE says). `web/pnpm-lock.yaml` has every npm package.

The sample song and the conformance songs are written by this repository
(`bindings/wasm/examples/sample.rs` and `bindings/wasm/examples/checks.rs`).
