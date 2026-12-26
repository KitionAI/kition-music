/** What a gesture began from: it ends without an edit when somebody else changes that meanwhile. */
import { useLayoutEffect, useRef } from 'react'
import { useMusic } from '../music'
import type { Sent } from './sent'

export type Premise<T> = {
  /**
   * Holds the things of these keys as they are now; those that are held already, as they were then. `what`
   * tells of each what the gesture depends on: its place when that is moved, not its name.
   */
  hold: (keys: readonly string[], what: (thing: T) => unknown) => void
  letGo: () => void
}

/**
 * `source` is what may change: the song, or a pattern's notes. `look` finds what a key names in it as it
 * is now, `undefined` when there is none. Once something held is not as it was, or the song is another,
 * `cancel` is called: what the gesture would write was worked out from it. A change of anything else
 * leaves the gesture alone, which goes on with the things as they are then.
 */
export function usePremise<T>(source: unknown, look: (key: string) => T | undefined, cancel: () => void): Premise<T> {
  const { sent } = useMusic()
  const held = useRef(new Map<string, { was: string; what: (thing: T) => unknown; in: Sent }>())
  const print = (key: string, what: (thing: T) => unknown) => {
    const thing = look(key)
    return JSON.stringify(thing === undefined ? null : what(thing))
  }
  const latest = useRef({ print, cancel })
  latest.current = { print, cancel }
  useLayoutEffect(() => {
    const all = held.current
    if ([...all].every(([key, { was, what, in: song }]) => song === sent && latest.current.print(key, what) === was)) return
    all.clear()
    latest.current.cancel()
  }, [sent, source])
  return {
    hold: (keys, what) => {
      for (const key of keys) if (!held.current.has(key)) held.current.set(key, { was: print(key, what), what, in: sent })
    },
    letGo: () => held.current.clear(),
  }
}
