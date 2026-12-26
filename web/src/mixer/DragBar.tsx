/** A control dragged along a line, with its own travel: the faders and the pans. */
import { useRef, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react'
import type { Travel } from './fader'

type DragBarProps = {
  label: string
  value: number
  minimum: number
  maximum: number
  travel: Travel
  /** What a double click puts it to. */
  rest: number
  /** What an arrow key moves it by; Page Up and Page Down move ten of it. */
  step: number
  vertical?: boolean
  readOnly: boolean
  /** The value in words, for a screen reader. */
  text: string
  /** `final: false` while it moves; `null` when the drag is called off. */
  onChange: (value: number | null, final: boolean) => void
  className: string
  testId: string
  children: ReactNode
}

/** While Shift is held a drag is this much finer. */
const FINE = 0.1
const KEYS: Readonly<Record<string, number>> = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }

export function DragBar({ label, value, minimum, maximum, travel, rest, step, vertical = false, readOnly, text, onChange, className, testId, children }: DragBarProps) {
  const drag = useRef<{ at: number; place: number; value: number | null } | null>(null)
  const keyed = useRef<number | null>(null)
  const along = (event: PointerEvent<HTMLDivElement>) => (vertical ? -event.clientY : event.clientX)
  const callOff = () => {
    if (drag.current && drag.current.value !== null) onChange(null, false)
    drag.current = null
  }
  const finishKeys = () => {
    if (keyed.current === null) return
    onChange(keyed.current, true)
    keyed.current = null
  }
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape' && drag.current) {
      event.stopPropagation()
      callOff()
      return
    }
    const by = KEYS[event.key]
    if (event.metaKey || event.ctrlKey || event.altKey || (by === undefined && event.key !== 'Home' && event.key !== 'End')) return
    event.preventDefault()
    event.stopPropagation()
    if (readOnly) return
    const from = keyed.current ?? value
    const next = by === undefined ? (event.key === 'Home' ? minimum : maximum) : from + by * step
    keyed.current = Math.min(maximum, Math.max(minimum, Math.round(next * 100) / 100))
    onChange(keyed.current, false)
  }
  return (
    <div
      className={className}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-orientation={vertical ? 'vertical' : 'horizontal'}
      aria-valuemin={minimum}
      aria-valuemax={maximum}
      aria-valuenow={value}
      aria-valuetext={text}
      aria-readonly={readOnly}
      title={`${label}: ${text}`}
      data-testid={testId}
      data-value={value}
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.preventDefault()
        event.currentTarget.focus()
        if (readOnly) return
        event.currentTarget.setPointerCapture(event.pointerId)
        drag.current = { at: along(event), place: travel.place(value), value: null }
      }}
      onPointerMove={(event) => {
        const held = drag.current
        if (!held) return
        const box = event.currentTarget
        const now = along(event)
        if (now === held.at) return
        held.place += ((now - held.at) / Math.max(1, vertical ? box.clientHeight : box.clientWidth)) * (event.shiftKey ? FINE : 1)
        held.at = now
        held.value = travel.value(Math.min(1, Math.max(0, held.place)))
        onChange(held.value, false)
      }}
      onPointerUp={() => {
        const held = drag.current
        drag.current = null
        if (held && held.value !== null) onChange(held.value, true)
      }}
      onLostPointerCapture={callOff}
      onDoubleClick={() => {
        if (!readOnly) onChange(rest, true)
      }}
      onKeyDown={keyDown}
      onKeyUp={finishKeys}
      onBlur={finishKeys}
    >
      {children}
    </div>
  )
}
