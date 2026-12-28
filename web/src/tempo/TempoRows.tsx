/** The rows of a menu for the tempo at a place: to add a change there, or to change or remove the one that is there. */
import { useEffect, useRef } from 'react'
import { MenuItem, toast } from '@kition/base/editor'
import type { NumberFieldHandle } from '@kition/tessera/ui'
import { useMusic } from '../music'
import { setTempo, tempoFrom, withTempo, withoutTempo } from '../song/tempos'
import { MenuFields } from '../view/MenuFields'
import { Bpm } from './Bpm'
import type { Tempos } from './useTempos'

export function TempoRows({ tempos, beat }: { tempos: Tempos; beat: number }) {
  const { time, readOnly, t } = useMusic()
  const { all, change } = tempos
  const at = tempoFrom(all, beat)
  const tempo = all[at]
  const field = useRef<NumberFieldHandle>(null)
  /** The place a change was added at: it is there to get another tempo. */
  const added = useRef<number | null>(null)
  useEffect(() => {
    if (tempo && added.current === beat) field.current?.focus()
    added.current = null
  }, [beat, tempo])
  /** While another tempo is typed for it. */
  const busy = useRef(false)
  useEffect(() => {
    if (tempo || !busy.current) return
    busy.current = false
    toast.error(t('tempo.other', { place: time.place(beat) }))
  }, [beat, t, tempo, time])
  if (!tempo) {
    const add = () => {
      added.current = beat
      change((now) => withTempo(now, beat))
    }
    return <MenuItem keepOpen label={t('tempo.add', { place: time.place(beat) })} disabled={readOnly} onSelect={add} testId="music-tempo-add" />
  }
  return (
    <>
      <MenuFields testId="music-tempo-bpm">
        <Bpm key={beat} tempos={tempos} at={at} onBusy={(now) => (busy.current = now)} field={field} />
      </MenuFields>
      <MenuItem
        keepOpen
        label={t('tempo.ramp')}
        checked={tempo.ramp}
        disabled={readOnly || at === all.length - 1}
        onSelect={() => change((now) => setTempo(now, beat, { ramp: !tempo.ramp }))}
        testId="music-tempo-ramp"
      />
      <MenuItem label={t('tempo.remove')} tone="danger" disabled={readOnly || beat === 0} onSelect={() => change((now) => withoutTempo(now, beat))} testId="music-tempo-remove" />
    </>
  )
}
