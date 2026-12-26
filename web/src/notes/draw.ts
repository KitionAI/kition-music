/** Draws the piano roll: rows and lines, notes, and around them the ruler, the keys and the velocities. */
import { isBlackKey, pitchName } from '../song/model'
import type { Note } from '../song/notes'
import { darker, legible, mixed, type Inks } from './inks'
import { PITCHES, partOf, topOf, velocityTop, widthOf, withValues, type Box, type Lanes, type Preview, type Values } from './lanes'
import { nameOf, type Shown } from './shown'

/** Where things are: the keys on the left, the ruler on top, the velocities below. */
export type Frame = Lanes & { width: number; height: number; keys: number; lane: number; left: number; top: number }
export type Scene = {
  frame: Frame
  shown: Shown
  grid: number
  selected: ReadonlySet<string>
  preview: Preview | null
  marquee: Box | null
  /** The pitch whose key is held, and the one under the pointer. */
  pressed: number | null
  hovered: number | null
  /** What a drag has reached, beside the pointer. */
  tip: { x: number; y: number; text: string } | null
}

export const RULER = 22
type Pen = CanvasRenderingContext2D

function area(pen: Pen, x: number, y: number, width: number, height: number, inside: () => void) {
  pen.save()
  pen.beginPath()
  pen.rect(x, y, width, height)
  pen.clip()
  pen.translate(x, y)
  inside()
  pen.restore()
}

/** The pitches in sight, the highest first. */
function* rows({ row, top }: Frame, height: number): Generator<{ pitch: number; y: number }> {
  for (let at = Math.max(0, Math.floor(top / row)); at < PITCHES && at * row - top < height; at += 1) yield { pitch: PITCHES - 1 - at, y: at * row - top }
}

const outside = ({ drums, lowest, highest }: Shown, pitch: number) => (drums ? !drums.has(pitch) : pitch < lowest || pitch > highest)

function drawRows(pen: Pen, inks: Inks, { frame, shown, hovered }: Scene, width: number, height: number) {
  const { key, drums } = shown
  for (const { pitch, y } of rows(frame, height)) {
    const shaded = drums ? false : key ? !key.has(pitch) : isBlackKey(pitch)
    pen.fillStyle = shaded ? inks.shade : inks.surface
    pen.fillRect(0, y, width, frame.row)
    if (key && !drums && pitch % 12 === key.tonic) {
      pen.fillStyle = inks.soft
      pen.fillRect(0, y, width, frame.row)
    }
    if (outside(shown, pitch)) {
      pen.globalAlpha = 0.07
      pen.fillStyle = inks.text
      pen.fillRect(0, y, width, frame.row)
      pen.globalAlpha = 1
    }
    if (pitch === hovered) {
      pen.globalAlpha = 0.045
      pen.fillStyle = inks.text
      pen.fillRect(0, y, width, frame.row)
      pen.globalAlpha = 1
    }
    pen.fillStyle = inks.border
    pen.globalAlpha = pitch % 12 === 0 && !drums ? 1 : 0.55
    pen.fillRect(0, Math.round(y + frame.row) - 1, width, 1)
    pen.globalAlpha = 1
  }
}

function drawLines(pen: Pen, inks: Inks, { frame, shown, grid }: Scene, width: number, height: number) {
  const { scale, left } = frame
  const { time, beat, pattern } = shown
  pen.fillStyle = inks.muted
  for (const line of time.lines(Math.max(0, left / scale), Math.min(pattern.duration, (left + width) / scale), partOf(grid, beat, scale))) {
    pen.globalAlpha = line.kind === 'bar' ? 0.5 : line.kind === 'beat' ? 0.26 : 0.12
    pen.fillRect(Math.round(line.at * scale - left), 0, 1, height)
  }
  pen.globalAlpha = 1
}

/** What lies after the pattern's end, in every part of the roll. */
function drawPast(pen: Pen, inks: Inks, { frame, shown }: Scene, width: number, height: number) {
  const end = Math.round(shown.pattern.duration * frame.scale - frame.left)
  if (end >= width) return
  pen.fillStyle = inks.shade
  pen.globalAlpha = 0.72
  pen.fillRect(Math.max(0, end), 0, width, height)
  pen.globalAlpha = 0.6
  pen.fillStyle = inks.muted
  pen.fillRect(end, 0, 1, height)
  pen.globalAlpha = 1
}

