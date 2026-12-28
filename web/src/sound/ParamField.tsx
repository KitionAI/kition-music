/** One parameter: a slider with its number, a choice, or a switch. */
import { useState } from 'react'
import { RotateCcwIcon, SplineIcon } from '@kition/tessera/icons/react'
import { Slider } from '@kition/tessera/ui'
import { ContextMenu, IconButton, MenuItem, NumberField, Select, Switch, type ContextMenuPoint } from '@kition/base/editor'
import { useDraft } from '../mixer/draft'
import { useMusic } from '../music'
import { isSwitch, stepOf, tidy, travelOf, unitOf } from './params'
import type { Param } from './sounds'

export type ParamFieldProps = {
  /** Whose and which it is. */
  field: string
  param: Param
  /** Its name here: a group's heading may say the first part of it. */
  name: string
  value: number
  /** What it goes back to. */
  own: number
  automated: boolean
  /** Shows its automation, to make one or to change it; without it, it has none. */
  onAutomation?: () => void
  onCommit: (value: number) => Promise<unknown>
  /** In a row of many: the name inside the field and no slider. */
  narrow?: boolean
}

const TRAVEL = 1000
const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1)

export function ParamField({ field, param, name, value, own, automated, onAutomation, onCommit, narrow = false }: ParamFieldProps) {
  const { t, phrase, readOnly } = useMusic()
  const { shown, preview, put } = useDraft(field, value, onCommit)
  const [menu, setMenu] = useState<ContextMenuPoint | null>(null)
  const travel = travelOf(param)
  const changed = Math.abs(shown - own) > 1e-9
  const fixed = readOnly || automated
  const says = automated ? t('sound.automated') : undefined
  const back = () => put(own)
  const unit = unitOf(param, t, shown)

  const control = isSwitch(param) ? (
    <Switch checked={shown >= 0.5} disabled={fixed} onCheckedChange={(on) => put(on ? 1 : 0)} aria-label={phrase(param.name)} />
  ) : param.choices ? (
    <Select size="2xs" value={String(Math.round(shown))} disabled={fixed} onChange={(event) => put(Number(event.target.value))} aria-label={phrase(param.name)} title={phrase(param.name)}>
      {param.choices.map((choice, at) => (
        <option key={choice} value={at}>
          {capital(phrase(choice))}
        </option>
      ))}
    </Select>
  ) : (
    <>
      {narrow ? null : (
        <Slider
          label={phrase(param.name)}
          min={0}
          max={TRAVEL}
          step={1}
          value={Math.round(travel.place(shown) * TRAVEL)}
          disabled={fixed}
          aria-valuetext={`${shown}${unit ? ` ${unit}` : ''}`}
          onKeyDown={(event) => {
            if (/^(Arrow|Page|Home|End)/.test(event.key)) event.stopPropagation()
          }}
          onChange={(place) => preview(travel.value(place / TRAVEL))}
          onCommit={() => put(shown)}
        />
      )}
      <NumberField
        label={narrow ? name : phrase(param.name)}
        name={phrase(param.name)}
        {...(narrow ? {} : { lead: false })}
        size="2xs"
        value={shown}
        {...(says ? { valueText: says } : {})}
        min={param.minimum}
        max={param.maximum}
        step={stepOf(param, shown)}
        precision={3}
        {...(unit && !automated ? { unit } : {})}
        disabled={readOnly}
        readOnly={automated}
        selectOnFocus
        onChange={(next, final) => (final ? put(next) : preview(tidy(param, next)))}
      />
    </>
  )

  return (
    <div
      className={narrow ? 'music-param music-param-narrow' : 'music-param'}
      data-testid={`music-param-${param.param}`}
      data-value={shown}
      data-changed={changed || undefined}
      data-automated={automated || undefined}
      onContextMenu={(event) => {
        event.preventDefault()
        event.stopPropagation()
        setMenu({ x: event.clientX, y: event.clientY })
      }}
    >
      {narrow && !isSwitch(param) && !param.choices ? null : (
        <span
          className="music-param-name"
          title={phrase(param.name)}
          onDoubleClick={() => {
            if (!fixed && changed) back()
          }}
        >
          {name}
        </span>
      )}
      {control}
      {narrow ? null : (
        <span className="music-param-marks">
          {changed && !automated ? <IconButton icon={RotateCcwIcon} size="4xs" label={t('sound.back')} disabled={fixed} onClick={back} data-testid="music-param-back" /> : null}
          {onAutomation ? (
            <IconButton icon={SplineIcon} size="4xs" className="music-param-automation" label={t(automated ? 'sound.showAutomation' : 'sound.automate')} pressed={automated} onClick={onAutomation} data-testid="music-param-automation" />
          ) : null}
        </span>
      )}
      <ContextMenu ownKeys at={menu} onClose={() => setMenu(null)} label={phrase(param.name)} portal>
        <MenuItem icon={RotateCcwIcon} label={t('sound.back')} disabled={fixed || !changed} onSelect={back} />
        {onAutomation ? <MenuItem icon={SplineIcon} label={t(automated ? 'sound.showAutomation' : 'sound.automate')} onSelect={onAutomation} /> : null}
      </ContextMenu>
    </div>
  )
}
