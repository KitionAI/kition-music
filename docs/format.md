# The music file format

What a Kition Music file holds. The sections outside the generated part are written by hand; see
kition-base's `docs/platform/kit-format-page.md` for what each holds.

## The file and its entries

Kition Music edits one kind of file, **`.kmusic`**, media type `application/vnd.kition.music+zip`. It is
a Kition document file, read and written by kition-base's `kition-container` (`crates/formats/kmusic`
holds this format's parameters): a ZIP whose entries are, in this order:

| Entry | Compression | Content |
| --- | --- | --- |
| `mimetype` | stored, first, no extra field | `application/vnd.kition.music+zip` |
| `meta.json` | DEFLATE | `format` (`kition.music`), `formatVersion` (1), `kit` (`kit.music`), `kdm` (1), `schemaVersion` (1), `docId` |
| `content.json` | DEFLATE | the song's objects, one on a line, in the KDM content encoding |
| `assets/<sha256>` | DEFLATE | the audio file of a recording, named by the SHA-256 of its bytes; only of recordings no host keeps |

The song names the audio files of its recordings, and the host it is edited in keeps their bytes. A song
made where no host does, as by the headless executable, carries them in its file, so it is whole wherever
the file goes. An `assets/` entry counts only while its bytes hash to its name: any other is left out, and
the recording is missing (`music.missing-recording`) until it is given its file again. An entry whose packed
data is broken is another thing: the file is `damaged`, and is refused. An audio file of up to 450 MB can be
added to a song; one that is larger and came with the file stays, plays and is saved again.