function drawNote(pen: Pen, inks: Inks, { frame, shown }: Scene, note: Values, chosen: boolean) {
  const { scale, row, left, top } = frame
  // Past the pattern's end a note is kept but not heard.
  pen.globalAlpha = note.start < shown.pattern.duration ? 1 : 0.35
  const x = note.start * scale - left
  const y = topOf(note.pitch, row) - top
  const width = widthOf(note, scale) - 1
  const height = row - 2
  const fill = mixed(inks.surface, shown.colour, note.muted ? 0 : 0.28 + 0.62 * note.velocity)
  pen.beginPath()
  pen.roundRect(x + 0.5, y + 0.5, width, height, Math.min(3, width / 2))
  pen.fillStyle = fill
  pen.fill()
  pen.lineWidth = chosen ? 2 : 1
  pen.strokeStyle = chosen ? inks.text : mixed(inks.text, shown.colour, 0.8)
  if (note.muted) pen.setLineDash([3, 2])
  pen.stroke()
  pen.setLineDash([])
  const name = nameOf(shown, note.pitch)
  if (width < 24 || row < 12 || pen.measureText(name).width > width - 9) return
  pen.fillStyle = note.muted ? inks.muted : legible(fill, inks)
  pen.fillText(name, Math.max(x, 0) + 5, y + row / 2)
}

/** The notes as they would be, those that are selected last, so that they lie on top. */
function* each({ shown, selected, preview }: Scene): Generator<{ note: Values; chosen: boolean }> {
  const notes = (shown.notes ?? []).map((note) => withValues(note, preview?.changed?.get(note.id)))
  for (const note of notes) if (!selected.has(note.id)) yield { note, chosen: false }
  for (const note of notes) if (selected.has(note.id)) yield { note, chosen: true }
  for (const note of preview?.added ?? []) yield { note, chosen: true }
}

function drawNotes(pen: Pen, inks: Inks, scene: Scene, width: number, height: number) {
  const { scale, row, left, top } = scene.frame
  pen.font = `10px ${inks.font}`
  pen.textBaseline = 'middle'
  for (const { note, chosen } of each(scene)) {
    const [x, y] = [note.start * scale - left, topOf(note.pitch, row) - top]
    if (x < width && x + widthOf(note, scale) > 0 && y < height && y + row > 0) drawNote(pen, inks, scene, note, chosen)
  }
  pen.globalAlpha = 1
}

function drawVelocities(pen: Pen, inks: Inks, scene: Scene, width: number, height: number) {
  const { scale, left } = scene.frame
  for (const { note, chosen } of each(scene)) {
    const x = Math.round(note.start * scale - left)
    if (x < -1 || x > width + 6) continue
    const y = velocityTop(note.velocity, height)
    pen.fillStyle = chosen ? inks.text : mixed(inks.surface, scene.shown.colour, note.muted ? 0.35 : 0.85)
    pen.fillRect(x, y, 2, height - y)
    pen.beginPath()
    pen.arc(x + 1, y, 3, 0, Math.PI * 2)
    pen.fill()
  }
}

function drawRuler(pen: Pen, inks: Inks, { frame, shown }: Scene, width: number) {
  const { scale, left } = frame
  const { time, bar, beat, pattern } = shown
  pen.font = `11px ${inks.font}`
  pen.textBaseline = 'middle'
  // Room for a bar's number, or for a beat's.
  const part = beat * scale >= 38 ? beat : Math.max(bar, 30 / scale)
  for (const line of time.lines(Math.max(0, left / scale - 2 * bar), Math.min(pattern.duration, (left + width) / scale), part)) {
    const x = Math.round(line.at * scale - left)
    const whole = line.kind === 'bar'
    pen.fillStyle = inks.border
    pen.fillRect(x, whole ? 4 : 14, 1, RULER)
    pen.fillStyle = whole ? inks.text : inks.muted
    pen.fillText(whole ? String(line.bar) : `${line.bar}.${line.beat}`, x + 4, RULER / 2)
  }
}

function drawPiano(pen: Pen, inks: Inks, { frame, shown, pressed, hovered }: Scene, height: number) {
  const { keys: width, row } = frame
  // Black keys are the darker ones on a dark ground too.
  const [white, black] = darker(inks.surface, inks.text) ? [mixed(inks.surface, inks.text, 0.5), inks.surface] : [inks.surface, mixed(inks.surface, inks.text, 0.78)]
  pen.fillStyle = white
  pen.fillRect(0, 0, width, height)
  const long = Math.round(width * 0.58)
  for (const { pitch, y } of rows(frame, height)) {
    const held = pitch === pressed
    if (held) {
      pen.fillStyle = mixed(white, inks.primary, 0.3)
      pen.fillRect(0, y, width, row)
    }
    pen.fillStyle = mixed(white, black, 0.2)
    if (isBlackKey(pitch)) {
      pen.fillRect(long, Math.round(y + row / 2), width, 1)
      pen.globalAlpha = outside(shown, pitch) ? 0.35 : 1
      pen.fillStyle = held ? inks.primary : black
      pen.beginPath()
      pen.roundRect(-3, y + 0.5, long + 3, row - 1, 2)
      pen.fill()
      pen.globalAlpha = 1
    } else if (pitch % 12 === 0 || pitch % 12 === 5) pen.fillRect(0, Math.round(y + row) - 1, width, 1)
    if (pitch % 12 !== 0 && pitch !== hovered && !held) continue
    pen.fillStyle = legible(white, inks)
    pen.globalAlpha = pitch === hovered || held ? 1 : 0.65
    pen.fillText(pitchName(pitch), width - 5, y + row / 2)
    pen.globalAlpha = 1
  }
}

