/**
 * The music's time: beats as seconds and back, and beats as bars. The engine works out what is heard
 * when (`playPlan`); this is for what the editor draws and says.
 */
import { QUARTER, type Meter, type Song } from './model'

type Step = { beat: number; seconds: number; /** Seconds in a beat unit. */ rate: number }

/** Where a beat is in its bar, as people count: bar 1, beat 1, and the units after that beat. */
export type Position = { bar: number; beat: number; rest: number }
/** A line of the grid: the start of a bar, of a beat in it, or of a smaller part. */
export type Line = { at: number; kind: 'bar' | 'beat' | 'part'; bar: number; beat: number }

/** The furthest a song goes, in beat units: 65536 quarter notes. */
export const FURTHEST = 65_536 * QUARTER

/** The last of `all`, which are in order, that has begun; the first when none has. A long ramp has many steps. */
function begun<T>(all: readonly T[], has: (one: T) => boolean): T {
  let [at, after] = [0, all.length]
  while (after - at > 1) {
    const middle = (at + after) >> 1
    if (has(all[middle]!)) at = middle
    else after = middle
  }
  return all[at]!
}

const barOf = (meter: Meter) => (meter.numerator * 4 * QUARTER) / meter.denominator
const beatOf = (meter: Meter) => (4 * QUARTER) / meter.denominator

export class SongTime {
  private readonly steps: readonly Step[]
  /** The meters, each with the number of its first bar. */
  private readonly meters: readonly (Meter & { bar: number })[]

  /** `tempos` are the engine's `songTempos`: from which beat on, in thousandths of a beat a minute. */
  constructor(tempos: readonly (readonly [number, number])[], meters: readonly Meter[]) {
    const steps: Step[] = []
    for (const [beat, thousandths] of tempos.length ? tempos : [[0, 120_000] as const]) {
      const before = steps.at(-1)
      steps.push({ beat, seconds: before ? before.seconds + (beat - before.beat) * before.rate : 0, rate: 60_000 / (thousandths * QUARTER) })
    }
    this.steps = steps
    let bar = 1
    const all = meters.length ? meters : [{ start: 0, numerator: 4, denominator: 4 }]
    this.meters = all.map((meter, at) => {
      const before = all[at - 1]
      if (before) bar += Math.round((meter.start - before.start) / barOf(before))
      return { ...meter, bar }
    })
  }

  seconds(beat: number): number {
    const step = begun(this.steps, (one) => one.beat <= beat)
    return step.seconds + (beat - step.beat) * step.rate
  }

  beat(seconds: number): number {
    const step = begun(this.steps, (one) => one.seconds <= seconds)
    return step.beat + (seconds - step.seconds) / step.rate
  }

  meterAt(beat: number): Meter & { bar: number } {
    return begun(this.meters, (meter) => meter.start <= beat)
  }

  /** How long the bar at `beat` is. */
  barAt = (beat: number) => barOf(this.meterAt(beat))
  /** How long one counted beat at `beat` is. */
  beatAt = (beat: number) => beatOf(this.meterAt(beat))

  position(beat: number): Position {
    const meter = this.meterAt(beat)
    const into = Math.max(0, beat - meter.start)
    const bars = Math.floor(into / barOf(meter))
    const inBar = into - bars * barOf(meter)
    const beats = Math.floor(inBar / beatOf(meter))
    return { bar: meter.bar + bars, beat: beats + 1, rest: inBar - beats * beatOf(meter) }
  }

  /** The start of the bar `beat` is in. */
  barStart(beat: number): number {
    const meter = this.meterAt(beat)
    return meter.start + Math.floor((beat - meter.start) / barOf(meter)) * barOf(meter)
  }

  /** Where the bar with this number starts: the first one's start before it, and the last one's a song can have after it. */
  startOf(bar: number): number {
    const meter = begun(this.meters, (one) => one.bar <= bar)
    const last = Math.floor((FURTHEST - meter.start) / barOf(meter))
    return meter.start + Math.max(0, Math.min(Math.round(bar) - meter.bar, last)) * barOf(meter)
  }

  /**
   * The lines from `from` to before `to`, `part` units apart at the closest: bars always, beats and
   * parts of beats while they are not closer than that. Bars are left out by twos, fours and so on.
   */
  lines(from: number, to: number, part: number): Line[] {
    const out: Line[] = []
    for (const [at, meter] of this.meters.entries()) {
      const end = Math.min(to, this.meters[at + 1]?.start ?? to)
      const bar = barOf(meter)
      const beat = beatOf(meter)
      let every = 1
      while (every * bar < part) every *= 2
      const inBeat = part <= beat / 2 ? Math.max(1, Math.floor(beat / part)) : 1
      const step = every > 1 || beat < part ? 0 : beat / inBeat
      const first = Math.max(0, Math.floor((Math.max(from, meter.start) - meter.start) / bar))
      for (let count = first - (first % every); meter.start + count * bar < end; count += every) {
        const start = meter.start + count * bar
        if (start >= from) out.push({ at: start, kind: 'bar', bar: meter.bar + count, beat: 1 })
        if (!step) continue
        const parts = Math.round(bar / step)
        for (let one = 1; one < parts; one += 1) {
          const place = start + one * step
          if (place >= from && place < end) out.push({ at: place, kind: one % inBeat ? 'part' : 'beat', bar: meter.bar + count, beat: Math.floor(one / inBeat) + 1 })
        }
      }
    }
    return out
  }

  /** `3.2` for the second beat of the third bar, and for all of that beat. */
  label(beat: number): string {
    const { bar, beat: count } = this.position(beat)
    return `${bar}.${count}`
  }

  /** The same for a place that is told from others in its beat: `3.2 + 0.25`, a quarter of a beat after it. */
  place(beat: number): string {
    const { rest } = this.position(beat)
    const part = Math.min(0.999, Math.round((rest / this.beatAt(beat)) * 1000) / 1000)
    return part ? `${this.label(beat)} + ${part}` : this.label(beat)
  }
}

/** The time of `song` until the engine has answered its tempos: ramps as their first tempo. */
export const roughTime = (song: Song) => new SongTime(song.tempos.map((tempo) => [tempo.start, tempo.bpm * 1000] as const), song.meters)

/** `beat` on the nearest line of `grid`, counted from the start of its bar; where it is with no grid. */
export function snapped(time: SongTime, beat: number, grid: number): number {
  if (grid <= 0) return Math.max(0, Math.round(beat))
  const bar = time.barStart(Math.max(0, beat))
  const next = bar + time.barAt(bar)
  return Math.max(0, Math.min(next, bar + Math.round((beat - bar) / grid) * grid))
}
