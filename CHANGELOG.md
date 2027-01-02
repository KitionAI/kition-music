# Changelog

Changes to Kition Music, newest first. A version is the `version` in `kit.json`.

## Unreleased

## 0.2.2027010117

- `music_create` takes no `size`, and refuses one: a song has no size of its own. It took a size and made the same file without it.

## 0.2.2027010100

- Changes since 0.2.2026123007.

## 0.2.2026123007

- File > Import… asks for a MIDI file and brings it in, and a `.mid` file can be dropped on the editor. One
  whose tempos or time signatures cannot be a song's can come in with its notes alone.
- The steps of a long tempo ramp come back from a MIDI file as a ramp, where a ramp sounds as they do; other
  tempos stay as they are. A song with more than 1,000 tempos can still be edited down to that many.
- `note.move` puts no note outside its pattern. A section that is duplicated keeps its automation and its
  tempo ramps, and those of the original. A section is always made of whole phrases, also after a change of
  time signature.
- Playing waits for the sounds of the instruments the song has, a minute at most, goes on through the silence of
  a one-shot, and stops when another song takes the place of the one that is open, of which nothing is heard
  any more.
- An export says when the song is too loud for its file, or still sounds where the file ends. A recording that
  is missing and only heard through a send is told before the export, not left out.
- A song too large to play or to write as MIDI is refused with what to do, and one with very many notes no
  longer stops the arrangement.
- An audio file an agent adds is kept by the host before the command runs, so it is there after a draft is
  merged; a host that keeps no files refuses it. A draft has the sounds of its song. Several files in one call
  are looked at in the order of the steps, and a call that fails takes no room from the next.
- K turns the letter keys off again. An audio file dropped on a track's name comes in too.

## 0.2.2026122913

- The kit: songs (`.kmusic`) of sections, tracks, patterns, notes and clips; tempo and time
  signature maps; instruments, effects, sends and automation as data; `song.fit`; MIDI import and
  export; `music_check`; a picture of the arrangement and of a pattern; the headless executable.
- The editor: the arrangement with its sections, tracks and clips, the piano roll, drum steps, mixer,
  sounds and automation, all by hand.
- Songs are played in the editor, from any place and while they are edited, with a loop, a metronome and
  the letter keys as a keyboard.
- Songs have recordings: `recording.add` brings in an audio file (WAV, MP3, AAC, FLAC, Ogg, AIFF) of at most
  30 minutes and 450 MB, and tracks of kind `audio` play it with `clip.add {track, recording, start}`, at its
  own speed whatever the tempo is. `recording.rename` and `edit.delete` work on it, and any number of clips
  and samplers play one. The song names the file; the host keeps its bytes, or the song's file carries them.
  All of a song sound for an hour at most and have 1 GB.
- A sampler (`instrument: {kind: "sampler", recording}`) plays a recording at the pitch of each note, with
  an envelope, a filter and presets.
- Eight instruments play recordings of a real one, which come with the kit: `piano`, `electricBass`,
  `acousticDrums`, `strings`, `flute`, `fiddle`, `zither` and `guitar`, each with presets. `preset.list` marks
  them `"recorded": true`. The flute and the fiddle play one note at a time: notes that touch are one breath.
  No two strikes or plucks are quite alike, and soft ones are darker.
- `preset.list` of one `kind` tells `heardAfter` of the presets whose notes need time to sound, such as
  strings and pads: how long after its start a note has half the loudness it holds.
- A damaged audio file is refused and never stops the editor.
- Undo or Redo back to what the file holds leaves nothing to save.
- Every channel of a recording is heard, but the low one of six and more. An export goes on until a one-shot
  is over, also through silence, for up to 30 seconds after the song.
- `music.missing-recording` in `music_check`: a song whose audio file is not there, or is not the one it
  names, says so, and while the recording is heard is not measured or exported as sound until it is.
- `note.humanize` varies the starts and velocities of notes a little; the same `seed` does the same.
- In the editor an audio file is dropped on the arrangement or chosen from a menu; its clip shows its shape
  and is played. The sound panel chooses what a sampler plays, and "Vary Timing and Velocity" is in the menu
  of the notes.
- Clips that join keep their own gain until just before they meet: in the last 1/96 of a quarter note, 5 ms
  at 120 beats a minute, the level slides to the second's, so that there is no click. Before, it slid all
  the way.
