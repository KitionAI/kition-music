/** What dragging in the arrangement does: what it shows on the way, and the commands it ends in. */
import type { Music, Step } from '../music'
import { clipOf, patternOf, playedBy, recordingOf, trackOf, type Clip, type Section, type Song, type Track } from '../song/model'
import { snapped, type SongTime } from '../song/time'
import type { Loop } from '../player/player'
import { instrumentOf, isDrums } from '../sound/sounds'
import { eachClip, insideOf, lookAt } from '../view/actions'
import type { Preview } from './draw'
import { rowsOf, wideAs, type Edge, type Frame } from './frame'

/** Where the pointer is: a beat, a row of the tracks, and which keys are held. */
export type Place = { beat: number; row: number; x: number; y: number; free: boolean; copy: boolean }

export type Drag =
  | { kind: 'move'; from: Place; clip: Clip; clips: readonly { clip: Clip; track: Track }[] }
  | { kind: 'length'; from: Place; clip: Clip; track: Track; edge: Exclude<Edge, null> }
  | { kind: 'section'; from: Place; section: Section; edge: Exclude<Edge, null> }
  | { kind: 'newSection'; from: Place }
  | { kind: 'loop'; from: Place }
  | { kind: 'marquee'; from: Place }

/** The drag with its clips as they are in the song now: what somebody else changed of them meanwhile stays. */
export function asNow(drag: Drag, song: Song): Drag {
  if (drag.kind === 'length') return { ...drag, ...clipOf(song, drag.clip.id) }
  if (drag.kind !== 'move') return drag
  return { ...drag, clip: clipOf(song, drag.clip.id)?.clip ?? drag.clip, clips: drag.clips.map((held) => clipOf(song, held.clip.id) ?? held) }
}

/** The closest two lines of a grid may be on the screen to be worth snapping to. */
const APART = 5

/** The grid at `beat`: the one chosen, or beats or bars where that is too fine to be seen. */
export function gridAt(frame: Frame, time: SongTime, grid: number, beat: number): number {
  if (grid <= 0) return 0
  return [grid, time.beatAt(beat), time.barAt(beat)].find((step) => step >= grid && wideAs(frame, step) >= APART) ?? time.barAt(beat)
}

/** Whether a clip would lie over another of the track, those of `own` left out. */
export function covered(track: Track, start: number, end: number, own: ReadonlySet<string>): boolean {
  return track.clips.some((clip) => !own.has(clip.id) && start < clip.start + clip.duration && clip.start < end)
}

type Moved = { by: number; rows: number }

/** How far a move goes: on the grid, not before the start, and only onto tracks that play such clips. */
function moved(drag: Drag & { kind: 'move' }, now: Place, frame: Frame, song: Song, time: SongTime, grid: number): Moved {
  const wanted = drag.clip.start + now.beat - drag.from.beat
  const start = now.free ? Math.round(wanted) : snapped(time, wanted, gridAt(frame, time, grid, wanted))
  const first = Math.min(...drag.clips.map(({ clip }) => clip.start))
  const by = Math.max(-first, start - drag.clip.start)
  const all = rowsOf(song)
  const rows = now.row - drag.from.row
  const fits = drag.clips.every(({ track }) => all[all.findIndex((one) => one.id === track.id) + rows]?.kind === track.kind)
  return { by, rows: fits ? rows : 0 }
}

/** The stretch from one place to another in whole steps, at least one. */
function stretch(frame: Frame, time: SongTime, grid: number, a: number, b: number): Loop {
  const [low, high] = [Math.min(a, b), Math.max(a, b)]
  const step = gridAt(frame, time, grid, low) || 1
  const start = snapped(time, low, step)
  return { start, end: Math.max(start + step, snapped(time, high, step)) }
}

/** A section's stretch: whole bars, beside the others. */
function bars(song: Song, time: SongTime, own: string | null, a: number, b: number): { start: number; duration: number } | null {
  const [low, high] = [time.barStart(Math.max(0, Math.min(a, b))), Math.max(a, b)]
  const last = time.barStart(Math.max(0, high))
  let [start, end] = [low, high > last ? last + time.barAt(last) : last]
  for (const other of song.sections) {
    if (other.id === own) continue
    const stop = other.start + other.duration
    if (stop <= Math.max(a, b) && stop > start && other.start <= Math.min(a, b)) start = stop
    else if (other.start >= Math.min(a, b) && other.start < end) end = other.start
  }
  if (end <= start) end = start + time.barAt(start)
  const free = song.sections.every((other) => other.id === own || end <= other.start || start >= other.start + other.duration)
  return free ? { start, duration: end - start } : null
}

/** The beat at which a clip's recording is over. */
function recordingEnd(song: Song, time: SongTime, clip: Clip): number {
  return Math.ceil(time.beat(time.seconds(clip.start - clip.sourceIn) + (recordingOf(song, clip.recording)?.seconds ?? 0)))
}

