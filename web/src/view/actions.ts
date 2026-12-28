/** What keys and menus do with the selection. */
import { toast } from '@kition/base/editor'
import type { Music, Step } from '../music'
import type { Note } from '../song/notes'
import { QUARTER, clipOf, patternOf, playedBy, type Clip } from '../song/model'
import { snapped, type SongTime } from '../song/time'

type Copied = { clips: readonly { track: string; clip: Clip; /** `insideOf` it. */ inside: number }[] } | { notes: readonly Note[] }
let copied: Copied | null = null

const inNotes = (music: Music) => ['notes', 'steps'].includes(music.view.get().area)

/** The ids `edit.delete` and `edit.duplicate` are to act on; empty when nothing is selected, and in the panels that select nothing. */
export function selected(music: Music): readonly string[] {
  const { clips, notes, section, area } = music.view.get()
  if (inNotes(music)) return notes
  if (area !== 'arrange') return []
  return clips.length ? clips : section ? [section] : []
}

export async function deleteSelected(music: Music): Promise<void> {
  const ids = selected(music)
  if (ids.length && !music.readOnly) await music.run('edit.delete', { ids })
}

export async function duplicateSelected(music: Music): Promise<void> {
  const ids = selected(music)
  if (!ids.length || music.readOnly) return
  const made = await music.run<{ ids?: string[] }>('edit.duplicate', { ids })
  if (made?.ids) music.view.set(inNotes(music) ? { notes: made.ids } : { clips: made.ids })
}

export function selectAll(music: Music): void {
  const { view, song, notes } = music
  if (inNotes(music)) view.set({ notes: (notes.get(view.get().pattern ?? '') ?? []).map((note) => note.id) })
  else view.set({ clips: song.tracks.flatMap((track) => track.clips.map((clip) => clip.id)), section: null })
}

export function copySelected(music: Music): boolean {
  const { view, song, notes, time } = music
  const { clips, pattern, notes: chosen } = view.get()
  if (inNotes(music)) {
    const all = (notes.get(pattern ?? '') ?? []).filter((note) => chosen.includes(note.id))
    if (all.length) copied = { notes: all }
    return all.length > 0
  }
  const all = selected(music).length ? clips.map((id) => clipOf(song, id)).filter((found) => found !== null) : []
  if (all.length) copied = { clips: all.map(({ clip, track }) => ({ clip, track: track.id, inside: insideOf(time, clip) })) }
  return all.length > 0
}

/** The most notes one `note.add` takes. */
const ADDED = 2_000
/** How far an arrow key moves notes without a grid: a little, but heard. */
const LITTLE = QUARTER / 32

/** Adds notes to a pattern as one step to undo, however many, and selects them; `null` when they were refused. */
export async function addNotes({ steps, view }: Music, pattern: string, notes: readonly Omit<Note, 'id'>[]): Promise<readonly string[] | null> {
  const parts = Array.from({ length: Math.ceil(notes.length / ADDED) }, (_, at) => notes.slice(at * ADDED, (at + 1) * ADDED))
  const made = await steps(
    parts.map((part) => ({
      command: 'note.add',
      params: { pattern, notes: part.map(({ start, duration, pitch, velocity, muted }) => ({ start, duration, pitch, velocity, ...(muted ? { muted: true } : {}) })) },
    })),
  )
  if (!made) return null
  const ids = made.flatMap((answer) => answer.ids as string[])
  view.set({ notes: ids })
  return ids
}

/** How far into its recording a clip starts, in seconds: the moment of the sound a copy starts at too. */
export const insideOf = (time: SongTime, clip: Clip) => time.seconds(clip.start) - time.seconds(clip.start - clip.sourceIn)

/**
 * Everything a copy of a clip that starts at `start` has of the first but what it plays. A pattern is
 * entered at the same beat; a recording at the same moment (`inside`), so many beats as that is there.
 * The fades of a part of a split clip may go on in the next part: a copy has them as long as it is, both
 * together, in the same proportion.
 */
