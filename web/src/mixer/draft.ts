/** What a gesture makes of a value, shown until the song has it. */
import { useState, useSyncExternalStore } from 'react'
import { useMusic } from '../music'
import type { Sent } from '../view/sent'

export type Draft<T> = {
  shown: T
  /** The song's own value, or what was sent last while it has that not yet; never what is only looked at. */
  latest: () => T
  /** Only looks at `value`; `null` goes back to the song's own. */
  preview: (value: T | null) => void
  /** Makes it so: one command, one step to undo. */
  put: (value: T) => void
}

const same = (one: unknown, other: unknown) => JSON.stringify(one) === JSON.stringify(other)

/**
 * `field` names the value in the song, the object's id first: what one control sent, every other of that
 * field shows and goes on from. What is only looked at is this control's alone, and ends when the value it
 * began from is another: that of another field, of another song, or changed by somebody else.
 */
export function useDraft<T>(field: string, value: T, commit: (value: T) => Promise<unknown>): Draft<T> {
  const { sent } = useMusic()
  const latest = () => sent.latest(field, value)
  useSyncExternalStore(sent.subscribe, () => sent.latest<unknown>(field, undefined))
  const print = () => JSON.stringify([field, latest()])
  const [looked, setLooked] = useState<{ value: T; sent: Sent; from: string } | null>(null)
  const looks = looked !== null && looked.sent === sent && looked.from === print()
  return {
    shown: looks ? looked.value : latest(),
    latest,
    preview: (next) => setLooked(next === null ? null : { value: next, sent, from: print() }),
    put: (next) => {
      setLooked(null)
      if (!same(next, latest())) sent.put([field], next, commit(next))
    },
  }
}
