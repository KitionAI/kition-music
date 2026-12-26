/** The travel of a level fader: most of it for the levels a mix is made at, −30 to +6 dB. */

export const QUIETEST = -96
export const LOUDEST = 15

/** How a value lies along a control, from 0 at one end to 1 at the other, and back. */
export type Travel = { place: (value: number) => number; value: (place: number) => number }

/** Levels in dB and how far up each is; straight between them. */
const POINTS: readonly (readonly [number, number])[] = [
  [QUIETEST, 0],
  [-60, 0.06],
  [-30, 0.22],
  [-18, 0.44],
  [-12, 0.56],
  [-6, 0.69],
  [0, 0.82],
  [6, 0.93],
  [LOUDEST, 1],
]

/** The lines beside a fader, and those of them with a number. */
export const LEVEL_MARKS = [6, 0, -6, -12, -18, -30, -60] as const
export const LEVEL_NUMBERS: readonly number[] = [6, 0, -12, -30, -60]

function through(from: 0 | 1, at: number): number {
  const to = from === 0 ? 1 : 0
  const first = POINTS[0]!
  const last = POINTS.at(-1)!
  if (at <= first[from]) return first[to]
  if (at >= last[from]) return last[to]
  const next = POINTS.findIndex((point) => point[from] > at)
  const [a, b] = [POINTS[next - 1]!, POINTS[next]!]
  return a[to] + ((at - a[from]) / (b[from] - a[from])) * (b[to] - a[to])
}

export const FADER: Travel = {
  place: (db) => through(0, db),
  value: (place) => Math.round(through(1, place) * 10) / 10,
}

export const PAN: Travel = {
  place: (pan) => (pan + 1) / 2,
  value: (place) => Math.round((place * 2 - 1) * 100) / 100,
}

/** At the bottom nothing is heard. */
export const levelText = (db: number) => (db <= QUIETEST ? '-∞' : String(Math.round(db * 10) / 10))

/** A level as typed; `null` when it is none. */
export function readLevel(text: string): number | null {
  const plain = text.replace(/[−–]/g, '-').replace(/db/i, '').replace(',', '.').trim()
  if (/^-(∞|inf|infinity)$/i.test(plain)) return QUIETEST
  const read = Number(plain)
  return plain && Number.isFinite(read) ? read : null
}

/** `L20`, `C` or `R35`. */
export function panText(pan: number): string {
  const share = Math.round(Math.abs(pan) * 100)
  return share === 0 ? 'C' : `${pan < 0 ? 'L' : 'R'}${share}`
}
