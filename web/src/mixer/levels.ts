/** How a meter follows what is heard: up at once, down slowly, with a line held at the highest. */
import { useEffect, type RefObject } from 'react'
import type { LevelMeterHandle } from '@kition/base/editor'
import type { Player } from '../player/player'

/** How fast a meter falls, in dB a second, and how long its line stays before it falls too. */
const FALL = 26
const HOLD_SECONDS = 1.4
/** −60 dB, the meter's bottom. */
const BOTTOM = 0.001

export type Falling = { level: number; hold: number; age: number }
export const SILENT: Falling = { level: 0, hold: 0, age: 0 }

export function fallen(before: Falling, peak: number, seconds: number): Falling {
  const less = 10 ** ((-FALL * seconds) / 20)
  const level = Math.max(peak, before.level * less)
  if (level >= before.hold) return { level, hold: level, age: 0 }
  const age = before.age + seconds
  return { level, hold: age > HOLD_SECONDS ? before.hold * less : before.hold, age }
}

/** Draws a track's levels on `meter` as they are heard, and until they have fallen; nothing is rendered. */
export function useLevels(player: Player, track: string, meter: RefObject<LevelMeterHandle | null>): void {
  useEffect(() => {
    let sides = [SILENT, SILENT]
    let then = performance.now()
    let frame = 0
    const draw = () => {
      frame = 0
      const now = performance.now()
      const seconds = Math.min(0.1, (now - then) / 1000)
      then = now
      const heard = player.levels(track)
      sides = sides.map((side, at) => fallen(side, heard[at] ?? 0, seconds))
      const moving = sides.some((side) => side.hold > BOTTOM)
      if (!moving) sides = [SILENT, SILENT]
      meter.current?.draw(
        sides.map((side) => side.level),
        sides.map((side) => side.hold),
      )
      if (moving) frame = requestAnimationFrame(draw)
    }
    const off = player.onFrame(() => {
      frame ||= requestAnimationFrame(draw)
    })
    return () => {
      off()
      cancelAnimationFrame(frame)
    }
  }, [meter, player, track])
}
