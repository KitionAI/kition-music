/** The editors below the arrangement: one at a time, as tall as the person drags them. */
import { useRef, type ComponentType, type PointerEvent, type RefObject } from 'react'
import { ChevronDownIcon, ChevronUpIcon } from '@kition/tessera/icons/react'
import { IconButton, KitElement, Segmented, useKitStore } from '@kition/base/editor'
import { Automation } from './automation/Automation'
import { Mixer } from './mixer/Mixer'
import { useMusic, useView } from './music'
import { PianoRoll } from './notes/PianoRoll'
import { Steps } from './notes/Steps'
import { SoundPanel } from './sound/SoundPanel'
import { PANELS, type Panel } from './view/view'

const PARTS: Record<Panel, ComponentType> = { notes: PianoRoll, steps: Steps, mixer: Mixer, sound: SoundPanel, automation: Automation }
const LEAST = 160
/** The arrangement keeps at least this much. */
const LEAST_ABOVE = 140

const heightOf = (raw: unknown) => (typeof raw === 'number' && raw >= LEAST ? raw : undefined)

export function Lower({ within }: { within: RefObject<HTMLDivElement | null> }) {
  const { view, t } = useMusic()
  const panel = useView((shown) => shown.panel)
  const open = useView((shown) => shown.open)
  const [height, setHeight] = useKitStore<number>('music', 'lower-height', { initial: 300, validate: heightOf, delayMs: 300 })
  const drag = useRef<{ y: number; height: number } | null>(null)
  const fitting = (next: number) => Math.round(Math.max(LEAST, Math.min((within.current?.clientHeight ?? 700) - LEAST_ABOVE, next)))
  const Part = PARTS[panel]
  const release = () => {
    drag.current = null
  }
  return (
    <section className="music-lower" style={open ? { height: `min(${height}px, calc(100% - ${LEAST_ABOVE}px))` } : undefined} aria-label={t(`panel.${panel}`)}>
      {open ? (
        <div
          className="music-splitter"
          role="separator"
          aria-orientation="horizontal"
          aria-label={t('splitter')}
          aria-valuenow={height}
          tabIndex={0}
          onPointerDown={(event: PointerEvent<HTMLDivElement>) => {
            if (event.button !== 0) return
            event.preventDefault()
            event.currentTarget.setPointerCapture(event.pointerId)
            drag.current = { y: event.clientY, height }
          }}
          onPointerMove={(event) => {
            if (drag.current && event.buttons & 1) setHeight(fitting(drag.current.height + drag.current.y - event.clientY))
          }}
          onPointerUp={release}
          onLostPointerCapture={release}
          onKeyDown={(event) => {
            if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return
            event.preventDefault()
            event.stopPropagation()
            setHeight(fitting(height + (event.key === 'ArrowUp' ? 16 : -16)))
          }}
          data-testid="music-splitter"
        />
      ) : null}
      <header className="music-lower-head">
        <Segmented<Panel>
          label={t('panels')}
          value={panel}
          onChange={(next) => view.set({ panel: next, open: true, area: next })}
          segments={PANELS.map((id) => ({ value: id, label: t(`panel.${id}`) }))}
          testId="music-panel"
        />
        <span className="music-transport-rest" />
        <IconButton icon={open ? ChevronDownIcon : ChevronUpIcon} label={t(open ? 'lower.close' : 'lower.open')} onClick={() => view.set({ open: !open })} data-testid="music-lower-toggle" />
      </header>
      {open ? (
        <KitElement id={`panel:${panel}`}>
          <div className="music-lower-body" data-testid={`music-${panel}`} data-kit-ui-id={`panel:${panel}`} onPointerDownCapture={() => view.set({ area: panel })} onFocusCapture={() => view.set({ area: panel })}>
            <Part />
          </div>
        </KitElement>
      ) : null}
    </section>
  )
}
