/** The song's tempos as a list: which one holds at a place, and the list with one more, another, or without one. */
import type { Tempo } from './model'

type Tempos = readonly Tempo[]

/** The place in the list of the tempo that holds at `beat`. */
export function tempoAt(tempos: Tempos, beat: number): number {
  let at = 0
  while (at + 1 < tempos.length && tempos[at + 1]!.start <= beat) at += 1
  return at
}

/** The place in the list of the tempo that begins at `beat`; −1 when none does. */
export const tempoFrom = (tempos: Tempos, beat: number) => tempos.findIndex((tempo) => tempo.start === beat)

/** The tempo that one moves evenly to; `null` when it holds. */
export const movesTo = (tempos: Tempos, at: number): Tempo | null => (tempos[at]?.ramp ? (tempos[at + 1] ?? null) : null)

/** The last tempo has none to move to. */
const settled = (tempos: Tempos): Tempos => tempos.map((tempo, at) => (tempo.ramp && at === tempos.length - 1 ? { ...tempo, ramp: false } : tempo))

/** With a change at `beat`, which sounds as it did until it gets another tempo. */
export function withTempo(tempos: Tempos, beat: number): Tempos {
  if (tempoFrom(tempos, beat) >= 0) return tempos
  const at = tempoAt(tempos, beat)
  const [here, next] = [tempos[at]!, movesTo(tempos, at)]
  const bpm = next ? here.bpm + ((next.bpm - here.bpm) * (beat - here.start)) / (next.start - here.start) : here.bpm
  return [...tempos.slice(0, at + 1), { start: beat, bpm: Math.round(bpm * 1000) / 1000, ramp: here.ramp }, ...tempos.slice(at + 1)]
}

/** With another speed, or another way to the next, from `start` on; as it is when no tempo begins there. */
export const setTempo = (tempos: Tempos, start: number, change: Partial<Omit<Tempo, 'start'>>): Tempos =>
  settled(tempos.map((tempo) => (tempo.start === start ? { ...tempo, ...change } : tempo)))

/** Without the change at `start`. The song's first tempo stays. */
export const withoutTempo = (tempos: Tempos, start: number): Tempos => settled(tempos.filter((tempo) => tempo.start !== start || start === 0))
