/** The selected key in numbers: its bar and beat, its value, and how the value goes on from it. */
import { TrashIcon } from '@kition/tessera/icons/react'
import { IconButton, NumberField, Select, toast } from '@kition/base/editor'
import { useMusic } from '../music'
import type { Key } from '../song/model'
import { FURTHEST } from '../song/time'
import { EASINGS, eased, easingName, type EasingName } from './curve'
import { changed, inBar, placed, withoutKeys } from './keys'
import type { Target } from './targets'

type KeyBarProps = {
  target: Target
  keys: readonly Key[]
  chosen: ReadonlySet<number>
  onChoose: (chosen: ReadonlySet<number>) => void
  onPreview: (keys: readonly Key[] | null) => void
  onPut: (keys: readonly Key[]) => void
}

export function KeyBar({ target, keys, chosen, onChoose, onPreview, onPut }: KeyBarProps) {
  const { time, readOnly, t } = useMusic()
  const index = [...chosen].find((one) => keys[one] !== undefined)
  const key = index === undefined ? undefined : keys[index]
  if (!key) return null
  const one = chosen.size === 1
  const { bar, beat, rest } = time.position(key.time)
  /** Whether there is such a place: the field shows where the key still is when there is none. */
  const goTo = (at: number | null, final: boolean) => {
    const next = placed(keys, chosen, key.time, at, target)
    if (final && next) onPut(next)
    else onPreview(next)
    if (final && !next) toast.error(t('lane.tooFar', { bar: time.position(FURTHEST).bar }))
    return next !== null
  }
  const names = [...chosen].map((at) => (keys[at] ? easingName(keys[at]) : null))
  const easing = names.every((name) => name === names[0]) ? names[0] : null
  const { field } = target
  return (
    <span className="music-lane-keybar" role="group" aria-label={t('lane.selected')} data-testid="music-lane-keybar">
      {one ? (
        <>
          <NumberField label={t('lane.bar')} size="2xs" width={78} value={bar} min={1} step={1} disabled={readOnly} selectOnFocus onChange={(next, final) => goTo(inBar(time, key.time, next), final)} testId="music-lane-bar" />
          <NumberField
            label={t('lane.beat')}
            size="2xs"
            width={84}
            value={Math.round((beat + rest / time.beatAt(key.time)) * 1000) / 1000}
            min={1}
            step={0.25}
            precision={3}
            disabled={readOnly}
            selectOnFocus
            onChange={(next, final) => goTo(time.barStart(key.time) + (next - 1) * time.beatAt(key.time), final)}
            testId="music-lane-beat"
          />
          <NumberField
            label={t('lane.value')}
            size="2xs"
            width={122}
            value={Math.round(key.value * field.times * 1000) / 1000}
            min={target.minimum * field.times}
            max={target.maximum * field.times}
            step={field.step}
            precision={3}
            {...(field.unit ? { unit: field.unit } : {})}
            {...(target.stepped ? { valueText: target.text(key.value) } : {})}
            disabled={readOnly}
            selectOnFocus
            onChange={(next, final) => {
              const all = changed(keys, chosen, (held) => ({ ...held, value: target.tidy(next / field.times) }))
              if (final) onPut(all)
              else onPreview(all)
            }}
            testId="music-lane-value"
          />
        </>
      ) : (
        <span className="music-lane-count">{t('lane.count', { count: chosen.size })}</span>
      )}
      <Select size="2xs" value={easing ?? 'other'} disabled={readOnly} onChange={(event) => onPut(changed(keys, chosen, (held) => eased(held, event.target.value as EasingName)))} aria-label={t('lane.easing')} title={t('lane.easing')} data-testid="music-lane-easing">
        {easing ? null : <option value="other">{t('lane.easing.other')}</option>}
        {EASINGS.map((name) => (
          <option key={name} value={name}>
            {t(`lane.easing.${name}`)}
          </option>
        ))}
      </Select>
      <IconButton
        icon={TrashIcon}
        size="2xs"
        label={t('lane.delete')}
        disabled={readOnly}
        onClick={() => {
          onPut(withoutKeys(keys, chosen))
          onChoose(new Set())
        }}
        data-testid="music-lane-delete"
      />
    </span>
  )
}
