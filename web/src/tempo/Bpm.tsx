/** The field of one tempo, `92 → 138` when it moves evenly to the next. */
import { useRef, type Ref } from 'react'
import { NumberField, toast } from '@kition/base/editor'
import type { NumberFieldHandle } from '@kition/tessera/ui'
import { useMusic } from '../music'
import { movesTo, setTempo, tempoFrom } from '../song/tempos'
import type { Sent } from '../view/sent'
import type { Tempos } from './useTempos'

type BpmProps = {
  tempos: Tempos
  /** Which of them. */
  at: number
  /** Called when the person begins to enter a value and when that is over. */
  onBusy?: (busy: boolean) => void
  field?: Ref<NumberFieldHandle>
}

export function Bpm({ tempos, at, onBusy, field }: BpmProps) {
  const { sent, time, readOnly, t } = useMusic()
  /** The tempo another is entered for, as it was when that began, and the song it is in. */
  const meant = useRef<{ start: number; bpm: number; in: Sent } | null>(null)
  const tempo = tempos.all[at]
  const next = movesTo(tempos.all, at)
  if (!tempo) return null
  const begin = () => (meant.current ??= { start: tempo.start, bpm: tempo.bpm, in: sent })
  return (
    <NumberField
      label={t('tempo')}
      value={tempo.bpm}
      {...(next ? { unit: `→ ${next.bpm}` } : {})}
      min={20}
      max={400}
      step={1}
      precision={3}
      disabled={readOnly}
      {...(field ? { handleRef: field } : {})}
      onEntry={({ typing }) => {
        if (typing) begin()
        else meant.current = null
        onBusy?.(typing)
      }}
      onChange={(bpm, final) => {
        const { start, bpm: before, in: song } = begin()
        onBusy?.(!final)
        if (!final) {
          tempos.look((all) => setTempo(all, start, { bpm }))
          return undefined
        }
        meant.current = null
        const all = tempos.latest()
        if (song === sent && all[tempoFrom(all, start)]?.bpm === before) {
          tempos.change((now) => setTempo(now, start, { bpm }))
          return undefined
        }
        // Somebody else changed it: the number was meant for another, and the field shows what is there now.
        tempos.look((now) => now)
        toast.error(t('tempo.other', { place: time.place(start) }))
        return false
      }}
    />
  )
}