/** The clip with another start or end: never over its neighbours, never shorter than a step. */
function lengthened(drag: Drag & { kind: 'length' }, now: Place, frame: Frame, song: Song, time: SongTime, grid: number): Clip {
  const { clip, edge } = drag
  // Its neighbours as they are now.
  const track = trackOf(song, drag.track.id) ?? drag.track
  const end = clip.start + clip.duration
  const by = now.beat - drag.from.beat
  const place = (beat: number) => (now.free ? Math.round(beat) : snapped(time, beat, gridAt(frame, time, grid, beat)))
  const least = Math.min(clip.duration, now.free ? 1 : gridAt(frame, time, grid, clip.start) || 1)
  const others = track.clips.filter((one) => one.id !== clip.id)
  if (edge === 'end') {
    const next = Math.min(...others.filter((one) => one.start >= end).map((one) => one.start))
    // A recording is not repeated: there is nothing to hear after it.
    const last = clip.recording ? Math.max(end, recordingEnd(song, time, clip)) : Infinity
    return { ...clip, duration: Math.min(next, last, Math.max(clip.start + least, place(end + by))) - clip.start }
  }
  const before = Math.max(clip.recording ? clip.start - clip.sourceIn : 0, 0, ...others.filter((one) => one.start < clip.start).map((one) => one.start + one.duration))
  const start = Math.max(before, Math.min(end - least, place(clip.start + by)))
  if (clip.recording) return { ...clip, start, duration: end - start, sourceIn: clip.sourceIn + start - clip.start }
  const length = patternOf(song, clip.pattern)?.duration ?? 1
  // What is heard stays where it is: the pattern is entered earlier or later.
  const sourceIn = (((clip.sourceIn + start - clip.start) % length) + length) % length
  return { ...clip, start, duration: end - start, sourceIn }
}

/** The fades of a clip that is made shorter than they are. Those that were longer before go on in the next clip, and stay. */
const fadesOf = (clip: Clip, duration: number) => {
  const fades = clip.fadeIn + clip.fadeOut
  return fades > duration && fades <= clip.duration ? { fadeIn: Math.min(clip.fadeIn, duration), fadeOut: Math.max(0, Math.min(clip.fadeOut, duration - clip.fadeIn)) } : {}
}

/** What the drag shows with the pointer at `now`. */
export function previewOf(drag: Drag, now: Place, frame: Frame, song: Song, time: SongTime, grid: number): Preview {
  switch (drag.kind) {
    case 'move': {
      const { by, rows } = moved(drag, now, frame, song, time, grid)
      const all = rowsOf(song)
      const own = new Set(now.copy ? [] : drag.clips.map(({ clip }) => clip.id))
      let blocked = false
      const clips = new Map(
        drag.clips.map(({ clip, track }) => {
          const target = all[all.findIndex((one) => one.id === track.id) + rows] ?? track
          const start = clip.start + by
          blocked ||= covered(target, start, start + clip.duration, own)
          return [clip.id, { clip: { ...clip, start }, track: target.id }] as const
        }),
      )
      return { clips, copies: now.copy, blocked }
    }
    case 'length':
      return { clips: new Map([[drag.clip.id, { clip: lengthened(drag, now, frame, song, time, grid), track: drag.track.id }]]) }
    case 'section': {
      const { section, edge } = drag
      const end = section.start + section.duration
      const near = (beat: number) => {
        const bar = time.barStart(Math.max(0, beat))
        return beat - bar > time.barAt(bar) / 2 ? bar + time.barAt(bar) : bar
      }
      const beat = near((edge === 'end' ? end : section.start) + now.beat - drag.from.beat)
      const others = song.sections.filter((one) => one.id !== section.id)
      if (edge === 'end') {
        const next = Math.min(...others.filter((one) => one.start >= end).map((one) => one.start))
        const stop = Math.min(next, Math.max(section.start + time.barAt(section.start), beat))
        return { section: { id: section.id, start: section.start, duration: stop - section.start } }
      }
      const before = Math.max(0, ...others.filter((one) => one.start < section.start).map((one) => one.start + one.duration))
      const start = Math.max(before, Math.min(time.barStart(end - 1), beat))
      return { section: { id: section.id, start, duration: end - start } }
    }
    case 'newSection': {
      const place = bars(song, time, null, drag.from.beat, now.beat)
      return place ? { section: { id: null, ...place } } : {}
    }
    case 'loop':
      return { loop: stretch(frame, time, grid, drag.from.beat, now.beat) }
    case 'marquee':
      return { marquee: { x: Math.min(drag.from.x, now.x), y: Math.min(drag.from.y, now.y), width: Math.abs(now.x - drag.from.x), height: Math.abs(now.y - drag.from.y) } }
  }
}

