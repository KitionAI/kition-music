/** The velocities under the notes: a bar for each, dragged or painted. The bars are drawn by the roll. */
import { useMemo, useRef, type PointerEvent } from 'react'
import { useMusic, useView } from '../music'
import type { Note } from '../song/notes'
import { usePremise } from '../view/premise'
import { LEAST_VELOCITY, barsAt, barsPassed, velocityAt, within } from './lanes'
import type { Shown } from './shown'
import { useEscape, type usePreview } from './usePreview'

type Gesture = { /** The selection, which goes up and down together; else what the pointer passes is painted. */ together: readonly Note[] | null; from: number; x: number; y: number; values: Map<string, { velocity: number }> }

const NONE: readonly Note[] = []
const whole = (velocity: number) => Math.round(velocity * 100) / 100

export function VelocityLane({ shown, scale, height, hold, left, onTip }: {
  shown: Shown
  scale: number
  height: number
  hold: ReturnType<typeof usePreview>
  /** How far the roll is scrolled. */
  left: () => number
  onTip: (tip: { x: number; text: string } | null) => void
}) {
  const { player, run, readOnly, t } = useMusic()
  const selected = useView((now) => now.notes)
  const gesture = useRef<Gesture | null>(null)
  const notes = shown.notes ?? NONE
  const byId = useMemo(() => new Map(notes.map((note) => [note.id, note])), [notes])

  const pointOf = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect()
    return { x: event.clientX - box.left + left(), y: event.clientY - box.top }
  }
  const show = (active: Gesture) => {
    hold.show({ changed: new Map(active.values) })
    const by = Math.round((velocityAt(active.y, height) - active.from) * 100)
    const [id, last] = [...active.values].at(-1) ?? []
    if (active.together) onTip({ x: active.x - left(), text: `${by > 0 ? '+' : ''}${by}%` })
    else onTip(id && last ? { x: (byId.get(id)?.start ?? 0) * scale - left(), text: `${Math.round(last.velocity * 100)}%` } : null)
  }
  const press = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || event.ctrlKey || readOnly) return
    event.currentTarget.setPointerCapture(event.pointerId)
    const { x, y } = pointOf(event)
    const chosen = new Set(selected)
    const hit = barsAt(notes, chosen, scale, x)
    const together = chosen.size > 1 && hit.some((note) => chosen.has(note.id)) ? notes.filter((note) => chosen.has(note.id)) : null
    const active: Gesture = { together, from: velocityAt(y, height), x, y, values: new Map() }
    holds(together ?? hit)
    if (!together) for (const note of hit) active.values.set(note.id, { velocity: active.from })
    gesture.current = active
    show(active)
  }
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const active = gesture.current
    if (!active) return
    const { x, y } = pointOf(event)
    if (active.together) {
      const by = velocityAt(y, height) - active.from
      for (const note of active.together) active.values.set(note.id, { velocity: within(whole(note.velocity + by), LEAST_VELOCITY, 1) })
    } else {
      const passed = barsPassed(notes, new Set(selected), scale, active.x, x)
      const under = passed.length ? passed : barsAt(notes, new Set(selected), scale, x).map((note) => ({ note, along: 1 }))
      holds(under.map(({ note }) => note))
      for (const { note, along } of under) {
        active.values.delete(note.id)
        active.values.set(note.id, { velocity: velocityAt(active.y + (y - active.y) * along, height) })
      }
    }
    Object.assign(active, { x, y })
    show(active)
  }
  const end = () => {
    premise.letGo()
    gesture.current = null
    onTip(null)
  }
  const release = () => {
    const active = gesture.current
    if (!active) return
    end()
    const changed = [...active.values].flatMap(([id, { velocity }]) => (velocity === byId.get(id)?.velocity ? [] : [{ id, velocity }]))
    const [first] = changed
    if (!first) return hold.show(null)
    player.touch(shown.track?.id ?? null, byId.get(first.id)?.pitch ?? 0, first.velocity)
    void hold.settle({ changed: new Map(active.values) }, run('note.set', { notes: changed }))
  }
  const cancel = () => {
    if (!gesture.current) return false
    end()
    hold.show(null)
    return true
  }
  useEscape(cancel)
  const premise = usePremise(notes, (id) => byId.get(id), cancel)
  // A bar is where its note starts, and as high as that is loud: how long the note is does not matter here.
  const holds = (all: readonly Note[]) => premise.hold(all.map((note) => note.id), ({ start, velocity }) => [start, velocity])

  return (
    <div
      className="music-roll-velocity"
      style={{ height }}
      role="group"
      aria-label={t('notes.velocities')}
      onPointerDown={press}
      onPointerMove={move}
      onPointerUp={release}
      onPointerCancel={() => void cancel()}
      data-testid="music-notes-velocity"
    />
  )
}
