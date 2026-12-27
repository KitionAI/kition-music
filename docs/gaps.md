# Gaps

Every known shortfall of Kition Music, from the feature catalogue. Update the feature in
`features.yaml` when you land work, then this list. The order of work is in [roadmap.md](roadmap.md).

## Features not done

| Feature | Status | What is missing |
|---|---|---|
| `music.review.comments` | missing | A song has no comments. |
| `music.collab.live` | missing | The engine merges drafts and follows copies; the editor does not co-edit. |

## Differences on features that work

- **One time signature by hand:** the editor sets the song's time signature when there is one; a song with
  several is changed by commands.
- **Notes come from the mouse and the letter keys:** no MIDI keyboard, and what is played is not recorded.
- **Twelve instruments and a sampler:** eight play recordings of a real one, four compute their sound. There
  is no voice, no guitar with steel strings and no other wind or brass, and a song that is sung needs a
  recording of the singer.
  The sampler plays one recording the person or the agent brings, without zones for several pitches or
  velocities.
- **The recorded instruments have few takes of a note:** the piano has two, for soft and for hard notes. The
  strings, the flute, the fiddle and the guitar have none for hard notes alone, so a hard note there is louder
  and brighter, not bowed, blown or plucked harder. There is no plucked or short stroke of the strings.
- **The top of the piano is thinner in mono:** what the two microphones heard cancels in part, by up to 9 dB
  for single notes, where a player adds left and right together.
- **Recorded instruments are held decoded,** as recordings are: all eight take about 280 MB, once in the engine
  and once in what plays; a song has those it plays.
- **A tempo change inside a ramp divides it anew:** a ramp sounds in steps of a 16th note. A change put into
  one between two of them begins new steps, so what follows can move by some milliseconds.
- **A recording is brought in, not made:** the editor does not record from a microphone.
- **A recording is played as it is:** it is not stretched to a tempo, transposed, or cut into its beats, and
  its own tempo and key are not found out.
- **A copy of part of a split clip has shorter fades:** a fade that runs on into the next clip is no longer
  than the clip in a copy that is dragged or pasted in the editor, so the copy can sound different from the
  original there. One that `edit.duplicate` makes keeps it.
- **`song.fit` does not try every way of a very fine song:** with several sections of very short phrases there
  are billions. It then finds one that is as long as asked, but perhaps not the one with the fewest changes.
- **Recordings are held decoded:** an hour of them, the most a song has, takes about 1.4 GB of the engine's
  memory at 48 kHz, beside what the player holds of those that are played. A song whose file carries them
  has its last saved file in memory too, so that the next save compresses only what is new.
- **An audio file an agent adds in an open editor goes through the engine:** it gives the file's bytes, or a
  path the host lends; the editor then has the host keep them. It does not name a file attached to the
  conversation, which the published editor SDK cannot do yet. Its bytes stay in the song's file as well.
- **A copy of a song elsewhere has no bytes until its host has them:** changes exchanged between copies name
  an audio file and do not hold it. Until the host hands it over, the recording is missing there.
- **A song file from an editor whose host keeps audio files does not carry them:** a program without that
  host, as `kition-music` by itself, also on the same machine, refuses to measure such a song or to export it
  as sound until the same files are added again.
- **A draft in the editor has no audio files of its own yet:** a sound an agent adds by its bytes in a draft
  is missing after the draft is merged, and sounds the host keeps are missing in the draft.
- **The most a song has is asked for when something is added:** two people who each add nearly an hour of
  recordings have a song of nearly two when their changes come together. An hour of it is decoded; the
  recordings beyond it are silent, and `music.missing-recording` names them. A song that comes to more than
  200,000 notes or 20,000 clips that way keeps them all, and takes no more.
- **The file of a deleted recording stays in memory for an undo** when no host keeps it, and counts toward the
  1 GB of audio files until the song is saved and opened again.
- **`music_export` does not pass on a warning:** the answer of `file.export` says which recordings a MIDI file
  leaves out; the agent tool answers only the file.
- **A long song is not measured by `music_check`:** it reports `music.measure-pending`, and checks the
  sound after `song.measure` has rendered it.
- **An export has a largest size:** the editor writes at most 512 MB for one file (about half an hour of
  24 bits) and 2 GB for the files of all tracks, and refuses more before it starts.
- **Measures find faults, not taste:** loudness, peaks, balance, silence and stolen voices are numbers;
  whether a song sounds good is for a person to hear.
- **MIDI export writes what is heard, not the sounds:** swing and clips are written into the notes, and
  each track has its volume and pan. Each instrument asks for the General MIDI sound that is nearest to
  it, the zither for the koto, and both drum kits are on the drum channel; the synthesizer and the
  sampler ask for a synthesizer lead. Two drum kits, and more than fifteen other tracks, are on more than
  one port; a player that knows one port only gives them the sound of the last.
  Effects, sends, automation and the instruments' parameters are not in the file.
- **MIDI import takes notes, volume, pan and the held pedal, tempos, time signatures, the key and
  markers:** other controllers, pitch bend and pressure are passed over. A track gets the instrument that
  sounds nearest to what it asks for: harps and plucked strings the guitar, piccolos and recorders the
  flute, violins the strings. One that asks for nothing is a piano, and a drum track the acoustic drums
  but for the electronic kits. A drum that one kit has no sound for is on a track for the other; what neither
  has is silent: the vibraslap, the timbales, the agogos, the whistles, the guiros and the cuicas. Organs,
  voices, reeds, brass, distorted guitars and the synthesizers of General MIDI all get one synthesizer, and
  so does a flute or a fiddle that plays chords, as the ones here play one note at a time.
- **A picture has no words:** the arrangement shows sections, clips and notes; names are in
  `music_inspect`.
