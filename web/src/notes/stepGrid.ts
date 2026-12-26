/** The measures of the step grid: its columns, its rows, and which notes are steps. */
import type { Note } from '../song/notes'
import type { SongTime } from '../song/time'
import { LEAST_VELOCITY, PITCHES, spanOf, within } from './lanes'
import type { Shown } from './shown'

/** A step: where it starts, and how it lies in its bar and beat. */
export type Column = { start: number; length: number; /** The bar it opens, else 0. */ bar: number; opensBeat: boolean; /** Every other beat is shaded. */ shaded: boolean }

/** The steps of a pattern, counted again from each bar. */
export function columnsOf(time: SongTime, duration: number, step: number): Column[] {
  const out: Column[] = []
  const [bar, beat] = [time.barAt(0), time.beatAt(0)]
  for (let from = 0, number = 1; from < duration; from += bar, number += 1) {
    const end = Math.min(from + bar, duration)
    for (let start = from; start < end; start += step) {
      const into = start - from
      out.push({ start, length: Math.min(step, end - start), bar: into ? 0 : number, opensBeat: into % beat === 0, shaded: Math.floor(into / beat) % 2 === 1 })
    }
  }
  return out
}

/** The pitches with a row, the highest first: the kit's drums, or the pattern's own pitches with the key's around them. */
export function pitchesOf({ drums, key, lowest, highest }: Shown, notes: readonly Note[]): number[] {
  const used = new Set(notes.map((note) => note.pitch))
  let shows = (pitch: number) => drums?.has(pitch) ?? false
  if (!drums) {
    const { low, high } = spanOf(notes)
    const middle = within(60, lowest, Math.max(lowest, highest - 12))
    const [from, to] = notes.length ? [low - 3, high + 3] : [middle, middle + 12]
    shows = (pitch) => pitch >= from && pitch <= to && (key?.has(pitch) ?? true)
  }
  return Array.from({ length: PITCHES }, (_, at) => PITCHES - 1 - at).filter((pitch) => used.has(pitch) || shows(pitch))
}

export const cellKey = (pitch: number, start: number) => `${pitch}:${start}`

/** The notes that are steps, by cell, and those that start between two steps. */
export function stepsOf(notes: readonly Note[], columns: readonly Column[]): { on: ReadonlyMap<string, readonly Note[]>; between: readonly Note[] } {
  const starts = new Set(columns.map((column) => column.start))
  const on = new Map<string, Note[]>()
  const between: Note[] = []
  for (const note of notes) {
    const key = cellKey(note.pitch, note.start)
    if (!starts.has(note.start)) between.push(note)
    else if (on.has(key)) on.get(key)!.push(note)
    else on.set(key, [note])
  }
  return { on, between }
}

export type Cell = { column: number; row: number }

/** The cells a pointer passed between two events, so that a quick drag leaves none out. */
export function cellsBetween(from: Cell, to: Cell): Cell[] {
  const count = Math.max(Math.abs(to.column - from.column), Math.abs(to.row - from.row), 1)
  return Array.from({ length: count }, (_, at) => {
    const along = (at + 1) / count
    return { column: Math.round(from.column + (to.column - from.column) * along), row: Math.round(from.row + (to.row - from.row) * along) }
  })
}

/** How many pixels of a drag are the whole range of velocities. */
const RANGE = 120
export const louder = (velocity: number, pixels: number) => within(Math.round((velocity + pixels / RANGE) * 100) / 100, LEAST_VELOCITY, 1)