/** The clips between two places. */
export function between(song: Song, a: Place, b: Place): string[] {
  const [first, last] = [Math.min(a.row, b.row), Math.max(a.row, b.row)]
  const [from, to] = [Math.min(a.beat, b.beat), Math.max(a.beat, b.beat)]
  return rowsOf(song)
    .slice(Math.max(0, first), last + 1)
    .flatMap((track) => track.clips.filter((clip) => clip.start < to && clip.start + clip.duration > from).map((clip) => clip.id))
}

/** Does what the preview shows. Whether the song is changed by it. */
export async function finish(music: Music, drag: Drag, preview: Preview): Promise<boolean> {
  const { song, time, run, steps, view, player } = music
  if (drag.kind === 'loop' && preview.loop) player.setLoop(preview.loop)
  if (drag.kind === 'section' && preview.section) {
    const { start, duration } = preview.section
    if (start === drag.section.start && duration === drag.section.duration) return false
    return (await run('section.set', { id: drag.section.id, start, duration })) !== null
  }
  if (preview.blocked || !preview.clips) return false
  if (drag.kind === 'length') {
    const next = preview.clips.get(drag.clip.id)?.clip
    if (!next || (next.start === drag.clip.start && next.duration === drag.clip.duration)) return false
    const { start, duration, sourceIn } = next
    return (await run('clip.set', { id: drag.clip.id, start, duration, sourceIn, ...fadesOf(drag.clip, duration) })) !== null
  }
  if (drag.kind !== 'move') return false
  const rowOf = (id: string) => rowsOf(song).findIndex((track) => track.id === id)
  const all = drag.clips.map(({ clip, track }) => ({ clip, track, to: preview.clips?.get(clip.id) }))
  if (preview.copies) {
    const made = await eachClip(music, all.flatMap(({ clip, to }) => (to ? [{ command: 'clip.add', params: { track: to.track, ...playedBy(clip), start: to.clip.start, ...lookAt(time, clip, to.clip.start, insideOf(time, clip)) } }] : [])))
    if (made) view.set({ clips: made.map((answer) => String(answer.id)) })
    return made !== null
  }
  const first = all[0]
  if (!first?.to) return false
  const startBy = first.to.clip.start - first.clip.start
  const rows = rowOf(first.to.track) - rowOf(first.track.id)
  if (!startBy && !rows) return false
  if (!rows) return (await run('clip.move', { ids: all.map(({ clip }) => clip.id), startBy })) !== null
  // Track by track, the one that is furthest on the way first, so none lands on clips that go too.
  const from = [...new Set(all.map(({ track }) => track.id))].sort((a, b) => (rowOf(b) - rowOf(a)) * Math.sign(rows))
  const moves = from.map((id): Step => {
    const these = all.filter(({ track }) => track.id === id)
    return { command: 'clip.move', params: { ids: these.map(({ clip }) => clip.id), ...(startBy ? { startBy } : {}), track: these[0]?.to?.track } }
  })
  if (rows) view.set({ track: first.to.track })
  return (await steps(moves)) !== null
}

/** Opens the editor of what a track plays: the steps for drums, the sound of an audio track, else the piano roll. */
export const openNotes = ({ sounds, view }: Music, track: Track) =>
  view.set({ panel: track.kind === 'audio' ? 'sound' : isDrums(instrumentOf(sounds, track.instrument?.kind)) ? 'steps' : 'notes', open: true })

/** A new pattern on a track, from the bar at `beat`: four bars, or what is free; a drum's repeats every bar. */
export async function addPattern(music: Music, track: Track, beat: number): Promise<void> {
  const { song, time, sounds, steps, view } = music
  const start = time.barStart(beat)
  const bar = time.barAt(start)
  const next = Math.min(...track.clips.filter((clip) => clip.start >= start).map((clip) => clip.start))
  const before = Math.max(start, ...track.clips.filter((clip) => clip.start < start).map((clip) => clip.start + clip.duration))
  const duration = Math.min(4 * bar, next - before)
  if (duration <= 0) return
  const drums = isDrums(instrumentOf(sounds, track.instrument?.kind))
  let name = track.name
  for (let count = 2; song.patterns.some((pattern) => pattern.name === name); count += 1) name = `${track.name} ${count}`
  const made = await steps([
    { command: 'pattern.add', params: { name, duration: drums ? Math.min(bar, duration) : duration } },
    { command: 'clip.add', params: { track: track.id, pattern: '$0', start: before, duration } },
  ])
  const [pattern, clip] = made ?? []
  if (pattern && clip) view.set({ pattern: String(pattern.id), clip: String(clip.id), clips: [String(clip.id)], notes: [], track: track.id, section: null, panel: drums ? 'steps' : 'notes', open: true })
}
