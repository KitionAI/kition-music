/** The keys the person holds down on a track: with a finger each, or one with Enter. */
import { useEffect, useRef, useState } from 'react'
import type { Player } from './player'

export type HeldKeys = {
  /** The pitches that are down, the last pressed at the end. */
  down: readonly number[]
  /** Plays `pitch` until `by` lets go, a pointer's id or any other number; it lets go of what it held before. */
  press: (by: number, pitch: number, velocity?: number) => void
  /** Whether `by` holds a key. */
  holds: (by: number) => boolean
  /** Lets go of what `by` holds; of all without it. */
  letGo: (by?: number) => void
}

export function useHeldKeys(player: Player, track: string | null): HeldKeys {
  const held = useRef(new Map<number, { pitch: number; release: () => void }>())
  const [down, setDown] = useState<readonly number[]>([])
  const show = () => setDown([...held.current.values()].map(({ pitch }) => pitch))
  const letGo = (by?: number) => {
    const all = held.current
    if (!all.size) return
    for (const one of by === undefined ? [...all.keys()] : [by]) {
      all.get(one)?.release()
      all.delete(one)
    }
    show()
  }
  const press = (by: number, pitch: number, velocity?: number) => {
    const all = held.current
    if (all.get(by)?.pitch === pitch) return
    all.get(by)?.release()
    all.delete(by)
    all.set(by, { pitch, release: player.press(track, pitch, velocity) })
    show()
  }
  // A key held while what shows it goes away, or shows another track, would sound on.
  useEffect(() => {
    const all = held.current
    return () => {
      for (const { release } of all.values()) release()
      all.clear()
      setDown([])
    }
  }, [player, track])
  return { down, press, holds: (by) => held.current.has(by), letGo }
}
