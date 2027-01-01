<div align="center">

# Kition Music

**Kition Music: write songs and backing tracks, for people and AI agents**

Sections · Tracks · Patterns and notes · Instruments · Fit to length · WAV and MIDI · MCP tools for agents

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Kition](https://kition.ai) · [Give it to your agent](#give-it-to-your-agent) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

A film is cut, and the music does not end where the picture does. You trim it, fade it, and the
last chord is gone. The song was a finished recording, so nobody can add four bars to its verse.

Music keeps a song as notes in a `.kmusic` file on your disk. Its sections know which phrases may
repeat, so a song can be made as long as the picture and still end on its ending. An AI agent
writes in the same file through the same engine: chords, a bass line, a beat, and where each plays.

<img src="assets/readme/hero.png" alt="The Music editor on a song of 24 bars: a strip of four sections above rows of drums, bass, keys and a lead, each clip with its notes." width="100%" />

## What it does

### Why Music

- **As long as it has to be.** Ask for 30 seconds: Music repeats or drops whole phrases of the
  sections you allow, then changes the tempo a little. When that cannot reach it, it says which
  lengths it can.
- **Write once, play often.** A pattern holds the notes; clips play it wherever you put them. Change
  the pattern and every clip follows, or give one clip a pattern of its own.
- **Exact time.** Notes keep to quarter notes, triplets and quintuplets land where they should, and
  a tempo that rises over eight bars is the same everywhere.
- **Its own instruments.** Recordings of a piano, a string section, a flute, a two-string fiddle, a zither,
  a classical guitar, an electric bass and a drum kit come with it, beside synthesized drums, bass, an electric piano and a
  synthesizer, with presets, effects and shared reverbs. There is nothing else to install. A song is the same sound on every machine, written as one WAV file or one for each
  track or submix that plays into the master, with its sections and tempo inside so a film cuts to its beats.
- **Your recordings too.** Drop an audio file on the arrangement and it plays at its own speed, or give it
  to the sampler and play it at the pitch of the notes.
- **MIDI in and out.** Bring in a `.mid` file with its tempos and markers, and write one that other
  music software opens.
- **Built for agents.** An agent writes a whole arrangement in one run that happens completely or
  not at all, looks at a picture of it, reads its loudness and balance as numbers, and can work in a
  draft you review.
- **Your file, open source.** A song is a `.kmusic` file you keep. Engine and editor are Apache-2.0.

### See it

What an agent looks at, drawn by the kit without a window:

<table>
<tr>
<td width="50%"><img src="assets/readme/see-1.png" alt="A pattern of four bars on a piano roll: a chord of four notes held for more than half of each bar, and struck again, softer, before the next." /><br /><b>Chords</b>: a pattern of four bars; a paler note is a softer one.</td>
<td width="50%"><img src="assets/readme/see-2.png" alt="A bass line of four bars on a piano roll: a long and a short low note in each bar, with higher and softer ones between them." /><br /><b>Bass line</b>: the pattern the bass plays twice in the verse and twice in the chorus.</td>
</tr>
</table>

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.kmusic` | `.kmusic` | `.wav` `.mid` |

## Quick start

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`music_inspect`, `music_run`, `music_check`, ...) on a folder of songs, for any MCP client. Nothing is
compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your agent in the
folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

`kition` holds no kit. The first time the agent opens a `.kmusic` file, `kition` downloads Music's
headless executable into `~/.kition/kits` and the music tools appear. `kition kit install music`
downloads it ahead of time, and `kition kit upgrade` moves it to the newest version. Other agents and
commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a build
of your own, see [docs/development.md](docs/development.md#build-and-test).

The kit's guide for the agent, with examples to run as they are, is [agent/guide.md](agent/guide.md).
It needs `kition` 0.2.12 or newer: an older one passes on the quarter notes an agent writes as the file's
own units, 10,080 to a quarter note. The kit refuses it, and says so.

## Maturity

Version 0.2.2027010100 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Sections, tracks, patterns, notes and clips, by commands<br />Tempo and time signature changes, key and swing<br />Fitting a song to a length<br />Twelve instruments with presets, eight of them recorded from real ones, effects and sends<br />Recordings from audio files, on tracks and in a sampler<br />WAV export, of the song or of each track or submix that plays into the master<br />Loudness, peaks and balance measured<br />MIDI import and export<br />Checks of a song<br />Pictures of the arrangement and of a pattern<br />The editor: the arrangement, notes, drum steps, mixer, sounds and automation by hand, and playback | The song is measured, and nobody has judged by ear how it sounds | Recording from a microphone<br />Comments and live co-editing |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). How the kit is built
is in [docs/architecture.md](docs/architecture.md), and how it is tested in
[docs/quality.md](docs/quality.md).

<!-- kition-family:begin (generated by kition-base from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing; in development | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol by which an AI agent uses a kit | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Base | What Kition's kits are built on: the engine contract, the data model, the protocols and the editor | [GitHub](https://github.com/KitionPkg/kition-base) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Design](https://github.com/KitionAI/kition-design) · [Mockup](https://github.com/KitionAI/kition-mockup) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) · **Music** |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

The songs you make with Kition Music are yours.
