/** An automation between its keys, as the engine plays it (`value_at` in the model's timeline.rs). */
import type { Key } from '../song/model'

export type Bezier = readonly [number, number, number, number]
/** A straight line, no change until the next key, or a CSS cubic bezier. */
export type Easing = 'line' | 'hold' | Bezier

export function easingOf(key: Key): Easing {
  const { easing } = key
  if (easing === 'hold') return 'hold'
  if (Array.isArray(easing) && easing.length === 4 && easing.every((part) => typeof part === 'number')) return easing as unknown as Bezier
  return 'line'
}

export const EASINGS = ['line', 'hold', 'in', 'out', 'inOut'] as const
export type EasingName = (typeof EASINGS)[number]
const CURVES: Readonly<Record<'in' | 'out' | 'inOut', Bezier>> = { in: [0.42, 0, 1, 1], out: [0, 0, 0.58, 1], inOut: [0.42, 0, 0.58, 1] }

/** The easing's name; `null` for a curve of another shape. */
export function easingName(key: Key): EasingName | null {
  const easing = easingOf(key)
  if (typeof easing === 'string') return easing
  return (['in', 'out', 'inOut'] as const).find((name) => CURVES[name].every((part, at) => part === easing[at])) ?? null
}

/** `key` with another easing after it. */
export function eased({ time, value }: Key, name: EasingName): Key {
  if (name === 'line') return { time, value }
  return { time, value, easing: name === 'hold' ? 'hold' : CURVES[name] }
}

/** How far a cubic bezier has come at `x`. */
export function bezier([x1, y1, x2, y2]: Bezier, x: number): number {
  const at = (a: number, b: number, t: number) => 3 * (1 - t) * (1 - t) * t * a + 3 * (1 - t) * t * t * b + t * t * t
  let low = 0
  let high = 1
  for (let step = 0; step < 24; step += 1) {
    const middle = (low + high) / 2
    if (at(x1, x2, middle) < x) low = middle
    else high = middle
  }
  return at(y1, y2, (low + high) / 2)
}

/** The value `share` of the way from `key` to `next`. */
function between(key: Key, next: Key, share: number): number {
  const easing = easingOf(key)
  if (easing === 'hold') return key.value
  return key.value + (next.value - key.value) * (easing === 'line' ? share : bezier(easing, share))
}

export function valueAt(keys: readonly Key[], time: number): number {
  const after = keys.findIndex((key) => key.time > time)
  if (after === 0) return keys[0]!.value
  const key = keys.at(after < 0 ? -1 : after - 1)
  const next = after < 0 ? undefined : keys[after]
  if (!key) return 0
  return next ? between(key, next, (time - key.time) / (next.time - key.time)) : key.value
}

/** Pixels between the points a bent stretch is drawn with. */
const EVERY = 4

/** The curve over `width` pixels as an SVG path; `x` places a time, `y` a value. */
export function curvePath(keys: readonly Key[], x: (time: number) => number, y: (value: number) => number, width: number): string {
  const first = keys[0]
  if (!first) return ''
  const at = (px: number, value: number) => `${px.toFixed(1)} ${y(value).toFixed(1)}`
  const out = [`M${at(Math.min(0, x(first.time)), first.value)}`, `L${at(x(first.time), first.value)}`]
  for (const [index, key] of keys.entries()) {
    const next = keys[index + 1]
    const from = x(key.time)
    if (!next) {
      out.push(`L${at(Math.max(width, from), key.value)}`)
      break
    }
    const to = x(next.time)
    // What is out of sight is only passed through.
    if (to >= 0 && from <= width) {
      if (easingOf(key) === 'hold') out.push(`L${at(to, key.value)}`)
      else {
        const points = Math.max(1, Math.min(2000, Math.ceil((to - from) / EVERY)))
        for (let point = 1; point < points; point += 1) out.push(`L${at(from + ((to - from) * point) / points, between(key, next, point / points))}`)
      }
    }
    out.push(`L${at(to, next.value)}`)
  }
  return out.join('')
}
