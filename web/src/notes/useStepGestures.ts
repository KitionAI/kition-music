/** What the pointer does to steps: set or clear one, paint or erase a run, change how hard a step is hit. */
import { useRef, type PointerEvent } from 'react'
import { isMac } from '@kition/base/editor'
import { useMusic } from '../music'
import type { Note } from '../song/notes'
import type { Values } from './lanes'
import { addNotes } from '../view/actions'
import { usePremise } from '../view/premise'
import { VELOCITY } from './settings'
import type { Shown } from './shown'
import { cellKey, cellsBetween, louder, type Cell, type Column } from './stepGrid'
import { LATEST, useEscape, type usePreview } from './usePreview'

type Gesture =
  | { kind: 'paint'; last: Cell; added: Map<string, Values> }
  | { kind: 'erase'; last: Cell; gone: Set<Note>; keys: Set<string> }
  | { kind: 'velocity'; y: number; held: readonly Note[]; /** The louder ones: their velocities. */ changed: readonly { id: string; velocity: number }[] }

export function useStepGestures({ shown, columns, pitches, on, hold, cellOf }: {
  shown: Shown
  columns: readonly Column[]
  pitches: readonly number[]
  on: ReadonlyMap<string, readonly Note[]>
  hold: ReturnType<typeof usePreview>
  cellOf: (event: PointerEvent) => Cell
}) {
  const music = useMusic()
  const { run, player, readOnly } = music
  const gesture = useRef<Gesture | null>(null)
  const track = shown.track?.id ?? null

  const newAt = ({ column, row }: Cell): Values | null => {
    const [step, pitch] = [columns[column], pitches[row]]
    return step && pitch !== undefined ? { start: step.start, duration: step.length, pitch, velocity: VELOCITY, muted: false } : null
  }
  /** The steps a command is setting (`true`) or clearing, until the notes say so: they take no other press. */
  const sent = useRef(new Map<string, boolean>())
  const busy = (key: string) => {
    if (sent.current.get(key) === on.has(key)) sent.current.delete(key)
    return sent.current.has(key)
  }
  const send = async (keys: readonly string[], sets: boolean, done: Promise<unknown>) => {
    for (const key of keys) sent.current.set(key, sets)
    const clear = () => keys.forEach((key) => sent.current.delete(key))
    const answer = await done
    if (answer === null) clear()
    else window.setTimeout(clear, LATEST)
    return answer
  }
  const keysOf = (notes: readonly Values[]) => notes.map((note) => cellKey(note.pitch, note.start))
  const add = (notes: readonly Values[]) => send(keysOf(notes), true, addNotes(music, shown.pattern.id, notes))
  const idsOf = (notes: readonly Note[]) => notes.map((note) => note.id)
  const erase = (notes: readonly Note[], keys: readonly string[]) => hold.settle({ gone: new Set(idsOf(notes)) }, send(keys, false, run('edit.delete', { ids: idsOf(notes) })))

  const reach = (cell: Cell) => {
    const active = gesture.current
    const note = newAt(cell)
    if (!active || !note || active.kind === 'velocity') return
    const key = cellKey(note.pitch, note.start)
    if (busy(key)) return
    if (active.kind === 'paint') {
      if (on.has(key) || active.added.has(key)) return
      active.added.set(key, note)
      player.touch(track, note.pitch, note.velocity)
    } else {
      for (const held of on.get(key) ?? []) active.gone.add(held)
      active.keys.add(key)
    }
    premise.hold([key], idsOf)
  }
  const velocitiesOf = (notes: readonly { id: string; velocity: number }[]) => new Map(notes.map(({ id, velocity }) => [id, { velocity }]))
  const show = (active: Gesture) => {
    if (active.kind === 'paint') hold.show({ added: [...active.added.values()] })
    else if (active.kind === 'erase') hold.show({ gone: new Set(idsOf([...active.gone])) })
    else hold.show({ changed: velocitiesOf(active.changed) })
  }

  const press = (event: PointerEvent<HTMLDivElement>) => {
    if (readOnly || event.button !== 0 || (isMac() && event.ctrlKey) || gesture.current) return
    const cell = cellOf(event)
    const note = newAt(cell)
    if (!note || busy(cellKey(note.pitch, note.start))) return
    event.currentTarget.setPointerCapture(event.pointerId)
    const held = on.get(cellKey(note.pitch, note.start))
    if (event.altKey) {
      if (!held) return
      premise.hold([cellKey(note.pitch, note.start)], (all) => all.map(({ id, velocity }) => [id, velocity]))
      gesture.current = { kind: 'velocity', y: event.clientY, held, changed: held }
    } else {
      gesture.current = held ? { kind: 'erase', last: cell, gone: new Set(), keys: new Set() } : { kind: 'paint', last: cell, added: new Map() }
      reach(cell)
    }
    show(gesture.current)
  }
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const active = gesture.current
    if (!active) return
    if (active.kind === 'velocity') active.changed = active.held.map(({ id, velocity }) => ({ id, velocity: louder(velocity, active.y - event.clientY) }))
    else {
      const cell = cellOf(event)
      if (cell.column === active.last.column && cell.row === active.last.row) return
      for (const one of cellsBetween(active.last, cell)) reach(one)
      active.last = cell
    }
    show(active)
  }
  const release = () => {
    const active = gesture.current
    premise.letGo()
    gesture.current = null
    if (!active) return
    if (active.kind === 'paint') {
      const added = [...active.added.values()]
      if (added.length) void hold.settle({ added }, add(added))
    } else if (active.kind === 'erase') {
      if (active.gone.size) void erase([...active.gone], [...active.keys])
    } else {
      const changed = active.changed.filter((note, at) => note.velocity !== active.held[at]!.velocity)
      const [first] = changed
      if (!first) return hold.show(null)
      player.touch(track, active.held[0]!.pitch, first.velocity)
      void hold.settle({ changed: velocitiesOf(changed) }, run('note.set', { notes: changed.map(({ id, velocity }) => ({ id, velocity })) }))
    }
  }
  const cancel = () => {
    if (!gesture.current) return false
    premise.letGo()
    gesture.current = null
    hold.show(null)
    return true
  }
  useEscape(cancel)
  // Each cell it changes, with the notes in it: one that is painted has none. How loud they are matters only to what changes that.
  const premise = usePremise(on, (key) => on.get(key), cancel)

  /** The keys' way: one step on or off, or hit harder or softer. */
  const toggle = (cell: Cell) => {
    const note = newAt(cell)
    if (!note || readOnly) return
    const key = cellKey(note.pitch, note.start)
    if (busy(key)) return
    const held = on.get(key)
    if (held) void erase(held, [key])
    else {
      player.touch(track, note.pitch, note.velocity)
      void add([note])
    }
  }
  const nudge = (cell: Cell, by: number) => {
    const note = newAt(cell)
    const held = note && on.get(cellKey(note.pitch, note.start))
    if (held && !readOnly) void run('note.set', { notes: held.map(({ id, velocity }) => ({ id, velocity: louder(velocity, by * 12) })) })
  }

  return { busy: () => gesture.current !== null, toggle, nudge, handlers: { onPointerDown: press, onPointerMove: move, onPointerUp: release, onPointerCancel: () => void cancel() } }
}
