/** The lane: bars on top, the value scale at the left, the curve as it is played and its keys to drag. */
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from 'react'
import type { ContextMenuPoint } from '@kition/base/editor'
import { useMusic } from '../music'
import type { Key } from '../song/model'
import { snapped } from '../song/time'
import { usePremise } from '../view/premise'
import { curvePath } from './curve'
import { moved, raised, withKey, withoutKeys } from './keys'
import type { LaneWindow } from './laneWindow'
import type { Target } from './targets'

type LaneProps = {
  target: Target
  /** The keys as a gesture has them now. */
  keys: readonly Key[]
  chosen: ReadonlySet<number>
  onChoose: (chosen: ReadonlySet<number>) => void
  /** Shows keys without making them so; `null` goes back. */
  onPreview: (keys: readonly Key[] | null) => void
  onPut: (keys: readonly Key[]) => void
  onMenu: (at: ContextMenuPoint) => void
  view: LaneWindow
  colour: string
}

/** Room over and under the scale, so that a key at its end is whole. */
const PAD = 10
/** A press that moves less is no drag. */
const SLOP = 3
const LINE_GAP = 12
const LABEL_GAP = 44

type Drag = { x: number; y: number; moves: boolean } & ({ kind: 'keys'; index: number; from: readonly Key[]; chosen: ReadonlySet<number>; now: readonly Key[] } | { kind: 'box' })

