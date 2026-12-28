/** A level in dB to type or to drag by its name: a fader's, a send's. */
import { NumberField } from '@kition/base/editor'
import { useMusic } from '../music'
import { LOUDEST, QUIETEST, levelText, readLevel } from './fader'

type LevelFieldProps = {
  label: string
  /** Shows `label` before the number, without the unit, and drags by it. */
  named?: boolean
  value: number
  /** What it says in place of a level that an automation sets. */
  says?: string
  onChange: (value: number, final: boolean) => void
  width?: number | string
  testId: string
}

export function LevelField({ label, named = false, value, says, onChange, width, testId }: LevelFieldProps) {
  const { readOnly } = useMusic()
  return (
    <NumberField
      label={label}
      {...(named ? {} : { lead: false })}
      size="3xs"
      value={value}
      {...(says ? { valueText: says } : named ? {} : { unit: 'dB' })}
      min={QUIETEST}
      max={LOUDEST}
      step={0.5}
      precision={1}
      parse={readLevel}
      format={levelText}
      {...(width === undefined ? {} : { width })}
      disabled={readOnly}
      readOnly={says !== undefined}
      selectOnFocus
      onChange={onChange}
      testId={testId}
      data={{ value }}
    />
  )
}
