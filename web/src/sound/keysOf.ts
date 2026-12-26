/** Which keys the small keyboard shows. */
import { isBlackKey } from '../song/model'

const OCTAVES = 2
const WHITES = OCTAVES * 7 + 1

export type KeyShape = { pitch: number; black: boolean; /** Its left edge and width, as shares of the keyboard. */ left: number; width: number }

/** The C the keyboard starts at: that of `octave`, moved to where the instrument plays. */
export function firstKey(octave: number, lowest = 0, highest = 127): number {
  const least = Math.floor(lowest / 12) * 12
  const most = Math.max(least, Math.ceil((highest + 1) / 12) * 12 - OCTAVES * 12)
  return Math.min(most, Math.max(least, (octave + 1) * 12))
}

export function keysFrom(first: number): readonly KeyShape[] {
  const out: KeyShape[] = []
  let whites = 0
  for (let pitch = first; pitch <= first + OCTAVES * 12; pitch += 1) {
    const black = isBlackKey(pitch)
    out.push({ pitch, black, left: (black ? whites - 0.3 : whites) / WHITES, width: (black ? 0.6 : 1) / WHITES })
    if (!black) whites += 1
  }
  return out
}
