/** Files a person drags in. */
import type { Music } from '../music'
import { trackOf } from '../song/model'
import { addSounds } from './edits'
import type { SoundFile } from './useRecordings'

/** The files a song's notes are read from. */
export const MIDI_FILES = ['mid', 'midi']
export const isMidiFile = (name: string) => MIDI_FILES.includes(name.split('.').at(-1)?.toLowerCase() ?? '')

export const holdsFiles = (data: DataTransfer) => data.types.includes('Files')

/** The files let go of, taken at once, as the browser forgets them after the event; none is read yet. */
export const filesOf = (data: DataTransfer): readonly SoundFile[] =>
  [...data.files].map((file) => ({ name: file.name, size: file.size, read: async () => new Uint8Array(await file.arrayBuffer()) }))

/**
 * Brings files into the song: sounds at `at`, the first on the track `on` when it has room there, and the
 * tracks of MIDI files where the files have them. `latest` is the song now: it may change while they are read.
 */
export async function bringFiles(latest: () => Music | null, files: readonly SoundFile[], on: string | null, at: number): Promise<void> {
  const first = latest()
  if (!first) return
  const sounds = files.filter(({ name }) => !isMidiFile(name))
  if (sounds.length) {
    const taken = await first.recordings.take(sounds)
    const now = latest()
    if (now) await addSounds(now, taken, trackOf(now.song, on), at)
  }
  for (const file of files.filter(({ name }) => isMidiFile(name))) await first.importMidi(file)
}
