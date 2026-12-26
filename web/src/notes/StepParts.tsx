/** The parts of the step grid: a step, a row's name, and the bars over them. */
import { memo, type PointerEvent } from 'react'
import { useMusic } from '../music'
import { useHeldKeys } from '../player/heldKeys'
import type { SongTime } from '../song/time'
import type { Cell, Column } from './stepGrid'

type Step = {
  pitch: number
  at: number
  row: number
  left: number
  top: number
  width: number
  height: number
  shaded: boolean
  opens: 'bar' | 'beat' | undefined
  /** 0 for a step that is off. */
  velocity: number
  /** How far its note goes on past the step. */
  tail: number
  muted: boolean
  chosen: boolean
  label: string
  home: boolean
  toggle: (cell: Cell) => void
}

export const StepCell = memo(function StepCell({ pitch, at, row, left, top, width, height, shaded, opens, velocity, tail, muted, chosen, label, home, toggle }: Step) {
  return (
    <button
      type="button"
      className="music-step"
      style={{ left, top, width, height }}
      aria-pressed={velocity > 0}
      aria-label={label}
      tabIndex={home ? 0 : -1}
      // The pointer's presses are the grid's; this is Enter and Space.
      onClick={(event) => event.detail === 0 && toggle({ column: at, row })}
      onKeyDown={(event) => event.repeat && event.key === 'Enter' && event.preventDefault()}
      data-shaded={shaded || undefined}
      data-opens={opens}
      data-muted={muted || undefined}
      data-selected={chosen || undefined}
      data-velocity={velocity || undefined}
      data-testid={`music-steps-${pitch}-${at}`}
    >
      <span className="music-step-face">{velocity > 0 ? <span className="music-step-fill" style={{ height: `${Math.max(12, velocity * 100)}%` }} /> : null}</span>
      {tail > 1 ? <span className="music-step-tail" style={{ width: tail }} /> : null}
    </button>
  )
})

export function StepName({ pitch, name, track, height }: { pitch: number; name: string; track: string | null; height: number }) {
  const { player, t } = useMusic()
  const { press, letGo } = useHeldKeys(player, track)
  const release = ({ pointerId }: PointerEvent) => letGo(pointerId)
  return (
    <button
      type="button"
      className="music-steps-name"
      style={{ height }}
      title={t('notes.playPitch', { pitch: name })}
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        press(event.pointerId, pitch)
      }}
      onPointerUp={release}
      onLostPointerCapture={release}
      onClick={(event) => event.detail === 0 && player.touch(track, pitch)}
      data-testid={`music-steps-name-${pitch}`}
    >
      {name}
    </button>
  )
}

export const StepHead = memo(function StepHead({ columns, scale, beats, time }: { columns: readonly { column: Column }[]; scale: number; beats: boolean; time: SongTime }) {
  return (
    <div className="music-steps-head">
      {columns.map(({ column }) =>
        column.bar || (beats && column.opensBeat) ? (
          <span key={column.start} style={{ left: column.start * scale }} data-bar={column.bar || undefined}>
            {column.bar || time.label(column.start)}
          </span>
        ) : null,
      )}
    </div>
  )
})
