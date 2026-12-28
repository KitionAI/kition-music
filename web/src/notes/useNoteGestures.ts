/** What the pointer does to notes: select, draw, move, copy, lengthen. One command when it lets go. */
import { useEffect, useMemo, useRef, useState, type PointerEvent, type RefObject } from 'react'
import { isMac } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import type { Note } from '../song/notes'
import { snapped } from '../song/time'
import { addNotes } from '../view/actions'
import { usePremise } from '../view/premise'
import { boxOf, cellAt, growBy, grown, moveBy, noteAt, notesIn, pitchAt, type Box, type Lanes, type Preview, type Values } from './lanes'
import { VELOCITY, roll } from './settings'
import { beatsOf, nameOf, stepOf, type Shown } from './shown'
import { useEscape, type usePreview } from './usePreview'

type Point = { x: number; y: number }
type Gesture =
  | { kind: 'move'; at: Point; grabbed: Note; held: readonly Note[]; /** Chosen alone when the pointer never moves. */ alone: boolean; moved: boolean; startBy: number; pitchBy: number; copy: boolean }
  | { kind: 'grow'; at: Point; grabbed: Note; held: readonly Note[]; by: number; /** The grid it keeps to, none while Cmd is held. */ step: number }
  | { kind: 'draw'; at: Point; note: Values }
  | { kind: 'marquee'; at: Point; before: readonly string[] }
/** The part of a pointer event a gesture needs, kept for when the view scrolls under a pointer at rest. */
type Pointer = { clientX: number; clientY: number; altKey: boolean; metaKey: boolean; ctrlKey: boolean }

const NONE: readonly Note[] = []
const TWICE_MS = 400
/** A press that moves less than this is a press. */
const STILL = 3

