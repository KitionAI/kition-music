/** A number of the song in a field, which shows what was entered last until the song has it. */
import { NumberField } from '@kition/base/editor'
import type { ComponentProps } from 'react'
import { useDraft } from '../mixer/draft'

type SongNumberProps = Omit<ComponentProps<typeof NumberField>, 'value' | 'onChange' | 'onEmpty'> & {
  /** Which value of the song it is: the object's id and the field. */
  field: string
  value: number | null
  /** Changes the song: one step to undo. `null` when the field may be emptied (`empties`) and was. */
  onCommit: (value: number | null) => Promise<unknown>
  empties?: boolean
}

export function SongNumber({ field, value, onCommit, empties = false, ...rest }: SongNumberProps) {
  const { shown, preview, put } = useDraft(field, value, onCommit)
  return <NumberField {...rest} value={shown} {...(empties ? { onEmpty: () => put(null) } : {})} onChange={(next, final) => (final ? put(next) : preview(next))} />
}
