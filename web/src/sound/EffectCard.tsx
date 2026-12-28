/** One effect of a track: on or off, how much of it, its parameters; dragged by its handle to another place. */
import { useEffect, useRef, type PointerEvent } from 'react'
import { ArrowDownIcon, ArrowUpIcon, ChevronRightIcon, CopyIcon, EllipsisIcon, GripVerticalIcon, SplineIcon, TrashIcon } from '@kition/tessera/icons/react'
import { IconButton, MenuButton, MenuItem, MenuSeparator, NumberField, Switch } from '@kition/base/editor'
import { useDraft } from '../mixer/draft'
import { useMusic } from '../music'
import type { Effect, Track } from '../song/model'
import { useStore } from '../view/store'
import { ParamForm } from './ParamForm'
import { ownValues } from './params'
import { showAutomation, shown } from './shown'
import { effectOf } from './sounds'

type EffectCardProps = {
  track: Track
  effect: Effect
  /** Its handle was pressed: the list follows the pointer. */
  onGrip: (event: PointerEvent<HTMLElement>) => void
  dragged: boolean
}

/** How much of the sound goes through the effect, in percent. */
function Amount({ track, effect }: { track: Track; effect: Effect }) {
  const { run, view, readOnly, t } = useMusic()
  const { shown: share, preview, put } = useDraft(`${effect.id} mix`, effect.mix, (mix) => run('effect.set', { id: effect.id, mix }))
  const automated = effect.automations.some((one) => one.param === 'mix')
  return (
    <span className="music-effect-amount" data-testid="music-param-amount" data-value={share} data-automated={automated || undefined}>
      <NumberField
        label={t('sound.amount')}
        size="2xs"
        value={Math.round(share * 1000) / 10}
        min={0}
        max={100}
        step={1}
        precision={1}
        {...(automated ? { valueText: t('sound.automated') } : { unit: '%' })}
        width={automated ? 132 : 120}
        disabled={readOnly}
        readOnly={automated}
        selectOnFocus
        onChange={(value, final) => (final ? put(value / 100) : preview(value / 100))}
      />
      <IconButton
        icon={SplineIcon}
        size="4xs"
        className="music-param-automation"
        label={t(automated ? 'sound.showAutomation' : 'sound.automate')}
        pressed={automated}
        onClick={() => showAutomation(view, track.id, effect.id, 'mix')}
      />
    </span>
  )
}

export function EffectCard({ track, effect, onGrip, dragged }: EffectCardProps) {
  const { sounds, run, view, readOnly, phrase, t } = useMusic()
  const folded = useStore(shown, (now) => now.folded.includes(effect.id))
  const asked = useStore(shown, (now) => now.effect === effect.id)
  const card = useRef<HTMLElement>(null)
  useEffect(() => {
    if (!asked) return
    card.current?.scrollIntoView({ block: 'nearest' })
    shown.set({ effect: null })
  }, [asked])
  const sound = effectOf(sounds, effect.kind)
  const name = sound ? phrase(sound.name) : effect.kind
  const { shown: on, put } = useDraft(`${effect.id} enabled`, effect.enabled, (enabled) => run('effect.set', { id: effect.id, enabled }))
  const place = track.effects.indexOf(effect)
  const move = (before: string | undefined) => void run('effect.move', { id: effect.id, ...(before ? { before } : {}) })
  const fold = () => shown.set((now) => ({ folded: folded ? now.folded.filter((id) => id !== effect.id) : [...now.folded, effect.id] }))
  return (
    <section ref={card} className="music-effect" aria-label={name} data-testid="music-sound-effect" data-effect={effect.id} data-kind={effect.kind} data-off={!on || undefined} data-dragged={dragged || undefined}>
      <header className="music-effect-head">
        {readOnly ? null : (
          <span className="music-effect-grip" onPointerDown={onGrip} title={t('sound.reorder')} data-testid="music-sound-effect-grip">
            <GripVerticalIcon size={14} aria-hidden="true" />
          </span>
        )}
        <button type="button" className="music-effect-name" aria-expanded={!folded} onClick={fold}>
          <ChevronRightIcon size={13} aria-hidden="true" />
          {name}
        </button>
        <Amount track={track} effect={effect} />
        <Switch checked={on} disabled={readOnly} onCheckedChange={put} aria-label={t('sound.effectOn', { name })} data-testid="music-sound-effect-on" />
        {readOnly ? null : (
          <MenuButton align="end" portal menuTestId="music-sound-effect-menu" trigger={({ toggle }) => <IconButton icon={EllipsisIcon} size="2xs" label={t('sound.effectMenu', { name })} onClick={toggle} data-testid="music-sound-effect-more" />}>
            <MenuItem icon={ArrowUpIcon} label={t('sound.earlier')} disabled={place === 0} onSelect={() => move(track.effects[place - 1]?.id)} />
            <MenuItem icon={ArrowDownIcon} label={t('sound.later')} disabled={place === track.effects.length - 1} onSelect={() => move(track.effects[place + 2]?.id)} />
            <MenuItem icon={CopyIcon} label={t('mixer.duplicate')} onSelect={() => void run('edit.duplicate', { ids: [effect.id] })} />
            <MenuSeparator />
            <MenuItem icon={TrashIcon} label={t('mixer.delete')} tone="danger-hover" onSelect={() => void run('edit.delete', { ids: [effect.id] })} testId="music-sound-effect-delete" />
          </MenuButton>
        )}
      </header>
      {folded || !sound ? null : (
        <ParamForm
          owner={effect.id}
          params={sound.params}
          values={effect.params}
          own={ownValues(sound, null)}
          automations={effect.automations}
          onCommit={(param, value) => run('effect.set', { id: effect.id, params: { [param]: value === sound.params.find((one) => one.param === param)?.default ? null : value } })}
          canAutomate={(param) => param !== 'mix'}
          onAutomation={(param) => showAutomation(view, track.id, effect.id, param)}
        />
      )}
    </section>
  )
}