export function lookAt(time: SongTime, clip: Clip, start: number, inside: number) {
  const { duration, gain, muted } = clip
  const [into, out] = [Math.min(clip.fadeIn, duration), Math.min(clip.fadeOut, duration)]
  const share = Math.min(1, duration / Math.max(1, into + out))
  const [fadeIn, fadeOut] = [Math.floor(into * share), Math.floor(out * share)]
  const sourceIn = clip.recording ? Math.max(0, Math.round(start - time.beat(time.seconds(start) - inside))) : clip.sourceIn
  return { duration, sourceIn, gain, fadeIn, fadeOut, muted }
}

/** The most commands that are one step to undo. */
const TOGETHER = 1_000

/** Runs a command for each of the clips that are chosen. More than are one step to undo are refused, and the person is told. */
export async function eachClip({ steps, t }: Music, all: readonly Step[]): Promise<readonly Record<string, unknown>[] | null> {
  if (all.length <= TOGETHER) return steps(all)
  toast.error(t('clips.tooMany', { count: all.length, most: TOGETHER }))
  return null
}

/** Puts what was copied where the playhead is. */
export async function paste(music: Music): Promise<void> {
  const { view, song, time, player, readOnly } = music
  if (!copied || readOnly) return
  const { pattern, clip, grid } = view.get()
  const beat = snapped(time, player.beat(), grid)
  if ('notes' in copied) {
    const target = patternOf(song, pattern)
    if (!target) return
    const shown = clipOf(song, clip)?.clip
    const first = Math.min(...copied.notes.map((note) => note.start))
    const last = Math.max(...copied.notes.map((note) => note.start))
    // The playhead's place in the pattern, when the clip shown is where it is; else the pattern's start.
    const inside = shown && beat >= shown.start && beat < shown.start + shown.duration ? (beat - shown.start + shown.sourceIn) % target.duration : 0
    const from = Math.min(inside, Math.max(0, target.duration - 1 - (last - first)))
    await addNotes(music, target.id, copied.notes.map((note) => ({ ...note, start: note.start - first + from })))
    return
  }
  const first = Math.min(...copied.clips.map((one) => one.clip.start))
  const steps = copied.clips.map(({ clip: one, track, inside }) => {
    const start = beat + one.start - first
    return { command: 'clip.add', params: { track, ...playedBy(one), start, ...lookAt(time, one, start, inside) } }
  })
  const made = await eachClip(music, steps)
  if (made) view.set({ clips: made.map((answer) => String(answer.id)) })
}

/** Moves the selection by a step of the grid, or notes up and down. */
export async function nudge(music: Music, along: -1 | 0 | 1, up: number): Promise<void> {
  const { view, time, player, readOnly, notes } = music
  const { clips, grid, pattern, notes: chosen, track } = view.get()
  const step = along * (grid || LITTLE)
  if (readOnly) return
  if (inNotes(music)) {
    if (!chosen.length || (!step && !up)) return
    const done = await music.run('note.move', { ids: chosen, ...(step ? { startBy: step } : {}), ...(up ? { pitchBy: up } : {}) })
    const first = (notes.get(pattern ?? '') ?? []).find((note) => chosen.includes(note.id))
    if (done && up && first) player.touch(track, first.pitch + up, first.velocity)
  } else if (selected(music).length && clips.length && step) await music.run('clip.move', { ids: clips, startBy: along * (grid || time.beatAt(0)) })
}

/** Cuts the selected clips where the playhead is; those it does not cross stay whole. */
export async function splitAtPlayhead(music: Music): Promise<void> {
  const { view, song, player, time, readOnly } = music
  if (readOnly) return
  const { clips, grid } = view.get()
  const at = snapped(time, player.beat(), grid)
  const crossed = clips.filter((id) => {
    const found = clipOf(song, id)?.clip
    return found && at > found.start && at < found.start + found.duration
  })
  if (crossed.length) await music.steps(crossed.map((id) => ({ command: 'clip.split', params: { id, time: at } })))
}