export function useNoteGestures({ shown, lanes, grid, hold, area, scroller, onHover }: {
  shown: Shown
  lanes: Lanes
  grid: number
  hold: ReturnType<typeof usePreview>
  area: RefObject<HTMLDivElement | null>
  scroller: RefObject<HTMLDivElement | null>
  onHover: (pitch: number | null) => void
}) {
  const music = useMusic()
  const { view, player, run, readOnly } = music
  const { pattern, time, track } = shown
  const notes = shown.notes ?? NONE
  const selected = useView((now) => now.notes)
  const gesture = useRef<Gesture | null>(null)
  const pointer = useRef<Pointer | null>(null)
  const before = useRef<(Point & { time: number }) | null>(null)
  const [marquee, setMarquee] = useState<Box | null>(null)
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null)

  const pointOf = ({ clientX, clientY }: Pointer): Point => {
    const box = area.current?.getBoundingClientRect()
    return { x: clientX - (box?.left ?? 0) + (scroller.current?.scrollLeft ?? 0), y: clientY - (box?.top ?? 0) + (scroller.current?.scrollTop ?? 0) }
  }
  const byId = useMemo(() => new Map(notes.map((note) => [note.id, note])), [notes])
  const chosen = (ids: readonly string[]) => {
    const wanted = new Set(ids)
    return notes.filter((note) => wanted.has(note.id))
  }
  const sound = (pitch: number, velocity: number) => player.touch(track?.id ?? null, pitch, velocity)
  const say = ({ clientX, clientY }: Pointer, text: string) => {
    const box = scroller.current?.getBoundingClientRect()
    setTip({ x: clientX - (box?.left ?? 0), y: clientY - (box?.top ?? 0), text })
  }

  type Move = Gesture & { kind: 'move' }
  const goes = (note: Note, { startBy, pitchBy }: Move) => ({ start: note.start + startBy, pitch: note.pitch + pitchBy })
  const movedOf = (active: Move) => new Map(active.held.map((note) => [note.id, goes(note, active)]))
  /** Copies are of the notes as they are now: somebody else may have changed what the drag has nothing to do with. */
  const copies = (active: Move) => active.held.map((note) => ({ ...(byId.get(note.id) ?? note), ...goes(note, active) }))

  const update = (now: Pointer) => {
    const active = gesture.current
    if (!active) return
    const to = pointOf(now)
    const beats = (to.x - active.at.x) / lanes.scale
    const step = now.metaKey || now.ctrlKey ? 0 : grid
    if (active.kind === 'move') {
      active.moved ||= Math.hypot(to.x - active.at.x, to.y - active.at.y) > STILL
      if (!active.moved) return
      const { startBy, pitchBy } = moveBy(active.held, active.grabbed, beats, pitchAt(to.y, lanes.row) - pitchAt(active.at.y, lanes.row), time, step, pattern.duration)
      if (pitchBy !== active.pitchBy) sound(active.grabbed.pitch + pitchBy, active.grabbed.velocity)
      Object.assign(active, { startBy, pitchBy, copy: now.altKey })
      hold.show(now.altKey ? { added: copies(active) } : { changed: movedOf(active) })
      say(now, `${nameOf(shown, active.grabbed.pitch + pitchBy)} · ${time.place(active.grabbed.start + startBy)}`)
    } else if (active.kind === 'grow') {
      Object.assign(active, { by: growBy(active.grabbed, beats, time, step, pattern.duration), step })
      hold.show({ changed: new Map(active.held.map((note) => [note.id, { duration: grown(note, active.by, step) }])) })
      say(now, beatsOf(shown, grown(active.grabbed, active.by, step)))
    } else if (active.kind === 'draw') {
      const { note } = active
      if (Math.abs(to.x - active.at.x) > STILL) {
        const least = stepOf(step)
        const end = step ? snapped(time, to.x / lanes.scale + step / 2, step) : to.x / lanes.scale
        active.note = { ...note, duration: Math.round(Math.max(Math.min(least, pattern.duration - note.start), Math.min(end, pattern.duration) - note.start)) }
      }
      hold.show({ added: [active.note] })
      say(now, `${nameOf(shown, note.pitch)} · ${beatsOf(shown, active.note.duration)}`)
    } else {
      const box = boxOf(active.at, to)
      setMarquee(box)
      view.set({ notes: [...new Set([...active.before, ...notesIn(notes, lanes, box)])] })
    }
  }
  const latest = useRef(update)
  latest.current = update

  const end = () => {
    premise.letGo()
    gesture.current = null
    pointer.current = null
    setMarquee(null)
    setTip(null)
  }
  const add = (all: readonly Values[]) => addNotes(music, pattern.id, all)

  const press = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || (isMac() && event.ctrlKey) || gesture.current) return
    event.currentTarget.setPointerCapture(event.pointerId)
    const at = pointOf(event)
    const hit = noteAt(notes, lanes, at.x, at.y)
    const adding = event.shiftKey || event.metaKey || event.ctrlKey
    const last = before.current
    const twice = !hit && last !== null && event.timeStamp - last.time < TWICE_MS && Math.hypot(at.x - last.x, at.y - last.y) < 5
    before.current = hit || twice ? null : { ...at, time: event.timeStamp }
    if (hit) {
      const was = selected.includes(hit.note.id)
      const ids = adding ? (was ? selected.filter((id) => id !== hit.note.id) : [...selected, hit.note.id]) : was ? selected : [hit.note.id]
      view.set({ notes: ids })
      if (adding && was) return
      sound(hit.note.pitch, hit.note.velocity)
      if (readOnly) return
      const held = chosen(ids)
      // What the drag has nothing to do with, as its velocity, may change meanwhile.
      if (hit.end) premise.hold(ids, ({ start, duration }) => [start, duration])
      else premise.hold(ids, ({ start, pitch }) => [start, pitch])
      gesture.current = hit.end
        ? { kind: 'grow', at, grabbed: hit.note, held, by: 0, step: grid }
        : { kind: 'move', at, grabbed: hit.note, held, alone: !adding && was, moved: false, startBy: 0, pitchBy: 0, copy: false }
      return
    }
    const start = cellAt(time, at.x / lanes.scale, grid)
    if (!readOnly && (twice || roll.get().tool === 'pencil') && start < pattern.duration) {
      const duration = Math.min(roll.get().length || stepOf(grid), pattern.duration - start)
      const note = { start, duration, pitch: pitchAt(at.y, lanes.row), velocity: VELOCITY, muted: false }
      premise.hold([pattern.id], () => true)
      gesture.current = { kind: 'draw', at, note }
      view.set({ notes: [] })
      hold.show({ added: [note] })
      sound(note.pitch, note.velocity)
      return
    }
    if (!adding) view.set({ notes: [] })
    gesture.current = { kind: 'marquee', at, before: adding ? selected : [] }
  }

  const move = (event: PointerEvent<HTMLDivElement>) => {
    if (gesture.current) {
      const { clientX, clientY, altKey, metaKey, ctrlKey } = event
      pointer.current = { clientX, clientY, altKey, metaKey, ctrlKey }
      update(event)
      return
    }
    const at = pointOf(event)
    onHover(pitchAt(at.y, lanes.row))
    const hit = noteAt(notes, lanes, at.x, at.y)
    event.currentTarget.style.cursor = hit ? (hit.end && !readOnly ? 'ew-resize' : 'default') : roll.get().tool === 'pencil' && !readOnly ? 'crosshair' : 'default'
  }

  const release = () => {
    const active = gesture.current
    if (!active) return
    end()
    if (active.kind === 'draw') {
      roll.set({ length: active.note.duration })
      void hold.settle({ added: [active.note] }, add([active.note]))
    } else if (active.kind === 'move') {
      const { startBy, pitchBy, held, grabbed, copy } = active
      if (!active.moved && active.alone) view.set({ notes: [grabbed.id] })
      if (!startBy && !pitchBy) return hold.show(null)
      const made = copies(active)
      if (copy) void hold.settle({ added: made }, add(made))
      else void hold.settle({ changed: movedOf(active) }, run('note.move', { ids: held.map((note) => note.id), ...(startBy ? { startBy } : {}), ...(pitchBy ? { pitchBy } : {}) }))
    } else if (active.kind === 'grow') {
      const changed = active.held.map((note) => ({ id: note.id, was: note.duration, duration: grown(note, active.by, active.step) })).filter(({ was, duration }) => was !== duration)
      if (!changed.length) return hold.show(null)
      roll.set({ length: grown(active.grabbed, active.by, active.step) })
      void hold.settle({ changed: new Map(changed.map(({ id, duration }) => [id, { duration }])) }, run('note.set', { notes: changed.map(({ id, duration }) => ({ id, duration })) }))
    }
  }

  const cancel = () => {
    const active = gesture.current
    if (!active) return false
    if (active.kind === 'marquee') view.set({ notes: active.before })
    end()
    hold.show(null)
    return true
  }
  useEscape(cancel)
  // A note that is drawn holds no other, only the pattern it goes into.
  const premise = usePremise<Partial<Note>>(notes, (id) => byId.get(id) ?? (id === pattern.id ? {} : undefined), cancel)

  // While the pointer is held outside the grid, the grid scrolls towards it.
  useEffect(() => {
    let frame = 0
    const look = () => {
      frame = requestAnimationFrame(look)
      const now = pointer.current
      const [box, view] = [area.current?.getBoundingClientRect(), scroller.current]
      if (!now || !box || !view) return
      const past = (at: number, low: number, high: number) => Math.max(-14, Math.min(14, (at < low ? at - low : at > high ? at - high : 0) / 3))
      const [x, y] = [past(now.clientX, box.left, box.right), past(now.clientY, box.top, box.bottom)]
      if (!x && !y) return
      view.scrollBy(x, y)
      latest.current(now)
    }
    frame = requestAnimationFrame(look)
    return () => cancelAnimationFrame(frame)
  }, [area, scroller])

  return {
    marquee,
    tip,
    busy: () => gesture.current !== null,
    pointOf,
    handlers: { onPointerDown: press, onPointerMove: move, onPointerUp: release, onPointerCancel: () => void cancel(), onPointerLeave: () => onHover(null) },
  }
}
