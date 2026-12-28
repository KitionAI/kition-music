/** Tries the sound out: two octaves of keys, or the drums of a kit by their names. */
import { useMemo, type KeyboardEvent, type PointerEvent } from 'react'
import { ChevronLeftIcon, ChevronRightIcon } from '@kition/tessera/icons/react'
import { IconButton } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { useHeldKeys } from '../player/heldKeys'
import { pitchName } from '../song/model'
import { firstKey, keysFrom } from './keysOf'
import type { Sound } from './sounds'

/** What holds a key that is played with Enter or Space: no pointer has this id. */
const KEYBOARD = -1

const pitchUnder = (event: PointerEvent) => {
  const key = document.elementFromPoint(event.clientX, event.clientY)?.closest('[data-pitch]')
  return key instanceof HTMLElement ? Number(key.dataset.pitch) : null
}

/** What every key and pad answers to: the pointer, sliding from one to the next, and Enter or Space. */
function useKeys(track: string) {
  const { down, press, holds, letGo } = useHeldKeys(useMusic().player, track)
  const release = ({ pointerId }: PointerEvent) => letGo(pointerId)
  const field = {
    onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
      const pitch = event.button === 0 ? pitchUnder(event) : null
      if (pitch === null) return
      event.currentTarget.setPointerCapture(event.pointerId)
      press(event.pointerId, pitch)
    },
    onPointerMove: (event: PointerEvent<HTMLDivElement>) => {
      if (!holds(event.pointerId) || !(event.buttons & 1)) return
      const pitch = pitchUnder(event)
      if (pitch !== null) press(event.pointerId, pitch)
    },
    onPointerUp: release,
    onLostPointerCapture: release,
    onBlur: () => letGo(),
    onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => {
      const key = event.target instanceof HTMLElement ? event.target.closest<HTMLElement>('[data-pitch]') : null
      if (!key || event.repeat || event.metaKey || event.ctrlKey) return
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault()
        event.stopPropagation()
        press(KEYBOARD, Number(key.dataset.pitch))
      } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        event.preventDefault()
        event.stopPropagation()
        const next = event.key === 'ArrowLeft' ? key.previousElementSibling : key.nextElementSibling
        if (next instanceof HTMLElement) next.focus()
      }
    },
    onKeyUp: () => letGo(KEYBOARD),
  }
  return { down, field }
}

export function Keyboard({ track, sound }: { track: string; sound: Sound }) {
  const { view, t } = useMusic()
  const octave = useView((shown) => shown.octave)
  const { down, field } = useKeys(track)
  const lowest = sound.lowest ?? 0
  const highest = sound.highest ?? 127
  const first = firstKey(octave, lowest, highest)
  const keys = useMemo(() => keysFrom(first), [first])
  const shift = (by: number) => view.set({ octave: first / 12 - 1 + by })
  return (
    <div className="music-keys">
      <IconButton icon={ChevronLeftIcon} size="3xs" label={t('sound.octaveDown')} disabled={firstKey(first / 12 - 2, lowest, highest) === first} onClick={() => shift(-1)} />
      <div className="music-keys-field" role="group" aria-label={t('sound.keys')} data-testid="music-sound-keys" {...field}>
        {keys.map(({ pitch, black, left, width }, at) => (
          <div
            key={pitch}
            role="button"
            tabIndex={at === 0 ? 0 : -1}
            className="music-key"
            style={{ left: `${left * 100}%`, width: `${width * 100}%` }}
            aria-label={pitchName(pitch)}
            title={pitchName(pitch)}
            data-pitch={pitch}
            data-black={black || undefined}
            data-down={down.includes(pitch) || undefined}
            data-outside={pitch < lowest || pitch > highest || undefined}
          >
            {pitch % 12 === 0 ? pitchName(pitch) : null}
          </div>
        ))}
      </div>
      <IconButton icon={ChevronRightIcon} size="3xs" label={t('sound.octaveUp')} disabled={firstKey(first / 12, lowest, highest) === first} onClick={() => shift(1)} />
    </div>
  )
}

export function Drums({ track, sound }: { track: string; sound: Sound }) {
  const { phrase, t } = useMusic()
  const { down, field } = useKeys(track)
  return (
    <div className="music-drums" role="group" aria-label={t('sound.drums')} data-testid="music-sound-drums" {...field}>
      {sound.drums?.map(({ pitch, name }, at) => (
        <div key={pitch} role="button" tabIndex={at === 0 ? 0 : -1} className="music-drum" title={`${phrase(name)} (${pitchName(pitch)})`} data-pitch={pitch} data-down={down.includes(pitch) || undefined}>
          {phrase(name)}
        </div>
      ))}
    </div>
  )
}