The same song gives the same bytes. The file holds no history, no sound that is computed from the notes and
nothing of what the editor shows. A file is refused with `not-music` (it is no song), `newer-version` or `damaged`; one that
breaks a rule of a song opens repaired ([architecture.md](architecture.md#rules-a-song-keeps)). One with more
notes or clips than a song may have opens with all of them, and takes no more.

## The kit's own value types

- **The song** is one `Song` (the id `song`). Its last track is the master (the id `master`).
- **`map`** is the shared `kdm.MusicMap` with its tempos and time signatures; sections are objects of
  their own, so its `sections` is not used.
- **`Instrument.params`** and **`Effect.params`** hold only what was set: `{"cutoff": 2600}`. A
  parameter that is not there has the sound's own value. `preset.list` lists the names and ranges.
- **`Recording.asset`** is the shared `kdm.AssetRef`: `{"asset": "kition-asset:<sha256>", "mime":
  "audio/wav", "name": "Take 1.wav", "size": 529200}`. Its `duration` is the file's own, in ticks: a
  file that is longer or shorter by more than a tenth of a second is not the one it names, and the recording
  is missing.
- **A clip of a recording** starts and ends at beats, and what it plays goes at the recording's own speed.
  With a `sourceIn` the recording starts that long before the clip, and is heard from the clip on; before
  the start of the song the first tempo holds. A change of the tempo leaves the recording at the beat at
  which it starts: the parts of one that was cut still join, and a later part begins at another moment of
  it. A clip that a command moves or copies begins at the moment at which it began, so its `sourceIn` is
  another where the tempo is another.
- **A clip continues another** when it starts where that ends, plays the same pattern or recording, goes on in
  it where that stopped (`sourceIn`), and neither is muted. A note held over the cut goes on in it, and so does
  a fade: `fadeIn` and `fadeOut` may be longer than the clip that has them, as in the parts of a split one.
  So copies in a row of a clip that ends with its pattern sound as the pattern looped in one clip, and as that
  clip split.
- **An automation's keys** are written and read whole: `[{"time": 0, "value": -30}, {"time": 80640, "value": -6}]`.
  `easing` is `"hold"` or a curve `[x1, y1, x2, y2]`; without it the value goes in a straight line.

## Units

| Unit | What | An agent writes |
| --- | --- | --- |
| `beat` | Music time: 1/10,080 of a quarter note, from the start of the song, or of the pattern for a note | quarter notes: `0.5` |
| `dB` | Volume, level and gain, −96 to 15 | the same |
| `ratio` | Velocity, swing, an effect's mix: 0 to 1 | the same |
| `tick` | Clock time: 1/254,016,000,000 of a second, whole for each sample at 44.1 and 48 kHz | seconds: `2.5` |

The length of a recording is clock time. No other length in seconds is stored: the tempo map gives it.

## Kept members

An instrument or an effect of a kind this version does not know keeps its `kind` and `params`, so
a song made with a sound that is missing here does not lose it.

## What can be linked to

`section:…`, `track:…`, `pattern:…`, `recording:…`, `clip:…` and `note:…` name an object for as long as it is there.

## Round trip

A song opened and saved without a change is the same bytes. To and from a MIDI file, the notes, tempos,
time signatures, key and sections come back; [gaps.md](gaps.md) says what does not.

<!-- kition-format:begin (generated by kition-base tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.music`, schema version 1). The root type is `Song`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Song`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `map` | json | [`kdm.MusicMap`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmmusicmap) | The tempos and the meters. Its `sections` are left out here: the song has `Section` objects. |
| `name` | string |  | What the song is called. |
| `patterns` | list | `Pattern` | The patterns the clips play. |
| `recordings` | list | `Recording` | The recordings that clips and samplers play. |
| `sampleRate` | integer | [`Hz`](#domain-units) | ≥ 44100, ≤ 48000, The sample rate the song is rendered at: 44100 or 48000. |
| `scale` | enum | one of `major`, `minor`, `harmonicMinor`, `melodicMinor`, `dorian`, `phrygian`, `lydian`, `mixolydian`, `locrian`, `majorPentatonic`, `minorPentatonic`, `blues` | optional, The scale from `tonic` up. It changes no sound. |
| `sections` | list | `Section` | The parts of the song in time, not overlapping, on bar lines. |
| `swing` | number | fraction | ≥ 0, ≤ 1, How late every second note of `swingGrid` is played: 0 straight, 1 on the last note of a triplet. The stored notes do not move. |
| `swingGrid` | enum | one of `eighth`, `sixteenth` | The notes `swing` moves. |
| `tonic` | enum | one of `c`, `cSharp`, `dFlat`, `d`, `dSharp`, `eFlat`, `e`, `f`, `fSharp`, `gFlat`, `g`, `gSharp` and 5 more | optional, The note the music rests on. It changes no sound: the editor and the checks read it. |
| `tracks` | list | `Track` | The tracks from top to bottom; the one of kind `master` is last. |

### `Automation`

tool id `automation:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `keys` | json | array of [`AutomationKey`](#automationkey) | The keys, written and read whole, in increasing time. Before the first and after the last the value holds. |
| `param` | string |  | read-only, What changes: a field or a parameter of the object that has the automation. |

### `Clip`

tool id `clip:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `duration` | integer | `beat` | ≥ 1, ≤ 660602880, How long it plays; longer than its pattern, the pattern repeats, and longer than its recording, there is silence after it. |
| `fadeIn` | integer | `beat` | optional, ≥ 0, ≤ 660602880, How long it takes to reach its full level. When that is longer than the clip, it goes on in the clip that continues it, as the second part of a split one does. |
| `fadeOut` | integer | `beat` | optional, ≥ 0, ≤ 660602880, How long it takes to fall silent at its end. When that is longer than the clip, it begins in the clip that this one continues. |
| `gain` | number | [`dB`](#domain-units) | optional, ≥ -96, ≤ 15, Louder or softer than the notes or the recording are. |
| `muted` | boolean |  | optional, It is not played. |
| `pattern` | ref | `Pattern` | optional, What it plays on a track of kind `instrument`. Clips that share a pattern change together. |
| `recording` | ref | `Recording` | optional, What it plays on a track of kind `audio`, at the recording's own speed whatever the tempo is. |
| `sourceIn` | integer | `beat` | ≥ 0, ≤ 660602880, How far into the pattern it starts. The recording starts to sound this long before the clip does. |
| `start` | integer | `beat` | ≥ 0, ≤ 660602880, Where it starts in the song. |

### `Effect`

tool id `effect:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `automations` | list | `Automation` | Changes over time of its parameters and of `mix`. |
| `enabled` | boolean |  | False: the sound passes unchanged. |
| `kind` | string |  | read-only, The effect, a word `preset.list` answers. |
| `mix` | number | fraction | ≥ 0, ≤ 1, How much of the changed sound is heard: 1 only it, 0 none of it. |
| `params` | map | entries `*` | The parameters that differ from the effect's own values, by name. |

`Effect.params` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | number |  | required | The value, in the unit the parameter has in `preset.list`. |

### `Instrument`

tool id `instrument:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `automations` | list | `Automation` | Changes over time of its parameters. |
| `kind` | string |  | The instrument, a word `preset.list` answers. |
| `params` | map | entries `*` | The parameters that differ from the instrument's own values, by name. |
| `preset` | string |  | optional, The preset the parameters came from: a note for people, it changes no sound. |
| `recording` | ref | `Recording` | optional, What a `sampler` plays at the pitch of each note; no other instrument has one. |

`Instrument.params` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | number |  | required | The value, in the unit the parameter has in `preset.list`. |

### `Note`

tool id `note:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `duration` | integer | `beat` | ≥ 1, ≤ 660602880, How long it is held. |
| `muted` | boolean |  | optional, It is not played. |
| `pitch` | integer | [`semitone`](#domain-units) | ≥ 0, ≤ 127, 60 is middle C, 69 the A at 440 Hz. For drums each pitch is a drum. |
| `start` | integer | `beat` | ≥ 0, ≤ 660602880, Where it starts, from the start of its pattern. |
| `velocity` | number | fraction | ≥ 0, ≤ 1, How hard it is played, above 0. |

### `Pattern`

tool id `pattern:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `duration` | integer | `beat` | ≥ 1, ≤ 660602880, How long it is before it repeats. |
| `name` | string |  | What the pattern is called. |
| `notes` | list | `Note` | Its notes, in no particular order. |
| `swing` | number | fraction | optional, ≥ 0, ≤ 1, In place of the song's `swing`. |

### `Recording`

tool id `recording:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `asset` | blob | [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref) | read-only, The audio file it is, by the SHA-256 of its bytes. The song does not hold the bytes: the host keeps them, or the file carries them beside the song. |
| `duration` | integer | `tick` | read-only, ≥ 1, ≤ 457228800000000, How long the file sounds, at most 30 minutes. It is read from the file once, when it is added. |
| `name` | string |  | What the recording is called. |

### `Section`

tool id `section:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `color` | json | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) | optional, The color it is shown in. |
| `duration` | integer | `beat` | ≥ 1, ≤ 660602880, Whole bars. |
| `fit` | enum | one of `fixed`, `repeat` | What `song.fit` may do: leave it as it is, or add and drop phrases. |
| `name` | string |  | An intro, a verse. |
| `phrase` | integer | `beat` | optional, ≥ 1, ≤ 660602880, The whole bars `song.fit` adds or drops at a time; left out, the section itself. |
| `start` | integer | `beat` | ≥ 0, ≤ 660602880, Where it starts, on a bar line. |

### `Send`

tool id `send:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `automations` | list | `Automation` | Changes over time of `level`. |
| `level` | number | [`dB`](#domain-units) | ≥ -96, ≤ 15, How loud the copy is. |
| `preFader` | boolean |  | optional, The copy is taken before the fader and the pan. |
| `submix` | ref | `Track` | The track of kind `submix` it goes to. |

### `Track`

tool id `track:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `automations` | list | `Automation` | Changes over time of `volume` and `pan`. |
| `clips` | list | `Clip` | What the track plays and when, not overlapping: patterns on a track of kind `instrument`, recordings on one of kind `audio`. |
| `color` | json | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) | optional, The color it is shown in. |
| `effects` | list | `Effect` | The effects in the order the sound passes them, before the fader. |
| `instrument` | ref | `Instrument` | optional, owns, What plays the notes: a track of kind `instrument` has one, no other has. |
| `kind` | enum | one of `instrument`, `audio`, `submix`, `master` | read-only, An instrument with its notes, recordings, a strip other tracks play into, or the one strip everything ends in. |
| `muted` | boolean |  | optional, It is not heard. |
| `name` | string |  | What the track is called. |
| `output` | ref | `Track` | optional, The submix it plays into; left out, the master. |
| `pan` | number | fraction | ≥ -1, ≤ 1, -1 (left) to 1 (right). |
| `sends` | list | `Send` | Copies of the sound for submixes. |
| `solo` | boolean |  | optional, While any track has it, only those are heard. |
| `volume` | number | [`dB`](#domain-units) | ≥ -96, ≤ 15, The fader. -96 is silence. |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `AutomationKey`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `time` | [`kdm.Beat`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmbeat) |  | required | Where the key is, from the start of the song. |
| `value` | number |  | required | The value there, in the unit of what changes. |
| `easing` | [`kdm.Easing`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmeasing) |  |  | How the value moves to the next key; left out, in a straight line. |

## Domain units

The units of the kit's domain the schema declares (`units`), beside KitModel M29's; a `unit` names one of them:

| Unit | What it is |
| --- | --- |
| `Hz` | Cycles a second, or samples a second. |
| `dB` | Decibels: a level or gain relative to full scale (0 dB is unchanged). |
| `semitone` | A half step: the distance between two neighbouring keys of a piano. |

## Shared types

The shared types this format stores, defined in kition-base:

- [`kdm.Beat`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmbeat)
- [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.Easing`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmeasing)
- [`kdm.MusicMap`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmmusicmap)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file