function drawDrums(pen: Pen, inks: Inks, { frame, shown, pressed, hovered }: Scene, height: number) {
  const { keys: width, row } = frame
  for (const { pitch, y } of rows(frame, height)) {
    const name = shown.drums?.get(pitch)
    if (pitch === pressed) {
      pen.fillStyle = inks.soft
      pen.fillRect(0, y, width, row)
    }
    pen.fillStyle = inks.border
    pen.globalAlpha = 0.55
    pen.fillRect(0, Math.round(y + row) - 1, width, 1)
    pen.globalAlpha = 1
    if (!name && pitch !== hovered) continue
    pen.fillStyle = pitch === hovered || pitch === pressed ? inks.text : inks.muted
    pen.fillText(name ?? pitchName(pitch), width - 6, y + row / 2, width - 10)
  }
}

function drawTip(pen: Pen, inks: Inks, { tip, frame }: Scene) {
  if (!tip) return
  pen.font = `11px ${inks.font}`
  pen.textBaseline = 'middle'
  const width = pen.measureText(tip.text).width + 12
  const x = Math.min(tip.x + 12, frame.width - width - 4)
  const y = tip.y - 28 < RULER ? tip.y + 14 : tip.y - 28
  pen.fillStyle = inks.text
  pen.beginPath()
  pen.roundRect(x, y, width, 20, 4)
  pen.fill()
  pen.fillStyle = inks.surface
  pen.fillText(tip.text, x + 6, y + 10.5)
}

export function draw(canvas: HTMLCanvasElement, inks: Inks, scene: Scene): void {
  const pen = canvas.getContext('2d')
  if (!pen) return
  const { width, height, keys, lane } = scene.frame
  const ratio = window.devicePixelRatio || 1
  const [across, down] = [Math.round(width * ratio), Math.round(height * ratio)]
  if (canvas.width !== across || canvas.height !== down) Object.assign(canvas, { width: across, height: down })
  pen.setTransform(ratio, 0, 0, ratio, 0, 0)
  pen.fillStyle = inks.surface
  pen.fillRect(0, 0, width, height)
  const [wide, high] = [width - keys, height - RULER - lane]

  area(pen, keys, RULER, wide, high, () => {
    drawRows(pen, inks, scene, wide, high)
    drawLines(pen, inks, scene, wide, high)
    drawPast(pen, inks, scene, wide, high)
    drawNotes(pen, inks, scene, wide, high)
    const { marquee } = scene
    if (!marquee) return
    const [x, y] = [marquee.left - scene.frame.left, marquee.top - scene.frame.top]
    pen.fillStyle = inks.soft
    pen.strokeStyle = inks.primary
    pen.lineWidth = 1
    pen.fillRect(x, y, marquee.right - marquee.left, marquee.bottom - marquee.top)
    pen.strokeRect(x + 0.5, y + 0.5, marquee.right - marquee.left, marquee.bottom - marquee.top)
  })
  area(pen, keys, 0, wide, RULER, () => {
    drawRuler(pen, inks, scene, wide)
    drawPast(pen, inks, scene, wide, RULER)
  })
  area(pen, 0, RULER, keys, high, () => {
    pen.font = `${scene.shown.drums ? 11 : 10}px ${inks.font}`
    pen.textBaseline = 'middle'
    pen.textAlign = 'right'
    if (scene.shown.drums) drawDrums(pen, inks, scene, high)
    else drawPiano(pen, inks, scene, high)
  })
  area(pen, keys, height - lane, wide, lane, () => {
    drawLines(pen, inks, { ...scene, grid: 0 }, wide, lane)
    drawPast(pen, inks, scene, wide, lane)
  })
  pen.fillStyle = inks.border
  pen.fillRect(0, RULER - 1, width, 1)
  pen.fillRect(0, height - lane, width, 1)
  pen.fillRect(keys - 1, 0, 1, height)
  // Over the edge of the keys, or the knobs of the first notes would be cut.
  area(pen, keys - 4, height - lane, wide + 4, lane, () => {
    pen.translate(4, 0)
    drawVelocities(pen, inks, scene, wide, lane)
  })
  drawTip(pen, inks, scene)
}