- The two parts of a split clip sound as it did, also when it is cut inside a note or a fade: both go on in
  the second part while it continues the first. So do copies in a row of a clip that ends with its pattern:
  they sound as the pattern looped in one clip.
- `song.fit` answers soon whatever the sections of a song are, and names no length that no song can have. A
  song made longer keeps to 20,000 clips, 10,000 keys in an automation and 1,000 tempos and meters each.
- `edit.steps` runs several commands, at most 1,000, as one step to undo, all or none, for the editor's
  gestures.
- `music_inspect` answers the color of a track and of a section.
- An agent reads every note of a long pattern: a page of `pattern.get` is one that reaches it whole, and
  `nextOffset` goes on from its end.
- `file.render` takes a `scale` up to 2, and draws the picture with twice the pixels instead of
  enlarging it, so `music_inspect` answers a preview at scale 2.
- Songs are heard: drums, bass, a subtractive synthesizer and an electric piano play a track's notes,
  each with presets (`track.add {instrument: {kind, preset?}}`, `instrument.change`, `preset.list`).
- `file.export` and `music_export` write a WAV file of 16, 24 or 32 bits (`bitDepth`), or one for
  each track or submix that plays into the master (`stems`), with the song's tempos, time signatures
  and sections in it. The editor's export dialog shows how far it is and can stop. A song too long
  for a file, and a stem too loud for one of whole numbers, are refused with what to do.
- `song.measure` answers a song's loudness, peaks, balance, silences and voices: of the mix, of each
  section and of each track; `ids` tells only of the tracks and sections named.
- `music_check` also reports what is wrong with the sound: `music.clipping`, `music.peak-near-limit`,
  `music.loudness-high`, `music.loudness-low`, `music.tail-cut`, `music.voices-stolen`,
  `music.note-out-of-range` and `music.measure-pending`; and `music.unplayable-song`, for one that is
  too long, plays too many notes, holds more than 4,096 of them at once on a track, or has effects that
  take more than 512 MB. The player, `song.measure` and the exports refuse such a song in the same words.
- A write with a `basis` gives way to another's change of what it rests on, tempos, time signatures
  and sections among it, and for `song.fit` and `section.move` all the music they move; before,
  `song.set`, `song.rename`, `song.setTempo`, undo and redo failed with one.
- `preset.list` answers the names of the instruments, presets and effects, and the parameters of the one
  `kind` asks for; before, an agent was given a list cut in the middle.
- An automation of an effect's mix moves how much of the effect is heard and nothing else; on a reverb or
  a delay it also moved the parameter of that name, and the effect was next to silent.
- `note.quantize` moves no note onto the pattern's end, where it would not be heard: a late last note goes
  to the last place of the grid.
- A color with a member other than `rgb` is refused, and `music_inspect` answers an automation's keys.
- `automation.set` asked of an object without the value names the one that has it: `cutoff` of a track
  names the track's instrument. `track.add` answers the id of that instrument.
- `canUndo` and `canRedo` are the person's own: the editor offered Undo after an agent alone had changed the
  song, and it took nothing back.
- The writing format says that each step of a run is one undoable command. It said that a run was one step in
  the history.
- Every instrument comes back from a MIDI file as itself: each has the General MIDI program nearest to it, the
  acoustic drums the standard kit. The recorded ones were written as a synthesizer lead and the acoustic drums
  as a melody. A file of another program is played by what sounds nearest: strings by the strings, a flute by
  the flute, guitars by the guitar.
- Every drum of a MIDI file is heard that one of the two kits has. What the kit of its track has no sound for is on
  a track of its own for the other kit: the second kick, the clap and the congas were silent.
- A flute or a fiddle of a MIDI file that plays chords is one synthesizer also when the notes of a chord start a
  little apart, or one starts while another sounds on. Slurred notes stay a line.
- Two drum kits, and more than fifteen other tracks, keep their own sounds, volumes and pans in a MIDI file: each
  track then names the port it is on.
- Saving a song with recordings compresses only the audio files that are new since the last save, and packed
  ones, such as an MP3, not at all. The first save after a song is opened still compresses the others. Up to 256 MB of
  the compressed files stay in memory for that, and nothing else of the saved file.
- The kit refuses a Kition older than 0.2.12 and says which one it needs. An older one passes on the times an agent
  writes as the file's own units.
- An agent names an audio or MIDI file by its path in the workspace, also for a song in a subfolder; a file
  above the song's folder was refused.
