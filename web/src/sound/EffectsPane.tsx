/** The effects of a track, in the order sound goes through them. */
import { useRef, useState, type PointerEvent } from 'react'
import { PlusIcon } from '@kition/tessera/icons/react'
import { Button, MenuButton, MenuItem } from '@kition/base/editor'
import { useMusic } from '../music'
import type { Track } from '../song/model'
import { EffectCard } from './EffectCard'
import { shown } from './shown'
import { TrackChoice } from './TrackChoice'

/** The menu of all effects there are; what is chosen is added at the end. */
export function AddEffect({ track, quiet = false }: { track: Track; quiet?: boolean }) {
  const { sounds, run, readOnly, phrase, t } = useMusic()
  if (readOnly) return null
  const add = async (kind: string) => {
    const made = await run<{ id: string }>('effect.apply', { id: track.id, effect: { kind } })
    if (made) shown.set({ effect: made.id })
  }
  return (
    <MenuButton
      align="end"
      portal
      menuTestId="music-add-effect-menu"
      label={t('sound.addEffect')}
      trigger={({ toggle }) => (
        <Button variant="ghost" size={quiet ? '3xs' : 'xs'} iconOnly={quiet} aria-label={t('sound.addEffect')} title={t('sound.addEffect')} onClick={toggle} data-testid="music-add-effect">
          <PlusIcon size={quiet ? 12 : 14} aria-hidden="true" />
          {quiet ? null : t('sound.addEffect')}
        </Button>
      )}
    >
      {sounds.effects.map((effect) => (
        <MenuItem key={effect.kind} label={phrase(effect.name)} onSelect={() => void add(effect.kind)} testId={`music-add-${effect.kind}`} />
      ))}
    </MenuButton>
  )
}

/** Where a card held at `y` would go: before which of the others, or after all. */
function placeAt(list: HTMLElement, y: number): number {
  const cards = [...list.querySelectorAll<HTMLElement>('[data-effect]')]
  const at = cards.findIndex((card) => {
    const head = card.querySelector('header')!.getBoundingClientRect()
    const box = card.getBoundingClientRect()
    return y < (cards.length > 1 ? (box.top + box.bottom) / 2 : head.bottom)
  })
  return at < 0 ? cards.length : at
}

export function EffectsPane({ track, choice }: { track: Track; choice: boolean }) {
  const { run, t } = useMusic()
  const list = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<{ id: string; to: number } | null>(null)
  const { effects } = track
  const grip = (id: string) => (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || !list.current) return
    event.preventDefault()
    const handle = event.currentTarget
    const box = list.current
    const from = effects.findIndex((effect) => effect.id === id)
    let to = from
    handle.setPointerCapture(event.pointerId)
    const move = (moved: globalThis.PointerEvent) => {
      to = placeAt(box, moved.clientY)
      setDrag({ id, to })
    }
    const end = (kept: boolean) => {
      handle.removeEventListener('pointermove', move)
      handle.removeEventListener('pointerup', drop)
      handle.removeEventListener('lostpointercapture', lost)
      window.removeEventListener('keydown', key, true)
      setDrag(null)
      if (kept && to !== from && to !== from + 1) void run('effect.move', { id, ...(effects[to] ? { before: effects[to].id } : {}) })
    }
    const drop = () => end(true)
    const lost = () => end(false)
    const key = (pressed: globalThis.KeyboardEvent) => {
      if (pressed.key !== 'Escape') return
      pressed.stopPropagation()
      end(false)
    }
    handle.addEventListener('pointermove', move)
    handle.addEventListener('pointerup', drop)
    handle.addEventListener('lostpointercapture', lost)
    window.addEventListener('keydown', key, true)
  }
  return (
    <section className="music-sound-pane" aria-label={t('sound.effects')} data-testid="music-sound-effects">
      <header className="music-sound-head">
        {choice ? <TrackChoice track={track} /> : <span className="music-sound-title">{t('sound.effects')}</span>}
        <span className="music-sound-rest" />
        <AddEffect track={track} />
      </header>
      <div className="music-sound-body" ref={list}>
        {effects.map((effect, at) => (
          <div key={effect.id} className="music-effect-place" data-drop={drag?.to === at || undefined}>
            <EffectCard track={track} effect={effect} dragged={drag?.id === effect.id} onGrip={grip(effect.id)} />
          </div>
        ))}
        {drag && drag.to === effects.length ? <div className="music-effect-place" data-drop /> : null}
        {effects.length ? null : <p className="music-sound-none">{t('sound.noEffects')}</p>}
      </div>
    </section>
  )
}
