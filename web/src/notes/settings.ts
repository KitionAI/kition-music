/** How the piano roll is set: kept while the editor is open, whichever editor shows. */
import { QUARTER } from '../song/model'
import { createStore } from '../view/store'
import { within } from './lanes'

export type Tool = 'select' | 'pencil'

export const roll = createStore<{
  tool: Tool
  /** The length of the note drawn or resized last; 0 for a step of the grid. */
  length: number
  /** Pixels in a beat unit; `null` for the whole pattern in the room there is. */
  scale: number | null
  /** A pitch's height; `null` for the usual one. */
  row: number | null
}>({ tool: 'select', length: 0, scale: null, row: null })

/** What is drawn now, from which a zoom goes on. */
export const drawn = { scale: 1, row: 1 }

export const VELOCITY = 0.8
const [NARROWEST, WIDEST] = [6 / QUARTER, 960 / QUARTER]
const [LOWEST, HIGHEST] = [8, 30]
export const ROW = 14

export const scaleWithin = (scale: number) => within(scale, NARROWEST, WIDEST)
export const rowWithin = (row: number) => within(Math.round(row), LOWEST, HIGHEST)
/** The scale at which `length` fits `room`, with beats neither too close nor far apart. */
export const fitting = (room: number, length: number) => within(room / length, 26 / QUARTER, 240 / QUARTER)
