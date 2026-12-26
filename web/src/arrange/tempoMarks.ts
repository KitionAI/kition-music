/** The tempo changes on the ruler: a mark with its BPM where each begins, and a wedge along those that move. */
import { movesTo } from '../song/tempos'
import type { Tempo } from '../song/model'
import type { SongTime } from '../song/time'
import type { Colours } from './draw'
import { RULER, xOf, type Frame } from './frame'

/** A mark as it is drawn; `words` are left out where there is no room. */
export type Mark = { start: number; x: number; width: number; words: string }

/** Between a mark and what is beside it, and between its edge and its words. */
const GAP = 4
const LEAST = 5
/** This near a mark, the pointer is on it. */
const NEAR = 3

/** Where the marks go: after the number of the bar that begins there. None while the song has one tempo, which the bar over it shows. */
export function placeMarks(context: CanvasRenderingContext2D, frame: Frame, tempos: readonly Tempo[], time: SongTime, numbered: ReadonlySet<number>): readonly Mark[] {
  if (tempos.length < 2) return []
  const wide = (words: string) => context.measureText(words).width
  return tempos.map(({ start, bpm }, at) => {
    const x = xOf(frame, start) + (numbered.has(start) ? wide(time.label(start).split('.')[0]!) + GAP * 2 : 1)
    const next = tempos[at + 1]
    const room = next ? xOf(frame, next.start) - x - GAP : Infinity
    const words = [`${bpm} BPM`, `${bpm}`].find((one) => wide(one) + GAP * 2 <= room) ?? ''
    return { start, x, width: words ? wide(words) + GAP * 2 : LEAST, words }
  })
}

/** The mark the pointer is on, the last of them where two are near; `null` for none. */
export const markAt = (marks: readonly Mark[], x: number): Mark | null => marks.filter((mark) => x >= mark.x - NEAR && x < mark.x + mark.width + NEAR).at(-1) ?? null

export function drawMarks(context: CanvasRenderingContext2D, colours: Colours, frame: Frame, tempos: readonly Tempo[], marks: readonly Mark[]) {
  context.fillStyle = colours.primary
  for (const [at, tempo] of tempos.entries()) {
    const next = movesTo(tempos, at)
    if (!next) continue
    // As high as the tempo is, at either end: up when it gets faster.
    const [low, high] = [1, 6]
    const [from, to] = next.bpm >= tempo.bpm ? [low, high] : [high, low]
    context.globalAlpha = 0.45
    context.beginPath()
    context.moveTo(xOf(frame, tempo.start), RULER - 1)
    context.lineTo(xOf(frame, tempo.start), RULER - 1 - from)
    context.lineTo(xOf(frame, next.start), RULER - 1 - to)
    context.lineTo(xOf(frame, next.start), RULER - 1)
    context.fill()
  }
  context.globalAlpha = 1
  for (const { x, width, words } of marks) {
    if (x > frame.width || x + width < 0) continue
    context.beginPath()
    context.roundRect(x, 7, width, 14, 3)
    context.fillStyle = words ? colours.surface : colours.primary
    context.fill()
    if (!words) continue
    context.fillStyle = colours.primarySoft
    context.fill()
    context.fillStyle = colours.primary
    context.fillText(words, x + GAP, 18)
  }
}
