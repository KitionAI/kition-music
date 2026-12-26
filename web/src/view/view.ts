/** What the editor shows and has selected: the editor's own, never in the song. */
import { QUARTER, clipOf, type Song } from '../song/model'
import type { Store } from './store'

/** The editors below the arrangement. */
export const PANELS = ['notes', 'steps', 'mixer', 'sound', 'automation'] as const
export type Panel = (typeof PANELS)[number]
/** What the keyboard acts on: where the person last pressed. */
export type Area = 'arrange' | Panel

export type View = {
  /** The track the keyboard plays and the sound panel shows. */
  track: string | null
  /** The clip through which the note editors show its pattern. */
  clip: string | null
  /** The pattern the note editors show. */
  pattern: string | null
  /** What is selected. */
  clips: readonly string[]
  notes: readonly string[]
  section: string | null
  area: Area
  panel: Panel
  /** Whether the editors below the arrangement are open. */
  open: boolean
  /** The grid edits snap to, in beat units; 0 is none. */
  grid: number
  /** Whether the arrangement keeps the playhead in sight. */
  follow: boolean
  /** Whether letter keys play notes, and from which C on. */
  typing: boolean
  octave: number
}

export const FIRST_VIEW: View = {
  track: null,
  clip: null,
  pattern: null,
  clips: [],
  notes: [],
  section: null,
  area: 'arrange',
  panel: 'notes',
  open: true,
  grid: QUARTER / 4,
  follow: true,
  typing: false,
  octave: 4,
}

/** The grids there are, by the string that names each. */
export const GRIDS = [
  { grid: 0, label: 'grid.none' },
  { grid: 4 * QUARTER, label: 'grid.whole' },
  { grid: 2 * QUARTER, label: 'grid.half' },
  { grid: QUARTER, label: 'grid.quarter' },
  { grid: QUARTER / 2, label: 'grid.eighth' },
  { grid: QUARTER / 3, label: 'grid.eighthTriplet' },
  { grid: QUARTER / 4, label: 'grid.sixteenth' },
  { grid: QUARTER / 6, label: 'grid.sixteenthTriplet' },
  { grid: QUARTER / 8, label: 'grid.thirtySecond' },
] as const

const kept = (ids: readonly string[], there: ReadonlySet<string>) => (ids.every((id) => there.has(id)) ? ids : ids.filter((id) => there.has(id)))

/** Lets go of what is no longer in the song (undone, or deleted elsewhere), and chooses a track when none is. */
export function follow(view: Store<View>, song: Song): void {
  const { track, clip, pattern, clips, section } = view.get()
  const tracks = new Set(song.tracks.map((one) => one.id))
  const all = new Set(song.tracks.flatMap((one) => one.clips.map((each) => each.id)))
  const patterns = new Set(song.patterns.map((one) => one.id))
  const first = song.tracks.find((one) => one.clips.length) ?? song.tracks[0]
  const chosen = track && tracks.has(track) ? track : (first?.id ?? null)
  // A clip shows the pattern it plays, also when that is another one now. The first look, and one whose
  // pattern is gone, shows the first clip of the chosen track.
  const held = clipOf(song, clip)?.clip ?? (pattern && patterns.has(pattern) ? null : song.tracks.find((one) => one.id === chosen)?.clips[0])
  const shown = held === null ? { pattern, clip: null } : { pattern: held?.pattern ?? null, clip: held?.id ?? null }
  view.set({ track: chosen, ...shown, clips: kept(clips, all), section: section && song.sections.some((one) => one.id === section) ? section : null })
}
