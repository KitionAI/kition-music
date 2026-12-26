/** The edits that bring sounds into the song. Each is one step to undo. */
import type { Music, Step } from '../music'
import type { Track } from '../song/model'
import { snapped } from '../song/time'
import type { Taken } from './useRecordings'

const added = ({ name, asset }: Taken): Step => ({ command: 'recording.add', params: { name, asset } })

/**
 * Puts sounds into the song, all starting at `at`: the first on `track` when it has room there, the
 * others each on a track of its own, as the parts of a mix come.
 */
export async function addSounds(music: Music, sounds: readonly Taken[], track: Track | null, at: number): Promise<void> {
  const { song, time, steps, view } = music
  if (!sounds.length) return
  const start = Math.max(0, Math.round(at))
  const chosen = song.tracks.findIndex((one) => one.id === (track?.id ?? view.get().track))
  const before = song.tracks[chosen + 1]
  const place = chosen >= 0 && before && before.kind !== 'master' ? { before: before.id } : {}
  const all: Step[] = []
  const clips: number[] = []
  let last = track?.id ?? null
  for (const [count, sound] of sounds.entries()) {
    // To the end of the sound, not a hair before it.
    const duration = Math.max(1, Math.ceil(time.beat(time.seconds(start) + sound.seconds)) - start)
    const free = count === 0 && track?.kind === 'audio' && !track.clips.some((clip) => start < clip.start + clip.duration && clip.start < start + duration)
    const recording = `$${all.push(added(sound)) - 1}`
    const on = free ? track.id : `$${all.push({ command: 'track.add', params: { kind: 'audio', name: sound.name, ...place } }) - 1}`
    clips.push(all.push({ command: 'clip.add', params: { track: on, recording, start, duration } }) - 1)
    last = on
  }
  const made = await steps(all)
  if (!made) return
  const ids = clips.map((clip) => String(made[clip]?.id))
  const on = last?.startsWith('$') ? String(made[Number(last.slice(1))]?.id) : last
  view.set({ clips: ids, clip: ids.at(-1) ?? null, pattern: null, track: on, section: null, notes: [], area: 'arrange' })
}

/** Asks for a file and puts it on a track, at the playhead unless `at` says where. */
export async function importSound(music: Music, track: Track | null = null, at?: number): Promise<void> {
  const { recordings, time, player, view } = music
  const where = at ?? snapped(time, player.beat(), view.get().grid)
  const sound = await recordings.pick()
  if (sound) await addSounds(music, [sound], track, where)
}

/** What a sampler is to play: a sound the song has, else a file the person chooses. `null` when they choose none. */
export async function soundForSampler({ song, recordings }: Music): Promise<{ first: readonly Step[]; recording: string } | null> {
  const has = song.recordings[0]
  if (has) return { first: [], recording: has.id }
  const sound = await recordings.pick()
  return sound && { first: [added(sound)], recording: '$0' }
}

/** Has a sampler play another file. */
export async function loadSampler(music: Music, track: string): Promise<void> {
  const sound = await music.recordings.pick()
  if (sound) await music.steps([added(sound), { command: 'instrument.set', params: { id: track, recording: '$0' } }])
}
