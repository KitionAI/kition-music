/**
 * The measures of the note editors: where a note is on the screen, what is under the pointer, and how
 * far a drag may go. Nothing here knows the page or the engine.
 */
import type { Note } from '../song/notes'
import { snapped, type SongTime } from '../song/time'

export const PITCHES = 128
/** Pixels in a beat unit, and the height of a pitch's row. */
export type Lanes = { scale: number; row: number }
export type Values = Omit<Note, 'id'>
export type Box = { left: number; top: number; right: number; bottom: number }
/** What a gesture shows before it is done: the values that notes would get, by id, notes that would be new, and those that would go. */
export type Preview = { changed?: ReadonlyMap<string, Partial<Values>>; added?: readonly Values[]; gone?: ReadonlySet<string> }
/** A note as a gesture shows it; the same object while that has nothing to do with it. */
export const withValues = (note: Note, values: Partial<Values> | undefined): Note => (values ? { ...note, ...values } : note)

/** A note is drawn, and hit, at least this wide. */
export const LEAST_WIDTH = 5
/** The part of a note's right end that resizes it. */
const END = 7
/** Lines of the grid are not closer than this. */
const APART = 7
/** How near the pointer finds a bar of the velocity lane. */
const NEAR = 8
/** The room over the highest velocity, for its knob. */
export const VELOCITY_TOP = 8
export const LEAST_VELOCITY = 0.01

export const within = (value: number, least: number, most: number) => Math.min(most, Math.max(least, value))
export const pitchAt = (y: number, row: number) => within(PITCHES - 1 - Math.floor(y / row), 0, PITCHES - 1)
export const topOf = (pitch: number, row: number) => (PITCHES - 1 - pitch) * row
export const widthOf = (note: Values, scale: number) => Math.max(LEAST_WIDTH, note.duration * scale)

/** The note under the pointer, the one drawn on top of others, and whether its right end is. */
export function noteAt<N extends Values>(notes: readonly N[], { scale, row }: Lanes, x: number, y: number): { note: N; end: boolean } | null {
  const pitch = pitchAt(y, row)
  let note: N | null = null
  for (const one of notes) if (one.pitch === pitch && x >= one.start * scale && x <= one.start * scale + widthOf(one, scale)) note = one
  if (!note) return null
  const width = widthOf(note, scale)
  return { note, end: x > note.start * scale + width - Math.min(END, width / 3) }
}

export const boxOf = (from: { x: number; y: number }, to: { x: number; y: number }): Box => ({
  left: Math.min(from.x, to.x),
  top: Math.min(from.y, to.y),
  right: Math.max(from.x, to.x),
  bottom: Math.max(from.y, to.y),
})

export function notesIn(notes: readonly Note[], { scale, row }: Lanes, box: Box): string[] {
  return notes
    .filter((note) => {
      const [left, top] = [note.start * scale, topOf(note.pitch, row)]
      return left < box.right && left + widthOf(note, scale) > box.left && top < box.bottom && top + row > box.top
    })
    .map((note) => note.id)
}

/** The first and last start and the lowest and highest pitch of notes. */
export function spanOf(notes: readonly Values[]): { first: number; last: number; low: number; high: number } {
  let [first, last, low, high] = [Infinity, 0, PITCHES - 1, 0]
  for (const { start, pitch } of notes) {
    first = Math.min(first, start)
    last = Math.max(last, start)
    low = Math.min(low, pitch)
    high = Math.max(high, pitch)
  }
  return { first: notes.length ? first : 0, last, low, high }
}

/** The start of the cell of the grid that `beat` is in. */
export function cellAt(time: SongTime, beat: number, grid: number): number {
  const at = Math.max(0, beat)
  if (grid <= 0) return Math.round(at)
  const bar = time.barStart(at)
  return bar + Math.floor((at - bar) / grid) * grid
}

/** Where `from` goes when it is dragged by `beats`: to a line of the grid, or nowhere while that is less than half a step. */
function dragged(time: SongTime, from: number, beats: number, grid: number): number {
  if (grid <= 0) return Math.round(from + beats)
  return Math.round(beats / grid) ? snapped(time, from + beats, grid) : from
}

