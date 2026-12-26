/** Where things are in the arrangement: beats across, tracks down. All in CSS pixels of its canvas. */
import { QUARTER, type Clip, type Section, type Song, type Track } from '../song/model'

/** The bars and the sections, over the tracks. */
export const RULER = 24
export const SECTIONS = 22
export const HEAD = RULER + SECTIONS
/** How high a track is. */
export const ROW = 52
/** Zoom 1 shows a quarter note this wide. */
export const PX = 16
export const LEAST_ZOOM = 0.02
export const MOST_ZOOM = 12
/** This near its edge a clip or section is made longer or shorter. */
const EDGE = 7

export type Frame = {
  zoom: number
  /** What is at the left edge, in beats, and how far the tracks are scrolled up, in pixels. */
  from: number
  top: number
  width: number
  height: number
}

export const xOf = (frame: Frame, beat: number) => ((beat - frame.from) * PX * frame.zoom) / QUARTER
export const beatOf = (frame: Frame, x: number) => frame.from + (x * QUARTER) / (PX * frame.zoom)
export const wideAs = (frame: Frame, beats: number) => (beats * PX * frame.zoom) / QUARTER
export const rowTop = (frame: Frame, row: number) => HEAD + row * ROW - frame.top
export const rowAt = (frame: Frame, y: number) => Math.floor((y - HEAD + frame.top) / ROW)
/** The last beat in sight. */
export const lastOf = (frame: Frame) => beatOf(frame, frame.width)

/** The tracks as rows: what a person made, then the master, whose automation is a track's too. */
export const rowsOf = (song: Song): readonly Track[] => song.tracks

export type Edge = 'start' | 'end' | null
export type Hit =
  | { on: 'ruler' }
  | { on: 'section'; section: Section; edge: Edge }
  | { on: 'sections' }
  | { on: 'clip'; track: Track; clip: Clip; edge: Edge }
  | { on: 'track'; track: Track }
  | { on: 'none' }

function edgeAt(frame: Frame, x: number, start: number, duration: number): Edge {
  const [left, right] = [xOf(frame, start), xOf(frame, start + duration)]
  // A narrow one keeps a middle to be moved by.
  const near = Math.min(EDGE, (right - left) / 4)
  return x >= right - near ? 'end' : x <= left + near ? 'start' : null
}

export function hit(frame: Frame, song: Song, x: number, y: number): Hit {
  const beat = beatOf(frame, x)
  const holds = (one: { start: number; duration: number }) => beat >= one.start && beat < one.start + one.duration
  if (y < RULER) return { on: 'ruler' }
  if (y < HEAD) {
    const section = song.sections.find(holds)
    return section ? { on: 'section', section, edge: edgeAt(frame, x, section.start, section.duration) } : { on: 'sections' }
  }
  const track = rowsOf(song)[rowAt(frame, y)]
  if (!track) return { on: 'none' }
  const clip = track.clips.find(holds)
  return clip ? { on: 'clip', track, clip, edge: edgeAt(frame, x, clip.start, clip.duration) } : { on: 'track', track }
}

/** The frame with `beat` staying at `x` while the zoom changes. */
export function zoomed(frame: Frame, zoom: number, x: number): Frame {
  const next = Math.min(MOST_ZOOM, Math.max(LEAST_ZOOM, zoom))
  const beat = beatOf(frame, x)
  return { ...frame, zoom: next, from: Math.max(0, beat - (x * QUARTER) / (PX * next)) }
}

/** The whole song in sight, eight bars at least, with a little room after it. */
export function fitted(frame: Frame, song: Song): Frame {
  const quarters = Math.max(36, (song.end * 1.04) / QUARTER)
  return { ...frame, from: 0, top: 0, zoom: Math.min(MOST_ZOOM, Math.max(LEAST_ZOOM, frame.width / (quarters * PX))) }
}

/** How far the tracks can be scrolled. */
export const deepest = (frame: Frame, song: Song) => Math.max(0, rowsOf(song).length * ROW + 40 - (frame.height - HEAD))
