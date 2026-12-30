# Architecture of Kition Music

A song is a KDM state; a command is one transaction of it; the page's editor and an agent's
headless process run the same engine. This page says what is particular to Music. What every kit
shares is in the [architecture of Kition Base](https://github.com/KitionPkg/kition-base/blob/main/docs/architecture/README.md).

## Layers

| Crate | Owns | Depends on |
|---|---|---|
| `crates/formats/kmusic` | The `.kmusic` container's parameters | kition-base |
| `crates/kdm/kdm-model` | The schema, the view of a song, repair, the file as a KDM state | `kmusic` |
| `crates/engine/model` | The commands, what is played when, the score, MIDI | `kdm-model` |
| `crates/engine/check` | `music_check`: what is wrong with a song, found in its notes and in what was measured of its sound | `model`, `sound` |
| `crates/render/picture` | The pictures of a song and of a pattern | `model` |
| `crates/render/sound` | A song's score as audio: the mix, its stems, WAV files, measurements | kition-base's sound crates |
| `bindings/wasm` | `MusicDocument`: the engine of the page and of the process | all of the above |
| `bindings/headless` | The `kition-music` executable | `bindings/wasm` |
| `bindings/player` | The player of the page's audio thread | kition-base's sound crates |
| `web/` | The editor, on `@kition/base/editor` | the engine and the player as WebAssembly |

The kit keeps the document, its commands and its editor. Music time, MIDI files, effects,
instruments and the mixer are kition-base crates (`crates/media`), so other kits can use them.

## The song

[format.md](format.md) lists every type and field. In short: a `Song` has sections, tracks, patterns
and recordings; a track has one instrument (or plays recordings, or is a submix, or the master),
effects, sends and clips; a clip plays a pattern or a recording; a pattern has notes; a recording names
an audio file.

- **Everything a person can point at is an object with an id.** Tempos, time signatures and an
  automation's keys are values: they are few, and are read and written whole.
- **An automation belongs to what it changes** (a track, a send, an instrument, an effect), so it
  goes when that goes and never points at nothing.
- **Music time is `kdm.Beat`**, a whole number of 1/10,080 quarter notes; clock time is `kdm.Tick`.
  Only the tempo map turns one into the other (`kdm.MusicMap`), with whole numbers throughout. An
  agent writes quarter notes and seconds; Kition's tools convert at the edge.
- **Swing is applied to what is played, never stored in the notes.**
- **A recording names its audio file and does not hold it** (`kdm.AssetRef`, the SHA-256 of the bytes). It
  sounds at its own speed: a tempo says when its clip starts and ends, never how fast it goes. So a clip
  of it is cut, not stretched, and a change of the tempo moves where it is cut.

### Rules a song keeps

A command that would break one is refused, and says so. After an import, an undo or a merge, and
when a file opens, `validate::repair` restores them, the same way for everyone.

1. The first tempo and the first time signature are at 0; both lists are in order; a time signature
   starts on a bar line.
2. There is one master, last, which goes nowhere and plays no clips.
3. Outputs and sends lead to submixes and never in a circle.
4. An instrument track has an instrument; other tracks have none. Its clips play patterns, those of an
   audio track recordings, and a submix has no clips. Only a sampler has a recording, and it has one.
5. Clips of one track do not overlap. Sections do not overlap, and lie on bar lines.
6. Parameters are ones the sound has, within their ranges. A kind this version does not know is
   kept.
7. At most 256 tracks, 4,096 patterns, 20,000 notes in a pattern, 200,000 notes and 20,000 clips. A
   recording is at most 30 minutes long and 450 MB large, and those of a song an hour and 1 GB together. A
   command that would make more is refused. A song that has more all the same, as when two people added at
   once, opens and keeps everything; it takes no more, and `song.fit` and `section.move` may still move it.

## Commands

`crates/engine/model/src/catalogue.rs` declares them with their parameters; [writing-format.md](writing-format.md)
lists them. A write with a `basis` states what it rests on (`premises.rs`): the objects it names, the
fields it reads, and for tempo, time signatures and sections the maps they share. When another changed
one of those the write is refused as a conflict and names it. `edit.delete` works on everything that has an
id; `edit.duplicate` on sections, tracks, effects, patterns, notes and clips. A command that adds many notes
adds all or none.

`song.fit` makes the song end at a given time. It repeats or drops whole phrases of sections whose
`fit` is `repeat`, for every combination the tempo change allows, and takes the one with the least
tempo change, then the fewest changes, then the latest sections. The music, tempos, time signatures
and automation after a phrase move with it. When nothing reaches the time it changes nothing and
names the nearest lengths.

## Sound

`score::score` turns a song into what kition-base plays (`kition_media_music::Score`): every note, key
of an automation and fade at its sample, every track a strip of a mixer, with tempo, swing and
repeated clips worked out. Kition Base renders it; it knows no song. Three rules follow from how that is
done:

- **The same samples everywhere.** A page and a headless process render the same bits, in pieces of
  any size.
- **A note sounds the same after an edit elsewhere**: its chance is drawn from the ids of the note and
  its clip, not from its place in the song.
- **A clip goes on in the one that continues it** (`play::continues`): one that starts where it ends, plays
  the same pattern or recording and goes on in it, neither of them muted. A note held over the cut and a
  fade that is longer than the first go on in the second, with the chance of the first. So a split changes
  nothing, and once a part is moved or trimmed each ends with itself.
- **A stem is what plays into the master**: a track, or a submix with all that is sent to it. Stems
  added together are the mix before the master.

Drums, bass, a subtractive synthesizer and an electric piano compute their sound, a sampler plays a recording
of the song, and eight instruments (`"recorded": true` in `preset.list`) play recordings of a real one that come
with the kit. A preset is where a track's parameters start: choosing one writes its values into the song, so a
preset that changes later changes no song.

- **An instrument's recordings are one audio file and a list of zones**
  (`web/public/instruments/<kind>.opus` and `.json`): for which pitch and velocity each of them is, where it
  begins and ends, and where a held note goes round. `tools/instruments` makes them, measures them and
  names where they are from.
- **They are no part of a song.** The page fetches those of the instruments the song plays (`missingInstruments`)
  and hands them to the engine (`giveInstrument`), where every open song has them; the headless executable has
  them all in it. Until they are there, `file.export` of a WAV file and `song.measure` answer `unavailable`, and
  the editor plays the rest of the song.

- **A recording is a take of the score**: from which sample of the song to which, and which sample of the
  recording is the first. It is worked out from where the recording starts, so the two halves of a split
  clip are, sample for sample, the whole. At the song's sample rate, at 0 dB and without effects a
  recording leaves an export as it came in.
- **Decoded once.** An audio file is decoded when it is first needed, at the song's sample rate, and kept
  while a recording names it (`bindings/wasm/src/recordings.rs`). The score names a sound by its file and
  the sample rate, so no edit makes a player ask for it again. What is decoded counts toward the hour, not
  what the song says of it: a file that is longer or shorter than its recording says, by more than a tenth
  of a second, is not the one it names, and is treated as one that is not there.
- **A song that is not whole is not exported.** Without the bytes of a recording that is heard,
  `file.export` of a WAV file and `song.measure` are refused and name it, and `music_check` reports it. The
  editor plays the rest.
- **`note.humanize` stores what it does.** It moves the notes, by chance that follows from its seed and
  each note's id. Nothing is random when a song is played.
- **An export is stepped.** `file.export` renders a song at once; the editor runs the same export a
  second of the song at a time (`bindings/wasm/src/sound.rs`), so it shows progress and can stop, and
  takes each file as it is made, so the engine holds one at a time. WAV files are too large for one
  message, so a host takes them in chunks (`file.takeOutput`).
- **One rendering measures everything.** `listen.rs` renders a song once and measures the mix, each
  section and each track. `song.measure` answers it; `music_check` keeps what was measured until the
  song changes, and does not render a song that would take it too long. Its limits are where the sound is
  harmed, not a matter of style: above 0 dBTP a file cuts the peak off, and in the decibel below it a lossy
  one may; above −9 LUFS little is left of the dynamics, and below −30 LUFS a song is hard to hear. A `fix`
  aims at −1 dBTP and −16 LUFS, about what music for a film has.

## Files

- **`.kmusic`** (`application/vnd.kition.music+zip`) is a Kition document file: `mimetype`,
  `meta.json` and `content.json`, the state without history. The same song gives the same bytes.
- **Audio files stay with the host.** The page has its host keep the bytes of a file (`asset.put`), hands
  the engine those it lacks (`missingAssets`, `giveAsset`) and has the host keep what only the song's file
  brought (`heldAssets`, `assetBytes`). None of this is an edit. An agent's file is read (`readRecording`), kept
  by the host and staged (`stageAsset`) for the command that names it: it takes nothing of the hour and the
  1 GB a song has before its step runs, and is let go of when the command does not. Where no host keeps files,
  the song's file carries them as `assets/<sha256>`. Changes exchanged between copies of a song name a file and do not
  hold it: each copy has it from its own host.
- **The engine holds the file of a deleted recording for an undo.** One a host keeps goes, the oldest first,
  when the 1 GB there is for all files is needed, and is asked for again after the undo (`missingAssets`).
  One that came with the song's file or with `data` stays until the song is opened again.
- **A recording deleted while another person plays it** leaves the clip or the sampler where it is. It is
  silent, `music_check` names it, and undoing the deletion brings the sound back. A deletion of one that is
  played in the same copy of the song is refused.
- **MIDI.** `file.import` adds tracks; an empty song also takes the file's tempos, time signatures,
  key and markers. `file.export` writes the notes that are heard, clips and swing written out, in the
  song's own units, so a triplet comes back as it was.

## The editor

`web/` is the arrangement (bars, sections, and the tracks with their clips) over one of five panels of
what is selected: notes, steps, mixer, sound and automation, in the frame every kit has.

- **The song is the engine's.** The page keeps no copy it changes: a gesture shows where things would
  go, ends in one command, and what is drawn next is read from the engine. A gesture that takes several
  commands is `edit.steps`: one step to undo, all of it or none, a later command naming what an earlier
  one made (`$0`).
- **What is shown is the page's.** The selection, the panel, the grid, zoom and the loop are in no file
  and in no history (`web/src/view/`).
- **Reading keeps up with large songs.** The structure comes with every change; a pattern's notes come
  again only when they changed (`patternNotes`).
- **What a sound can do comes from the engine.** `preset.list` tells the instruments and effects with
  their parameters, ranges, units and presets, and the panels are made from that, so a new parameter
  needs no code in the page.
- **Music time in the page is for drawing.** Which beat is at which second is told by the engine
  (`songTempos`); the page never works out a ramp or swing itself.

- **A sound comes in as a file.** Dropped on the arrangement or chosen from a menu, it is kept by the host,
  then named by a recording, a track and a clip in one step to undo. Its clip draws its shape
  (`soundPeaks`), and the sound panel has a sampler play a sound of the song or another file.

### Playback

A browser makes sound on a thread of its own, which cannot wait for the editor's engine. So the player
is a second WebAssembly module (`bindings/player`), kition-base's renderer and nothing else, called by an
AudioWorklet (`web/public/player/worklet.js`).

- **It plays what an export renders.** `playPlan` hands it the same `Score`, with where the metronome
  clicks; the mixer and the instruments are the same code.
- **Recordings are handed over beside the plan.** `playSounds` lists what the plan names, `soundPart` gives
  each a piece at a time, the next one when the player has taken those before it: it takes them between two
  blocks of sound, and many at once would make it late. The player keeps it: a plan after an edit names it
  again, and nothing is sent twice.
- **An edit while it plays is a new plan.** A strip is known by its track, so instruments and effects
  that did not change go on ringing. What is played begins once the last plan that was sent is the one that is
  heard, so nothing of a song that is closed sounds in the next.
- **What is played waits for its sounds.** The recordings of an instrument are fetched when a song first plays
  it. Playing begins when the engine and the player have those of the song as it is now, or when it is known
  that they cannot be had, which takes a minute at most for each file.
- **A key is heard soon, and the song does not break off.** The sound is computed 5 ms ahead: less, and
  whatever else the computer does is heard as a gap; more, and a key is late.
- **The picture follows the sound.** The worklet tells where it is on the audio clock, and the page adds
  what the output is late by.

## Budgets

For a song of 50,000 notes, on an optimized build (`bindings/wasm/tests/large.rs`): open 1.5 s, add
2,000 notes 150 ms, save 3 s.
