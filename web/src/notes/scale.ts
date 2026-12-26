/** The pitches of the song's key. */
import type { Song } from '../song/model'

const NATURALS: Readonly<Record<string, number>> = { c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 }
const STEPS: Readonly<Record<string, readonly number[]>> = {
  major: [0, 2, 4, 5, 7, 9, 11],
  minor: [0, 2, 3, 5, 7, 8, 10],
  harmonicMinor: [0, 2, 3, 5, 7, 8, 11],
  melodicMinor: [0, 2, 3, 5, 7, 9, 11],
  dorian: [0, 2, 3, 5, 7, 9, 10],
  phrygian: [0, 1, 3, 5, 7, 8, 10],
  lydian: [0, 2, 4, 6, 7, 9, 11],
  mixolydian: [0, 2, 4, 5, 7, 9, 10],
  locrian: [0, 1, 3, 5, 6, 8, 10],
  majorPentatonic: [0, 2, 4, 7, 9],
  minorPentatonic: [0, 3, 5, 7, 10],
  blues: [0, 3, 5, 6, 7, 10],
}

/** The key's first note (0 is C) and which of the twelve pitches are in it; `null` when the song names no key. */
export type Key = { tonic: number; has: (pitch: number) => boolean }

export function keyOf({ tonic, scale }: Pick<Song, 'tonic' | 'scale'>): Key | null {
  const natural = NATURALS[tonic?.[0] ?? '']
  const steps = STEPS[scale ?? '']
  if (!tonic || natural === undefined || !steps) return null
  const root = (natural + (tonic.endsWith('Sharp') ? 1 : tonic.endsWith('Flat') ? 11 : 0)) % 12
  const has = new Set(steps.map((step) => (root + step) % 12))
  return { tonic: root, has: (pitch) => has.has(pitch % 12) }
}