export function Lane({ target, keys, chosen, onChoose, onPreview, onPut, onMenu, view, colour }: LaneProps) {
  const { time, player, view: editor, readOnly, t } = useMusic()
  const svg = useRef<SVGSVGElement>(null)
  const head = useRef<HTMLDivElement>(null)
  const drag = useRef<Drag | null>(null)
  const keyed = useRef(false)
  /** While the pointer is down it chooses, not the focus it brings. */
  const pressing = useRef(false)
  const [box, setBox] = useState<{ x: number; y: number; w: number; h: number } | null>(null)
  const { width, height, x } = view
  const tall = Math.max(1, height - 2 * PAD)
  const y = (value: number) => PAD + (1 - target.travel.place(value)) * tall
  const lines = useMemo(() => time.lines(view.from, view.from + width * view.scale, LINE_GAP * view.scale), [time, view.from, view.scale, width])
  const flat = keys.length === 0
  const path = flat ? `M0 ${y(target.value)}L${width} ${y(target.value)}` : curvePath(keys, x, y, width)

  useEffect(
    () =>
      player.onFrame(() => {
        if (!head.current) return
        const at = x(player.beat())
        head.current.style.transform = `translateX(${at.toFixed(1)}px)`
        head.current.hidden = at < 0 || at > width
      }),
    [player, width, x],
  )

  const place = (event: MouseEvent) => {
    const { left, top } = svg.current!.getBoundingClientRect()
    return { px: event.clientX - left, py: event.clientY - top }
  }
  const grid = (event: MouseEvent) => (event.altKey ? 0 : editor.get().grid)
  const keyAt = (event: MouseEvent) => {
    const index = event.target instanceof Element ? event.target.closest<SVGElement>('[data-key]')?.dataset.key : undefined
    return index === undefined ? null : Number(index)
  }

  const callOff = () => {
    pressing.current = false
    premise.letGo()
    if (drag.current?.kind === 'keys' && drag.current.moves) onPreview(null)
    drag.current = null
    setBox(null)
  }
  // It begins from the keys that are shown: what was put a moment ago may not be in the song yet.
  const premise = usePremise(target.keys, () => (drag.current ? target.keys : keys), callOff)
  const down = (event: PointerEvent<SVGSVGElement>) => {
    if (event.button !== 0) return
    pressing.current = true
    const { px, py } = place(event)
    const index = keyAt(event)
    event.currentTarget.setPointerCapture(event.pointerId)
    if (index === null) {
      if (!event.shiftKey) onChoose(new Set())
      drag.current = { kind: 'box', x: px, y: py, moves: false }
      return
    }
    const adds = event.shiftKey || event.metaKey || event.ctrlKey
    const next = new Set(adds || chosen.has(index) ? chosen : [])
    if (adds && next.has(index)) next.delete(index)
    else next.add(index)
    onChoose(next)
    if (readOnly || !next.has(index)) return
    premise.hold([target.key], (all) => all)
    drag.current = { kind: 'keys', index, from: keys, chosen: next, now: keys, x: px, y: py, moves: false }
  }
  const move = (event: PointerEvent<SVGSVGElement>) => {
    const held = drag.current
    if (!held) return
    const { px, py } = place(event)
    let [dx, dy] = [px - held.x, py - held.y]
    held.moves ||= Math.hypot(dx, dy) >= SLOP
    if (!held.moves) return
    if (held.kind === 'box') {
      const area = { x: Math.min(px, held.x), y: Math.min(py, held.y), w: Math.abs(dx), h: Math.abs(dy) }
      setBox(area)
      const inside = keys.flatMap((key, index) => (x(key.time) >= area.x && x(key.time) <= area.x + area.w && y(key.value) >= area.y && y(key.value) <= area.y + area.h ? [index] : []))
      onChoose(new Set(inside))
      return
    }
    // Shift keeps to one direction; a drag straight up does not move the key onto the grid.
    if (event.shiftKey) [dx, dy] = Math.abs(dx) > Math.abs(dy) ? [dx, 0] : [0, dy]
    const key = held.from[held.index]!
    const by = Math.abs(dx) < SLOP ? 0 : snapped(time, key.time + dx * view.scale, grid(event)) - key.time
    held.now = moved(held.from, held.chosen, by, Math.abs(dy) < SLOP ? 0 : -dy / tall, target)
    onPreview(held.now)
  }
  const up = () => {
    pressing.current = false
    premise.letGo()
    const held = drag.current
    drag.current = null
    setBox(null)
    if (held?.kind === 'keys' && held.moves) {
      if (held.now === held.from) onPreview(null)
      else onPut(held.now)
    }
  }
  const add = (event: MouseEvent) => {
    if (readOnly || keyAt(event) !== null) return
    const { px, py } = place(event)
    const value = target.travel.value(Math.min(1, Math.max(0, 1 - (py - PAD) / tall)))
    const made = withKey(keys, snapped(time, view.time(px), grid(event)), value, target.stepped)
    onChoose(new Set([made.index]))
    onPut(made.keys)
  }
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const { key } = event
    if ((event.metaKey || event.ctrlKey) && key.toLowerCase() === 'a') onChoose(new Set(keys.keys()))
    else if (event.metaKey || event.ctrlKey) return
    else if (key === 'Escape') {
      if (drag.current) callOff()
      else if (chosen.size) onChoose(new Set())
      else return
    } else if (key === 'Delete' || key === 'Backspace') {
      if (chosen.size && !readOnly) {
        onPut(withoutKeys(keys, chosen))
        onChoose(new Set())
      }
    } else if (key.startsWith('Arrow') && chosen.size) {
      const [along, up] = [key === 'ArrowRight' ? 1 : key === 'ArrowLeft' ? -1 : 0, key === 'ArrowUp' ? 1 : key === 'ArrowDown' ? -1 : 0]
      if (!readOnly) {
        const by = event.shiftKey ? 10 : 1
        onPreview(along ? moved(keys, chosen, along * (editor.get().grid || time.beatAt(0)), 0, target) : raised(keys, chosen, (up * by * target.field.step) / target.field.times, target))
        keyed.current = true
      }
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
  const finishKeys = () => {
    if (keyed.current) onPut(keys)
    keyed.current = false
  }

  let labelled = -Infinity
  return (
    <div className="music-lane" tabIndex={0} role="group" aria-label={target.name} onKeyDown={keyDown} onKeyUp={finishKeys} onBlur={finishKeys} data-testid="music-lane">
      <svg
        ref={svg}
        width={width}
        height={height}
        className="music-lane-svg"
        data-testid="music-lane-svg"
        data-flat={flat || undefined}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onLostPointerCapture={callOff}
        onDoubleClick={add}
        onContextMenu={(event) => {
          const index = keyAt(event)
          event.preventDefault()
          if (index === null) return
          if (!chosen.has(index)) onChoose(new Set([index]))
          onMenu({ x: event.clientX, y: event.clientY })
        }}
      >
        {target.marks.map((mark) => {
          const at = y(mark.value)
          const near = Math.abs(at - labelled) < LINE_GAP
          if (!near) labelled = at
          return near ? null : <line key={mark.value} className="music-lane-mark" x1={0} x2={width} y1={at} y2={at} />
        })}
        {lines.map((line) => (
          <line key={line.at} className={`music-lane-${line.kind}`} x1={x(line.at)} x2={x(line.at)} y1={0} y2={height} />
        ))}
        {flat ? null : <path className="music-lane-under" d={`${path}L${width} ${height}L0 ${height}Z`} style={{ fill: colour }} />}
        <path className="music-lane-curve" d={path} style={{ stroke: colour }} data-testid="music-lane-curve" />
        {keys.map((key, index) => {
          const at = x(key.time)
          if (at < -PAD || at > width + PAD) return null
          return (
            <g
              key={index}
              className="music-lane-key"
              tabIndex={0}
              role="button"
              aria-label={t('lane.key', { place: time.place(key.time), value: target.text(key.value) })}
              aria-pressed={chosen.has(index)}
              transform={`translate(${at.toFixed(1)} ${y(key.value).toFixed(1)})`}
              style={{ stroke: colour, fill: chosen.has(index) ? colour : undefined }}
              data-chosen={chosen.has(index) || undefined}
              data-key={index}
              data-time={key.time}
              data-value={key.value}
              data-testid="music-lane-key"
              onFocus={() => {
                if (!chosen.has(index) && !pressing.current) onChoose(new Set([index]))
              }}
            >
              <circle r={10} className="music-lane-reach" />
              <circle r={4.5} />
              <title>{`${time.place(key.time)} · ${target.text(key.value)}`}</title>
            </g>
          )
        })}
        {box ? <rect className="music-lane-box" x={box.x} y={box.y} width={box.w} height={box.h} /> : null}
      </svg>
      <div ref={head} className="music-lane-playhead" aria-hidden="true" data-testid="music-lane-playhead" />
    </div>
  )
}

/** Bars over the lane; a press goes there. */
export function LaneRuler({ view }: { view: LaneWindow }) {
  const { time, player, view: editor } = useMusic()
  const { width, x } = view
  const lines = useMemo(() => time.lines(view.from, view.from + width * view.scale, LABEL_GAP * view.scale), [time, view.from, view.scale, width])
  const go = (event: PointerEvent<HTMLDivElement>) => {
    const px = event.clientX - event.currentTarget.getBoundingClientRect().left
    player.seek(snapped(time, view.time(px), event.altKey ? 0 : editor.get().grid))
  }
  return (
    <div
      className="music-lane-ruler"
      aria-hidden="true"
      data-testid="music-lane-ruler"
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        go(event)
      }}
      onPointerMove={(event) => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) go(event)
      }}
    >
      {lines.map((line) =>
        line.kind === 'part' ? null : (
          <span key={line.at} data-kind={line.kind} style={{ transform: `translateX(${x(line.at).toFixed(1)}px)` }}>
            {line.kind === 'bar' ? line.bar : `${line.bar}.${line.beat}`}
          </span>
        ),
      )}
    </div>
  )
}

/** The values beside the lane. */
export function LaneScale({ target, height }: { target: Target; height: number }) {
  const tall = Math.max(1, height - 2 * PAD)
  let before = Infinity
  // From the bottom up, so that the ends of the scale win over what lies close to them.
  const shown = [...target.marks]
    .sort((a, b) => a.value - b.value)
    .map((mark) => ({ ...mark, at: PAD + (1 - target.travel.place(mark.value)) * tall }))
    .filter(({ at }) => {
      const free = before - at >= LINE_GAP
      if (free) before = at
      return free
    })
  return (
    <div className="music-lane-scale" aria-hidden="true">
      {shown.map((mark) => (
        <span key={mark.value} style={{ top: mark.at }} title={mark.label}>
          {mark.label}
        </span>
      ))}
    </div>
  )
}
