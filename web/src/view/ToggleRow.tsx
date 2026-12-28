/** A row of a menu that turns something of the song on and off. */
import { useSyncExternalStore, type ComponentProps } from 'react'
import { MenuItem } from '@kition/base/editor'
import { useMusic } from '../music'
import type { Source } from './sent'

type ToggleRowProps = Omit<ComponentProps<typeof MenuItem>, 'checked' | 'onSelect'> & {
  /** Which of their values it turns. */
  field: string
  /** What it tells of: it is on when all of these are. */
  of: readonly { id: string; on: boolean }[]
  /** All it turns, when those are more. */
  turns?: readonly string[]
  from?: Source
  /** What it says while it is on. Without it, it is checked then. */
  labelOn?: string
  onToggle: (on: boolean) => Promise<unknown>
}

export function ToggleRow({ field, of, turns = of.map(({ id }) => id), from = 'song', label, labelOn, onToggle, ...row }: ToggleRowProps) {
  const { sent } = useMusic()
  // The menu is gone after a press, and may be back before the song has it.
  const isOn = () => of.length > 0 && of.every(({ id, on }) => sent.latest(`${id} ${field}`, on))
  const on = useSyncExternalStore(sent.subscribe, isOn)
  const press = () => {
    const next = !isOn()
    sent.put(turns.map((id) => `${id} ${field}`), next, onToggle(next), from)
  }
  return <MenuItem {...row} label={(on && labelOn) || label} {...(labelOn ? {} : { checked: on })} onSelect={press} />
}
