/**
 * Letter keys as a piano: the row from A plays white keys and the row above it black ones. K is none of them: it
 * ends the playing it began, and the C it would be is A an octave up.
 */
import { useEffect } from 'react'
import type { Store } from '../view/store'
import type { View } from '../view/view'
import type { Player } from './player'

const KEYS: Readonly<Record<string, number>> = {
  KeyA: 0, KeyW: 1, KeyS: 2, KeyE: 3, KeyD: 4, KeyF: 5, KeyT: 6, KeyG: 7, KeyY: 8, KeyH: 9, KeyU: 10, KeyJ: 11, KeyO: 13, KeyL: 14, KeyP: 15, Semicolon: 16,
}

/** While `typing` is on, keys outside a field play the chosen track; Z and X go an octave down and up. */
export function useTyping(player: Player, view: Store<View>, on: boolean): void {
  useEffect(() => {
    if (!on) return
    const held = new Map<string, () => void>()
    const down = (event: KeyboardEvent) => {
      const { target } = event
      if (event.metaKey || event.ctrlKey || event.altKey || (target instanceof HTMLElement && target.closest('input, textarea, select, [contenteditable="true"], .kui-dialog'))) return
      const { octave, track } = view.get()
      const step = KEYS[event.code]
      if (event.code === 'KeyZ' || event.code === 'KeyX') {
        if (!event.repeat) view.set({ octave: Math.min(8, Math.max(0, octave + (event.code === 'KeyX' ? 1 : -1))) })
      } else if (step !== undefined) {
        const pitch = 12 * (octave + 1) + step
        if (!event.repeat && !held.has(event.code) && pitch <= 127) held.set(event.code, player.press(track, pitch, event.shiftKey ? 1 : 0.8))
      } else return
      event.preventDefault()
      event.stopPropagation()
    }
    const up = (event: KeyboardEvent) => {
      held.get(event.code)?.()
      held.delete(event.code)
    }
    const release = () => {
      for (const one of held.values()) one()
      held.clear()
    }
    window.addEventListener('keydown', down, true)
    window.addEventListener('keyup', up, true)
    window.addEventListener('blur', release)
    return () => {
      release()
      window.removeEventListener('keydown', down, true)
      window.removeEventListener('keyup', up, true)
      window.removeEventListener('blur', release)
    }
  }, [on, player, view])
}
