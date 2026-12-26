/** The chosen pattern as a grid of steps, the same notes the piano roll shows: made for drums. */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { useMusic, useView } from '../music'
import { Nothing } from './Nothing'
import { NotesTools } from './NotesTools'
import { StepCell, StepHead, StepName } from './StepParts'
import { within, withValues, type Values } from './lanes'
import { stepOf, placeIn, nameOf, useShown, type Shown } from './shown'
import { cellKey, columnsOf, pitchesOf, stepsOf, type Cell } from './stepGrid'
import { usePreview } from './usePreview'
import { useStepGestures } from './useStepGestures'

const HEAD = 22
const ROW = 22
const [NARROWEST, WIDEST] = [22, 48]
/** Columns further out of sight than this are not there. */
const AROUND = 200

export function Steps() {
  const shown = useShown()
  if (!shown) return <Nothing />
  return (
    <div className="music-notes">
      <NotesTools shown={shown} />
      <StepGrid key={shown.pattern.id} shown={shown} />
    </div>
  )
}

function StepGrid({ shown }: { shown: Shown }) {
  const { player, view, t } = useMusic()
  const { pattern, time, drums } = shown
  const notes = useMemo(() => shown.notes ?? [], [shown.notes])
  const step = stepOf(useView((now) => now.grid))
  const ids = useView((now) => now.notes)
  const selected = useMemo(() => new Set(ids), [ids])
  const scroller = useRef<HTMLDivElement>(null)
  const cells = useRef<HTMLDivElement>(null)
  const lit = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(0)
  const [near, setNear] = useState(0)
  /** Where the Tab key goes: the step that holds this beat, in the row of this pitch. */
  const [place, setPlace] = useState({ start: 0, pitch: -1 })
  const hold = usePreview(shown.notes)

  const names = drums ? 112 : 64
  const columns = useMemo(() => columnsOf(time, pattern.duration, step), [pattern.duration, step, time])
  // A row that has been there stays while the pattern is shown: taking a note away moves nothing.
  const kept = useRef(new Set<number>())
  const pitches = useMemo(() => {
    for (const pitch of pitchesOf(shown, notes)) kept.current.add(pitch)
    return [...kept.current].sort((a, b) => b - a)
  }, [notes, shown])
  const { on, between } = useMemo(() => stepsOf(notes, columns), [columns, notes])
  const wide = within((width - names) / columns.length, NARROWEST, WIDEST)
  const scale = wide / step
  const size = { width: Math.round(pattern.duration * scale), height: pitches.length * ROW }
  // There is always such a cell, whatever the grid and the rows are now, and it is there when it is out of sight.
  const home: Cell = { column: Math.max(0, columns.filter((column) => column.start <= place.start).length - 1), row: Math.max(0, pitches.indexOf(place.pitch)) }
  const seen = useMemo(
    () => columns.map((column, at) => ({ column, at })).filter(({ column, at }) => at === home.column || (column.start * scale < near + width + AROUND && (column.start + step) * scale > near - AROUND)),
    [columns, home.column, near, scale, step, width],
  )

  const cellOf = (event: PointerEvent): Cell => {
    const box = cells.current!.getBoundingClientRect()
    const beat = (event.clientX - box.left) / scale
    let column = 0
    while (column + 1 < columns.length && columns[column + 1]!.start <= beat) column += 1
    return { column, row: within(Math.floor((event.clientY - box.top) / ROW), 0, pitches.length - 1) }
  }
  const gestures = useStepGestures({ shown, columns, pitches, on, hold, cellOf })

  const follow = () => {
    const playing = player.state.get().playing ? placeIn(shown, player.beat()) : null
    if (!lit.current || !scroller.current) return
    const column = playing === null ? undefined : columns.filter((one) => one.start <= playing).at(-1)
    lit.current.style.display = column ? '' : 'none'
    if (!column) return
    const x = column.start * scale
    lit.current.style.transform = `translateX(${x}px)`
    lit.current.style.width = `${column.length * scale}px`
    const { scrollLeft, clientWidth } = scroller.current
    if (view.get().follow && !gestures.busy() && (x < scrollLeft || x + wide > scrollLeft + clientWidth - names)) scroller.current.scrollLeft = x
  }
  const latest = useRef({ follow, toggle: gestures.toggle })
  latest.current = { follow, toggle: gestures.toggle }
  const toggle = useCallback((cell: Cell) => latest.current.toggle(cell), [])
  useLayoutEffect(() => latest.current.follow())
  useEffect(() => player.onFrame(() => latest.current.follow()), [player])

  useLayoutEffect(() => {
    const element = scroller.current
    if (!element) return
    const measure = () => setWidth(element.clientWidth)
    measure()
    const watch = new ResizeObserver(measure)
    watch.observe(element)
    return () => watch.disconnect()
  }, [])

  // First where the notes are; later, a new row above leaves what is in sight where it is.
  const before = useRef<readonly number[] | null>(null)
  useLayoutEffect(() => {
    const element = scroller.current
    if (!element || !shown.notes) return
    if (before.current) {
      const top = Math.floor(element.scrollTop / ROW)
      const now = pitches.indexOf(before.current[top] ?? -1)
      if (now > top) element.scrollTop += (now - top) * ROW
    } else {
      const used = shown.notes.map((note) => pitches.indexOf(note.pitch))
      const middle = used.length ? (Math.min(...used) + Math.max(...used) + 1) / 2 : drums ? pitches.length : pitches.length / 2
      element.scrollTop = middle * ROW - (element.clientHeight - HEAD) / 2
      setPlace({ start: 0, pitch: pitches[Math.min(pitches.length - 1, Math.floor(middle))] ?? -1 })
    }
    before.current = pitches
  }, [drums, pitches, shown.notes])

  const look = useCallback(() => setNear(Math.floor((scroller.current?.scrollLeft ?? 0) / AROUND) * AROUND), [])

  const goTo = (cell: Cell) => {
    const next = { column: within(cell.column, 0, columns.length - 1), row: within(cell.row, 0, pitches.length - 1) }
    const element = scroller.current
    if (element) {
      const [x, y] = [columns[next.column]!.start * scale, next.row * ROW]
      if (x < element.scrollLeft || x + wide > element.scrollLeft + element.clientWidth - names) element.scrollLeft = x - wide
      if (y < element.scrollTop || y + ROW > element.scrollTop + element.clientHeight - HEAD) element.scrollTop = y - ROW
    }
    setPlace({ start: columns[next.column]!.start, pitch: pitches[next.row]! })
    window.requestAnimationFrame(() => cells.current?.querySelector<HTMLElement>('[tabindex="0"]')?.focus({ preventScroll: true }))
  }
  const keyDown = (event: KeyboardEvent) => {
    if (!event.altKey || event.metaKey || event.ctrlKey || !event.key.startsWith('Arrow')) return
    const [along, down] = [Number(event.key === 'ArrowRight') - Number(event.key === 'ArrowLeft'), Number(event.key === 'ArrowDown') - Number(event.key === 'ArrowUp')]
    event.preventDefault()
    event.stopPropagation()
    if (event.shiftKey && down) gestures.nudge(home, -down)
    else goTo({ column: home.column + along, row: home.row + down })
  }

  const { changed, added, gone } = hold.preview ?? {}
  const coming = useMemo(() => new Map((added ?? []).map((note) => [cellKey(note.pitch, note.start), note])), [added])
  const noteIn = (key: string): { note: Values | null; chosen: boolean } => {
    const held = on.get(key)?.at(-1)
    if (!held || gone?.has(held.id)) return { note: coming.get(key) ?? null, chosen: false }
    return { note: withValues(held, changed?.get(held.id)), chosen: selected.has(held.id) }
  }
  const label = (pitch: number, start: number) => t('notes.step', { pitch: nameOf(shown, pitch), at: time.place(start) })
  return (
    <div ref={scroller} className="music-steps" onScroll={look} data-testid="music-steps-scroll">
      <div className="music-steps-size" style={{ width: names + size.width, gridTemplate: `${HEAD}px ${size.height}px / ${names}px ${size.width}px 1fr` }}>
        <span className="music-steps-corner" />
        <StepHead columns={seen} scale={scale} beats={shown.beat * scale > 30} time={time} />
        <div className="music-steps-names">
          {pitches.map((pitch) => (
            <StepName key={pitch} pitch={pitch} name={nameOf(shown, pitch)} track={shown.track?.id ?? null} height={ROW} />
          ))}
        </div>
        <div
          ref={cells}
          className="music-steps-cells"
          role="group"
          aria-label={t('notes.steps', { name: pattern.name })}
          tabIndex={-1}
          style={{ ['--step' as string]: shown.colour }}
          // A press leaves the focus on the grid, so that Space plays instead of pressing the step again.
          onMouseDown={(event) => {
            event.preventDefault()
            event.currentTarget.focus({ preventScroll: true })
          }}
          onKeyDown={keyDown}
          {...gestures.handlers}
          data-testid="music-steps-grid"
          data-pattern={pattern.id}
          data-columns={columns.length}
          data-count={notes.length}
        >
          {pitches.map((pitch, row) =>
            seen.map(({ column, at }) => {
              const { note, chosen } = noteIn(cellKey(pitch, column.start))
              return (
                <StepCell
                  key={`${pitch}:${at}`}
                  pitch={pitch}
                  at={at}
                  row={row}
                  left={column.start * scale}
                  top={row * ROW}
                  width={column.length * scale}
                  height={ROW}
                  shaded={column.shaded}
                  opens={column.bar ? 'bar' : column.opensBeat ? 'beat' : undefined}
                  velocity={note?.velocity ?? 0}
                  tail={note && !drums ? Math.max(0, note.duration - column.length) * scale : 0}
                  muted={note?.muted ?? false}
                  chosen={chosen}
                  label={label(pitch, column.start)}
                  home={home.column === at && home.row === row}
                  toggle={toggle}
                />
              )
            }),
          )}
          {between.map((note) =>
            gone?.has(note.id) ? null : (
              <span
                key={note.id}
                className="music-steps-between"
                style={{ left: note.start * scale, top: pitches.indexOf(note.pitch) * ROW }}
                data-between={note.id}
              />
            ),
          )}
          <div ref={lit} className="music-steps-lit" style={{ display: 'none' }} data-testid="music-steps-playing" />
        </div>
      </div>
    </div>
  )
}
