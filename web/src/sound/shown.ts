/** What the sound and automation panels show of the chosen track, so that one part of the editor can lead to another. */
import { createStore, type Store } from '../view/store'
import type { View } from '../view/view'

type Shown = {
  /** The effects whose parameters are folded away. */
  folded: readonly string[]
  /** The effect to bring into sight. */
  effect: string | null
  /** Whose value and which the automation panel shows, as `targetKey` writes it. */
  target: string | null
}

export const shown: Store<Shown> = createStore<Shown>({ folded: [], effect: null, target: null })

export const targetKey = (owner: string, param: string) => `${owner} ${param}`

export function showEffect(view: Store<View>, track: string, effect: string): void {
  shown.set(({ folded }) => ({ effect, folded: folded.filter((id) => id !== effect) }))
  view.set({ track, panel: 'sound', area: 'sound', open: true })
}

export function showAutomation(view: Store<View>, track: string, owner: string, param: string): void {
  shown.set({ target: targetKey(owner, param) })
  view.set({ track, panel: 'automation', area: 'automation', open: true })
}
