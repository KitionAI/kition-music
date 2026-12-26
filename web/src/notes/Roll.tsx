/** The piano roll: keys, ruler, notes and velocities in one drawing, with a place for the pointer over each. */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from 'react'
import { useMusic, useView } from '../music'
import { useHeldKeys } from '../player/heldKeys'
import { useStore } from '../view/store'
import { NoteList, elementOf } from './NoteList'
import { NoteMenu } from './NoteMenu'
import { VelocityLane } from './VelocityLane'
import { RULER, draw, type Scene } from './draw'
import { useInks } from './inks'
import { PITCHES, neighbour, noteAt, pitchAt, spanOf, topOf, widthOf } from './lanes'
import { ROW, drawn, fitting, roll, rowWithin, scaleWithin } from './settings'
import { beatOfPlace, placeIn, type Shown } from './shown'
import { useNoteGestures } from './useNoteGestures'
import { usePreview } from './usePreview'

/** Notes further out of sight than this have no element. */
const AROUND = 200

export function Roll({ shown }: { shown: Shown }) {
  const music = useMusic()
  const { player, view, t } = music
  const { pattern, drums } = shown
  const notes = useMemo(() => shown.notes ?? [], [shown.notes])
  const grid = useView((now) => now.grid)
  const ids = useView((now) => now.notes)
  const selected = useMemo(() => new Set(ids), [ids])
  const inks = useInks()
  const scroller = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const area = useRef<HTMLDivElement>(null)
  const layer = useRef<HTMLDivElement>(null)
  const line = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState({ width: 0, height: 0 })
  /** Which part is in sight, roughly: the notes near it have elements. */
  const [near, setNear] = useState({ x: 0, y: 0 })
  const [hovered, setHovered] = useState<number | null>(null)
  const held = useHeldKeys(player, shown.track?.id ?? null)
  const pressed = held.down.at(-1) ?? null
  const [velocityTip, setVelocityTip] = useState<{ x: number; text: string } | null>(null)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const hold = usePreview(shown.notes)

  const keys = drums ? 92 : 52
  const lane = size.height < 200 ? 44 : 60
  const [wide, high] = [Math.max(1, size.width - keys), Math.max(1, size.height - RULER - lane)]
  const scale = useStore(roll, (now) => now.scale) ?? fitting(wide, pattern.duration)
  const row = useStore(roll, (now) => now.row) ?? (drums ? ROW + 2 : ROW)
  const extent = useMemo(() => notes.reduce((end, note) => Math.max(end, note.start < pattern.duration ? 0 : note.start + note.duration), pattern.duration), [notes, pattern.duration])
  const lanes = useMemo(() => ({ scale, row }), [row, scale])
  const content = Math.max(wide, Math.ceil(extent * scale))

  const gestures = useNoteGestures({ shown, lanes, grid, hold, area, scroller, onHover: setHovered })
  const scrolled = () => ({ left: scroller.current?.scrollLeft ?? 0, top: scroller.current?.scrollTop ?? 0 })

  const follow = () => {
    const place = placeIn(shown, player.beat())
    if (!line.current || !scroller.current) return
    const x = place === null ? -1 : place * scale - scroller.current.scrollLeft
    line.current.style.display = x < 0 || x > wide ? 'none' : ''
    line.current.style.transform = `translateX(${Math.round(x)}px)`
    line.current.dataset.place = place === null ? '' : String(Math.round(place))
    // Turns the page while the song plays on.
    if (place !== null && (x < 0 || x > wide) && player.state.get().playing && view.get().follow && !gestures.busy()) scroller.current.scrollLeft = place * scale - 24
  }
  const paint = () => {
    if (!canvas.current || !size.width) return
    const { left, top } = scrolled()
    const scene: Scene = {
      frame: { ...lanes, width: size.width, height: size.height, keys, lane, left, top },
      shown,
      grid,
      selected,
      preview: hold.preview,
      marquee: gestures.marquee,
      pressed,
      hovered,
      tip: gestures.tip ?? (velocityTip ? { x: velocityTip.x + keys, y: size.height - lane + 26, text: velocityTip.text } : null),
    }
    draw(canvas.current, inks, scene)
    if (layer.current) layer.current.style.transform = `translate(${-left}px, ${-top}px)`
    follow()
  }
  const latest = useRef({ paint, follow })
  latest.current = { paint, follow }

  useLayoutEffect(() => {
    const element = scroller.current
    if (!element) return
    const measure = () => setSize({ width: element.clientWidth, height: element.clientHeight })
    measure()
    const watch = new ResizeObserver(measure)
    watch.observe(element)
    return () => watch.disconnect()
  }, [])

  // Another scale or height of rows keeps the place under `anchor`, else the middle, where it is.
  const anchor = useRef<{ x: number; y: number } | null>(null)
  const last = useRef(lanes)
  useLayoutEffect(() => {
    const [element, before] = [scroller.current, last.current]
    last.current = lanes
    Object.assign(drawn, lanes)
    if (!element || before === lanes) return
    const { x, y } = anchor.current ?? { x: wide / 2, y: high / 2 }
    anchor.current = null
    if (roll.get().scale === null) element.scrollLeft = 0
    else if (before.scale !== lanes.scale) element.scrollLeft = ((element.scrollLeft + x) / before.scale) * lanes.scale - x
    if (before.row !== lanes.row) element.scrollTop = ((element.scrollTop + y) / before.row) * lanes.row - y
  }, [high, lanes, wide])

  // A pattern is first shown where its notes are; an empty one where its instrument is played most.
  const placed = useRef<string | null>(null)
  useLayoutEffect(() => {
    if (!scroller.current || !size.height || !shown.notes || placed.current === pattern.id) return
    placed.current = pattern.id
    const { low, high: top } = spanOf(shown.notes)
    const middle = shown.notes.length ? (low + top) / 2 : drums ? shown.lowest + 4 : Math.max(shown.lowest, Math.min(shown.highest, 60))
    scroller.current.scrollTop = topOf(middle, row) + row / 2 - high / 2
    scroller.current.scrollLeft = 0
  }, [drums, high, pattern.id, row, shown, size.height])

  useLayoutEffect(() => latest.current.paint())
  useEffect(() => player.onFrame(() => latest.current.follow()), [player])

  const look = useCallback(() => {
    const [x, y] = [Math.floor((scroller.current?.scrollLeft ?? 0) / AROUND) * AROUND, Math.floor((scroller.current?.scrollTop ?? 0) / AROUND) * AROUND]
    setNear((was) => (was.x === x && was.y === y ? was : { x, y }))
    latest.current.paint()
  }, [])
  const listed = useMemo(
    () =>
      notes.filter((note) => {
        const [x, y] = [note.start * scale, topOf(note.pitch, row)]
        return x < near.x + wide + 2 * AROUND && x + widthOf(note, scale) > near.x - AROUND && y < near.y + high + 2 * AROUND && y + row > near.y - AROUND
      }),
    [high, near, notes, row, scale, wide],
  )

  // Not passive, or the browser would zoom the page.
  useEffect(() => {
    const element = scroller.current
    if (!element) return
    const wheel = (event: WheelEvent) => {
      if (!event.metaKey && !event.ctrlKey) return
      event.preventDefault()
      event.stopPropagation()
      const box = area.current?.getBoundingClientRect()
      const factor = Math.exp(-Math.max(-60, Math.min(60, event.deltaY || event.deltaX)) * 0.01)
      anchor.current = { x: event.clientX - (box?.left ?? 0), y: event.clientY - (box?.top ?? 0) }
      if (event.altKey) roll.set({ row: rowWithin(drawn.row * factor) })
      else roll.set({ scale: scaleWithin(drawn.scale * factor) })
    }
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  }, [])

  /** Brings a note into sight. */
  const reveal = (id: string | undefined) => {
    const note = notes.find((one) => one.id === id)
    const element = scroller.current
    if (!note || !element) return
    const [x, y] = [note.start * scale, topOf(note.pitch, row)]
    if (x < element.scrollLeft || x > element.scrollLeft + wide - 12) element.scrollLeft = x - wide / 3
    if (y < element.scrollTop || y + row > element.scrollTop + high) element.scrollTop = y - high / 2
  }
  // Notes moved with the keys stay in sight.
  const keyed = useRef(false)
  useLayoutEffect(() => {
    if (keyed.current) reveal(view.get().notes[0])
    keyed.current = false
  }, [notes])
  const keyDown = (event: KeyboardEvent) => {
    if (!event.key.startsWith('Arrow')) return
    keyed.current = true
    if (!event.altKey || event.metaKey || event.ctrlKey) return
    event.preventDefault()
    event.stopPropagation()
    const [along, up] = [Number(event.key === 'ArrowRight') - Number(event.key === 'ArrowLeft'), Number(event.key === 'ArrowUp') - Number(event.key === 'ArrowDown')]
    const next = neighbour(notes, ids.at(-1) ?? null, along, up)
    if (!next) return
    view.set({ notes: [next.id] })
    player.touch(shown.track?.id ?? null, next.pitch, next.velocity)
    reveal(next.id)
  }

  const openMenu = (event: MouseEvent) => {
    event.preventDefault()
    event.stopPropagation()
    if (gestures.busy()) return
    const at = gestures.pointOf(event)
    const hit = noteAt(notes, lanes, at.x, at.y)
    if (hit && !selected.has(hit.note.id)) view.set({ notes: [hit.note.id] })
    setMenu({ x: event.clientX, y: event.clientY })
  }

  const playKey = (event: PointerEvent<HTMLDivElement>) => held.press(event.pointerId, pitchAt(event.clientY - event.currentTarget.getBoundingClientRect().top + scrolled().top, row))
  const releaseKey = ({ pointerId }: PointerEvent) => held.letGo(pointerId)
  const seek = (event: PointerEvent<HTMLDivElement>) => {
    const x = event.clientX - event.currentTarget.getBoundingClientRect().left + scrolled().left
    const place = Math.round(Math.max(0, Math.min(pattern.duration - 1, x / scale)))
    const beat = beatOfPlace(shown, place, player.beat())
    if (beat !== null) player.seek(beat)
  }

  const active = ids.at(-1)
  return (
    <div className="music-roll" onContextMenu={(event) => event.preventDefault()}>
      <canvas ref={canvas} className="music-roll-canvas" style={{ width: size.width, height: size.height }} aria-hidden="true" />
      <div ref={scroller} className="music-roll-scroll" onScroll={look} data-testid="music-notes-scroll" data-scale={scale} data-row={row}>
        <div style={{ width: keys + content, height: RULER + PITCHES * row + lane }}>
          <div className="music-roll-view" style={{ width: size.width, height: size.height, gridTemplate: `${RULER}px 1fr ${lane}px / ${keys}px 1fr` }}>
            <span />
            <div
              className="music-roll-ruler"
              onPointerDown={(event) => {
                if (event.button !== 0) return
                event.currentTarget.setPointerCapture(event.pointerId)
                seek(event)
              }}
              onPointerMove={(event) => event.buttons & 1 && seek(event)}
              data-testid="music-notes-ruler"
            />
            <div
              className="music-roll-keys"
              role="group"
              aria-label={t('notes.keys')}
              onPointerDown={(event) => {
                if (event.button !== 0) return
                event.currentTarget.setPointerCapture(event.pointerId)
                playKey(event)
              }}
              onPointerMove={(event) => held.holds(event.pointerId) && playKey(event)}
              onPointerUp={releaseKey}
              onLostPointerCapture={releaseKey}
              data-testid="music-notes-keys"
              data-pressed={pressed ?? undefined}
            />
            <div
              ref={area}
              className="music-roll-grid"
              role="listbox"
              aria-multiselectable="true"
              aria-label={t('notes.grid', { name: pattern.name })}
              aria-activedescendant={active && listed.some((note) => note.id === active) ? elementOf(active) : undefined}
              tabIndex={0}
              onKeyDown={keyDown}
              onContextMenu={openMenu}
              {...gestures.handlers}
              data-testid="music-notes-grid"
              data-pattern={pattern.id}
              data-count={notes.length}
            >
              <div ref={layer} className="music-roll-layer">
                <NoteList shown={shown} notes={listed} selected={selected} scale={scale} row={row} />
              </div>
            </div>
            <span className="music-roll-caption">{t('notes.velocity')}</span>
            <VelocityLane shown={shown} scale={scale} height={lane} hold={hold} left={() => scrolled().left} onTip={setVelocityTip} />
            <div ref={line} className="music-roll-playhead" style={{ left: keys, display: 'none' }} data-testid="music-notes-playhead" />
          </div>
        </div>
      </div>
      {menu ? <NoteMenu shown={shown} at={menu} onClose={() => setMenu(null)} /> : null}
    </div>
  )
}
