/** What gestures make of an automation's keys. The keys stay in the order of their times, so a key keeps its index while it moves. */
import type { Key } from '../song/model'
import { FURTHEST, type SongTime } from '../song/time'
import type { Target } from './targets'

type Keys = readonly Key[]

/** Puts a key at `time`, in place of the one there; its index. */
export function withKey(keys: Keys, time: number, value: number, stepped: boolean): { keys: Keys; index: number } {
  const there = keys.findIndex((key) => key.time >= time)
  const index = there < 0 ? keys.length : there
  const held = keys[index]?.time === time ? keys[index] : undefined
  // A key goes on as the one before it does; a choice does not slide from one to the next.
  const easing = held ? held.easing : stepped ? 'hold' : keys[index - 1]?.easing
  const key: Key = { time, value, ...(easing === undefined ? {} : { easing }) }
  return { keys: [...keys.slice(0, index), key, ...keys.slice(index + (held ? 1 : 0))], index }
}

export const withoutKeys = (keys: Keys, chosen: ReadonlySet<number>): Keys => keys.filter((_, index) => !chosen.has(index))

/** `by` as far as the chosen keys can move together: not past a key beside them, nor before the song. */
function room(keys: Keys, chosen: ReadonlySet<number>, by: number): number {
  let [least, most] = [-Infinity, Infinity]
  for (const index of chosen) {
    const key = keys[index]
    if (!key) continue
    const before = index === 0 ? -1 : chosen.has(index - 1) ? -Infinity : keys[index - 1]!.time
    const after = index === keys.length - 1 || chosen.has(index + 1) ? Infinity : keys[index + 1]!.time
    least = Math.max(least, before + 1 - key.time)
    most = Math.min(most, after - 1 - key.time)
  }
  return Math.min(most, Math.max(least, by))
}

/** Moves the chosen keys by a time and by a share of the lane's height; the same list when nothing moves. */
export function moved(keys: Keys, chosen: ReadonlySet<number>, by: number, up: number, target: Target): Keys {
  const along = Math.round(room(keys, chosen, by))
  const next = keys.map((key, index) => {
    if (!chosen.has(index)) return key
    const value = up ? target.travel.value(Math.min(1, Math.max(0, target.travel.place(key.value) + up))) : key.value
    return { ...key, time: key.time + along, value }
  })
  return orSame(keys, next)
}

/** The place in the bar with this number that `at` is at in its own bar; `null` when there is no such bar. */
export function inBar(time: SongTime, at: number, bar: number): number | null {
  const start = time.startOf(bar)
  return time.position(start).bar === bar ? start + at - time.barStart(at) : null
}

/** Moves the chosen keys so that the one at `from` comes to `to`; `null` when that is no place in a song. */
export function placed(keys: Keys, chosen: ReadonlySet<number>, from: number, to: number | null, target: Target): Keys | null {
  return to === null || Math.round(to) > FURTHEST ? null : moved(keys, chosen, Math.round(to) - from, 0, target)
}

/** `keys` itself when `next` says the same, so that nothing is asked of the engine. */
const orSame = (keys: Keys, next: Keys): Keys => (next.every((key, index) => key.time === keys[index]!.time && key.value === keys[index]!.value && key.easing === keys[index]!.easing) ? keys : next)

/** Moves the chosen keys' values by `by`, for the arrow keys and the value field. */
export function raised(keys: Keys, chosen: ReadonlySet<number>, by: number, target: Target): Keys {
  return changed(keys, chosen, (key) => ({ ...key, value: target.tidy(key.value + by) }))
}

export const changed = (keys: Keys, chosen: ReadonlySet<number>, change: (key: Key) => Key): Keys =>
  orSame(
    keys,
    keys.map((key, index) => (chosen.has(index) ? change(key) : key)),
  )