/**
 * How far notes go that are dragged by `beats` and `rows`: the one held lands on the grid, the others
 * keep their distance to it, and all stay in the pattern and in the range of pitches.
 */
export function moveBy(held: readonly Note[], grabbed: Note, beats: number, rows: number, time: SongTime, grid: number, duration: number): { startBy: number; pitchBy: number } {
  const { first, last, low, high } = spanOf(held)
  const step = Math.max(1, grid)
  let startBy = dragged(time, grabbed.start, beats, grid) - grabbed.start
  const over = last + startBy - (duration - 1)
  if (startBy > 0 && over > 0) startBy = Math.max(0, startBy - Math.ceil(over / step) * step)
  const under = -(first + startBy)
  if (startBy < 0 && under > 0) startBy = Math.min(0, startBy + Math.ceil(under / step) * step)
  return { startBy, pitchBy: within(rows, -low, PITCHES - 1 - high) }
}

/** How much longer notes get whose right end is dragged by `beats`; the one held ends on the grid, in the pattern. */
export function growBy(grabbed: Note, beats: number, time: SongTime, grid: number, duration: number): number {
  const end = grabbed.start + grabbed.duration
  return Math.min(dragged(time, end, beats, grid), Math.max(duration, end)) - end
}

/** How long a note is that is made longer by `by`: not shorter than a step of the grid (or than it was). */
export const grown = ({ duration }: Values, by: number, grid: number): number => Math.max(Math.min(duration, Math.max(1, grid)), duration + by)

/** How close the grid's lines may be at this scale: the grid, else beats, else bars. */
export function partOf(grid: number, beat: number, scale: number): number {
  if (grid > 0 && grid < beat && grid * scale >= APART) return grid
  return Math.max(beat, APART / scale)
}

export const velocityAt = (y: number, height: number) => within(Math.round((1 - (y - VELOCITY_TOP) / (height - VELOCITY_TOP)) * 100) / 100, LEAST_VELOCITY, 1)
export const velocityTop = (velocity: number, height: number) => VELOCITY_TOP + (1 - velocity) * (height - VELOCITY_TOP)

/** Of notes that start together, only the selected ones when some are: so one note of a chord can be reached. */
function ofChords(notes: readonly Note[], selected: ReadonlySet<string>): Note[] {
  const chosen = new Set(notes.filter((note) => selected.has(note.id)).map((note) => note.start))
  return notes.filter((note) => !chosen.has(note.start) || selected.has(note.id))
}

/** The notes whose velocity bars are at `x`: those that start at the nearest place. */
export function barsAt(notes: readonly Note[], selected: ReadonlySet<string>, scale: number, x: number): Note[] {
  let start = -1
  let nearest = NEAR
  for (const note of notes) {
    const distance = Math.abs(note.start * scale - x)
    if (distance > nearest) continue
    nearest = distance
    start = note.start
  }
  return ofChords(notes.filter((note) => note.start === start), selected)
}

/** The notes whose bars the pointer passed on its way from `from` to `to`, each with where along it (0 to 1). */
export function barsPassed(notes: readonly Note[], selected: ReadonlySet<string>, scale: number, from: number, to: number): { note: Note; along: number }[] {
  const [left, right] = [Math.min(from, to), Math.max(from, to)]
  const passed = notes.filter((note) => note.start * scale >= left && note.start * scale <= right)
  return ofChords(passed, selected).map((note) => ({ note, along: from === to ? 1 : (note.start * scale - from) / (to - from) }))
}

/** The note after or before `id` in time, or the nearest one higher or lower; without one, the first. */
export function neighbour(notes: readonly Note[], id: string | null, along: number, up: number): Note | null {
  const at = notes.findIndex((note) => note.id === id)
  const from = notes[at]
  if (!from) return notes[0] ?? null
  if (along) return notes[at + along] ?? null
  let found: Note | null = null
  const far = (note: Note) => Math.abs(note.start - from.start) * PITCHES + Math.abs(note.pitch - from.pitch)
  for (const note of notes) if ((note.pitch - from.pitch) * up > 0 && (!found || far(note) < far(found))) found = note
  return found
}
