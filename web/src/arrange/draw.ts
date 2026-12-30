/** Draws the arrangement: bars, sections, and each track's clips with their notes. */
import { STRETCH, type Peaks } from '../recordings/useRecordings'
import { QUARTER, clipName, joined, patternOf, recordingOf, type Clip, type Joined, type Recording, type Song, type Track, type TrackKind } from '../song/model'
import type { Note, Notes } from '../song/notes'
import type { SongTime } from '../song/time'
import type { Loop } from '../player/player'
import { drawMarks, placeMarks, type Mark } from './tempoMarks'
import { HEAD, ROW, RULER, SECTIONS, beatOf, lastOf, rowTop, rowsOf, wideAs, xOf, type Frame } from './frame'

export type Colours = { text: string; muted: string; surface: string; soft: string; border: string; primary: string; primarySoft: string; danger: string; font: string }

/** The theme's colours where `element` is. */
export function coloursOf(element: Element): Colours {
  const style = getComputedStyle(element)
  const of = (name: string) => style.getPropertyValue(name).trim()
  return {
    text: of('--kit-text'),
    muted: of('--kit-text-muted'),
    surface: of('--kit-surface'),
    soft: of('--kit-surface-muted'),
    border: of('--kit-border'),
    primary: of('--kit-primary'),
    primarySoft: of('--kit-primary-soft'),
    danger: of('--kit-danger'),
    font: style.fontFamily,
  }
}

/** What a gesture shows before it is done: clips that would be elsewhere, a stretch that is chosen. */
export type Preview = {
  /** Clips as they would be, by id; those not in the song are copies. */
  clips?: ReadonlyMap<string, { clip: Clip; track: string }>
  /** They cannot go there: they would lie over others. */
  blocked?: boolean
  /** The clips stay where they are too: these are copies. */
  copies?: boolean
  section?: { id: string | null; start: number; duration: number }
  loop?: Loop | null
  marquee?: { x: number; y: number; width: number; height: number }
  /** Where files that are held over the arrangement would go. */
  drop?: { beat: number; row: number }
}

export type Shown = {
  song: Song
  notes: Notes
  time: SongTime
  clips: ReadonlySet<string>
  section: string | null
  track: string | null
  loop: Loop | null
  looping: boolean
  preview: Preview
  peaks: Peaks
  /** What a track without a clip says. */
  hints: Readonly<Partial<Record<TrackKind, string>>>
  /** What a clip says whose sound is not there. */
  missing: (recording: Recording) => string
}

/** The least distance of the grid's lines, in pixels. */
const APART = 12
const LABEL_ROOM = 44
const RADIUS = 4

function box(context: CanvasRenderingContext2D, x: number, y: number, width: number, height: number, radius = RADIUS) {
  const wide = Math.max(1, width)
  context.beginPath()
  context.roundRect(x, y, wide, height, Math.min(radius, wide / 2))
}

function text(context: CanvasRenderingContext2D, words: string, x: number, y: number, room: number) {
  if (room < 14) return
  context.save()
  context.beginPath()
  context.rect(x, y - 12, room, 18)
  context.clip()
  context.fillText(words, x, y)
  context.restore()
}

const known = new WeakMap<readonly Clip[], readonly Joined[]>()
/** `joined` of a track, worked out once for each state of it. */
function partsOf(song: Song, clips: readonly Clip[]): readonly Joined[] {
  const parts = known.get(clips) ?? joined(song, clips)
  known.set(clips, parts)
  return parts
}

type Shape = Pick<Note, 'pitch' | 'start' | 'duration' | 'muted'>
/** What is worked out once of the notes of a pattern: the lowest and the highest, and how they look at a zoom. */
type Look = { low: number; high: number; at?: string; gathered?: readonly Shape[] }
const looks = new WeakMap<readonly Note[], Look>()
function lookOf(notes: readonly Note[]): Look {
  const known = looks.get(notes)
  if (known) return known
  const look: Look = { low: 127, high: 0 }
  for (const note of notes) {
    look.low = Math.min(look.low, note.pitch)
    look.high = Math.max(look.high, note.pitch)
  }
  looks.set(notes, look)
  return look
}

/** The notes as they look where `unit` beats are a pixel: those at one height that touch are one. */
function gathered(notes: readonly Note[], length: number, unit: number, step: number): readonly Shape[] {
  const rows = new Map<number, { pitch: number; start: number; duration: number; muted: boolean }[]>()
  for (const { pitch, start, duration } of notes.filter((note) => !note.muted && note.start < length).sort((one, other) => one.start - other.start)) {
    const row = Math.round(pitch * step)
    const held = rows.get(row) ?? []
    rows.set(row, held)
    const last = held.at(-1)
    if (last && start <= last.start + last.duration + unit) last.duration = Math.max(last.duration, start + duration - last.start)
    else held.push({ pitch, start, duration, muted: false })
  }
  return [...rows.values()].flat()
}

/** So many notes of a clip are drawn one by one, and so many more for each pixel of it: more are not told apart. */
const APIECE = 64
const DENSE = 16

/**
 * The notes of a clip, small: over and over when it is longer than its pattern, and those held since `heard`, before
 * it. However many notes there are and however short the pattern is, no more is drawn than can be seen.
 */
function drawNotes(context: CanvasRenderingContext2D, frame: Frame, clip: Clip, heard: number, length: number, all: readonly Note[], top: number, height: number) {
  if (!all.length || length <= 0) return
  const look = lookOf(all)
  const { low, high } = look
  const span = Math.max(12, high - low + 1)
  const base = (low + high) / 2 + span / 2
  const step = height / span
  const thick = Math.max(1.5, Math.min(4, step))
  const [from, to] = [Math.max(clip.start, frame.from), Math.min(clip.start + clip.duration, lastOf(frame))]
  if (to <= from) return
  // A note of the round before may still sound.
  const first = Math.floor((from - clip.start + clip.sourceIn) / length) - 1
  let notes: readonly Shape[] = all
  if (((to - from) / length + 2) * all.length > APIECE + DENSE * wideAs(frame, to - from)) {
    const unit = beatOf(frame, 1) - frame.from
    const at = `${length} ${unit}`
    if (look.at !== at) Object.assign(look, { at, gathered: gathered(all, length, unit, step) })
    notes = look.gathered ?? []
    // All its rounds are in each pixel.
    if (length < unit) {
      for (const { pitch } of notes) context.fillRect(xOf(frame, from), top + (base - pitch - 0.5) * step, Math.max(1, wideAs(frame, to - from) - 0.5), thick)
      return
    }
  }
  for (let pass = first; ; pass += 1) {
    const begin = clip.start - clip.sourceIn + pass * length
    if (begin >= to) break
    for (const note of notes) {
      if (note.muted || note.start >= length) continue
      const start = Math.max(clip.start, begin + note.start)
      const end = Math.min(clip.start + clip.duration, begin + note.start + note.duration)
      // Those that are drawn as one are not over where the first of them began.
      if (begin + note.start + (notes === all ? 0 : note.duration) < heard || end <= from || start >= to) continue
      context.fillRect(xOf(frame, start), top + (base - note.pitch - 0.5) * step, Math.max(1, wideAs(frame, end - start) - 0.5), thick)
    }
  }
}

/** The sound of a clip: at each pixel from its lowest to its highest sample. */
function drawSound(context: CanvasRenderingContext2D, frame: Frame, clip: Clip, { time, song }: Shown, peaks: Float32Array, top: number, height: number) {
  const begins = time.seconds(clip.start - clip.sourceIn)
  const stretch = (x: number) => ((time.seconds(beatOf(frame, x)) - begins) * song.sampleRate) / STRETCH
  const [first, last] = [Math.max(0, Math.floor(xOf(frame, clip.start))), Math.min(frame.width, xOf(frame, clip.start + clip.duration))]
  const [middle, count] = [top + height / 2, peaks.length / 2]
  let from = stretch(first)
  for (let x = first; x < last && from < count; x += 1) {
    const to = stretch(x + 1)
    let [low, high] = [0, 0]
    for (let at = Math.max(0, Math.floor(from)); at < Math.min(count, Math.max(Math.floor(from) + 1, to)); at += 1) {
      low = Math.min(low, peaks[at * 2]!)
      high = Math.max(high, peaks[at * 2 + 1]!)
    }
    context.fillRect(x, middle - (Math.min(1, high) * height) / 2, 1, Math.max(1, ((Math.min(1, high) - Math.max(-1, low)) * height) / 2))
    from = to
  }
}

/** Slanted lines, where there is no sound to draw. */
function drawMissing(context: CanvasRenderingContext2D, colours: Colours, x: number, y: number, width: number, height: number) {
  context.strokeStyle = colours.danger
  context.lineWidth = 1
  context.beginPath()
  for (let at = x - height; at < x + width; at += 8) {
    context.moveTo(at, y + height)
    context.lineTo(at + height, y)
  }
  context.stroke()
}

function drawClip(context: CanvasRenderingContext2D, colours: Colours, frame: Frame, shown: Shown, clip: Clip, { from, rise, fall }: Joined, colour: string, top: number, ghost: boolean) {
  const [x, width] = [xOf(frame, clip.start), wideAs(frame, clip.duration)]
  if (x > frame.width || x + width < 0) return
  const pattern = patternOf(shown.song, clip.pattern)
  const chosen = shown.clips.has(clip.id) || ghost
  const [y, height] = [top + 3, ROW - 6]
  const alpha = clip.muted ? 0.35 : 1
  context.save()
  box(context, x + 0.5, y + 0.5, width - 1, height - 1)
  context.fillStyle = colours.surface
  context.fill()
  context.globalAlpha = (chosen ? 0.34 : 0.2) * alpha
  context.fillStyle = colour
  context.fill()
  context.globalAlpha = alpha
  context.lineWidth = chosen ? 2 : 1
  context.strokeStyle = ghost && shown.preview.blocked ? colours.danger : chosen ? colours.primary : colour
  if (clip.muted) context.setLineDash([3, 3])
  context.stroke()
  context.setLineDash([])
  context.clip()
  context.fillStyle = colour
  if (pattern) {
    drawNotes(context, frame, clip, from, pattern.duration, shown.notes.get(pattern.id) ?? [], y + 16, height - 20)
    // Where the pattern begins again.
    const [round, end] = [pattern.duration, Math.min(clip.start + clip.duration, lastOf(frame))]
    const again = clip.start - (clip.sourceIn % round) + round
    // Not those before what is in sight: a clip may be as long as the song.
    for (let at = again + Math.max(0, Math.ceil((frame.from - again) / round)) * round; at < end && wideAs(frame, round) > 6; at += round) {
      context.globalAlpha = 0.5 * alpha
      context.fillRect(Math.round(xOf(frame, at)), y, 1, 5)
      context.fillRect(Math.round(xOf(frame, at)), y + height - 5, 1, 5)
    }
  }
  const sound = clip.recording ? shown.peaks.get(clip.recording) : undefined
  if (sound) drawSound(context, frame, clip, shown, sound, y + 15, height - 17)
  if (sound === null) {
    context.globalAlpha = 0.35 * alpha
    drawMissing(context, colours, Math.max(-ROW, x), y, Math.min(frame.width + ROW, x + width) - Math.max(-ROW, x), height)
  }
  // The fades, as the lines the level goes along: the part of them that is in this clip.
  context.globalAlpha = 0.8 * alpha
  context.strokeStyle = colour
  context.lineWidth = 1
  context.beginPath()
  if (rise) {
    context.moveTo(xOf(frame, rise.at), y + height)
    context.lineTo(xOf(frame, rise.at + rise.duration), y)
  }
  if (fall) {
    context.moveTo(xOf(frame, fall.at - fall.duration), y)
    context.lineTo(xOf(frame, fall.at), y + height)
  }
  context.stroke()
  context.globalAlpha = alpha
  context.fillStyle = colours.text
  context.font = `500 11px ${colours.font}`
  const left = Math.max(x, 0) + 6
  const silent = sound === null ? recordingOf(shown.song, clip.recording) : null
  const name = silent ? shown.missing(silent) : clipName(shown.song, clip)
  text(context, ghost ? `${shown.time.place(clip.start)} – ${shown.time.place(clip.start + clip.duration)}` : name, left, y + 12, x + width - left - 4)
  context.restore()
}

function drawHead(context: CanvasRenderingContext2D, colours: Colours, frame: Frame, shown: Shown): readonly Mark[] {
  const { time, song, preview } = shown
  context.fillStyle = colours.surface
  context.fillRect(0, 0, frame.width, HEAD)
  const loop = preview.loop !== undefined ? preview.loop : shown.loop
  if (loop) {
    context.globalAlpha = shown.looping || preview.loop ? 0.9 : 0.3
    context.fillStyle = colours.primary
    box(context, xOf(frame, loop.start), 2, wideAs(frame, loop.end - loop.start), 4, 2)
    context.fill()
    context.globalAlpha = 1
  }
  context.font = `11px ${colours.font}`
  const part = (LABEL_ROOM * QUARTER) / (16 * frame.zoom)
  const lines = time.lines(Math.max(0, frame.from - time.barAt(0) * 4), lastOf(frame), part)
  const marks = placeMarks(context, frame, song.tempos, time, new Set(lines.filter(({ kind }) => kind === 'bar').map(({ at }) => at)))
  for (const line of lines) {
    const x = Math.round(xOf(frame, line.at))
    context.fillStyle = colours.border
    context.fillRect(x, line.kind === 'bar' ? 8 : 16, 1, RULER - (line.kind === 'bar' ? 8 : 16))
    if (line.kind === 'part') continue
    context.fillStyle = line.kind === 'bar' ? colours.text : colours.muted
    const label = line.kind === 'bar' ? String(line.bar) : `${line.bar}.${line.beat}`
    const right = x + 4 + context.measureText(label).width
    // A mark that lies over a number is read in its place.
    if (!marks.some((mark) => right > mark.x && x + 4 < mark.x + mark.width)) context.fillText(label, x + 4, 18)
  }
  drawMarks(context, colours, frame, song.tempos, marks)
  context.fillStyle = colours.soft
  context.fillRect(0, RULER, frame.width, SECTIONS)
  context.font = `500 11px ${colours.font}`
  const ghost = preview.section
  const sections = song.sections.map((section) => (ghost && ghost.id === section.id ? { ...section, start: ghost.start, duration: ghost.duration } : section))
  if (ghost && ghost.id === null) sections.push({ id: '', name: '', color: null, start: ghost.start, duration: ghost.duration, fit: 'fixed', phrase: null })
  for (const section of sections) {
    const [x, width] = [xOf(frame, section.start), wideAs(frame, section.duration)]
    if (x > frame.width || x + width < 0) continue
    const chosen = shown.section === section.id || section.id === ''
    box(context, x + 1, RULER + 2, width - 2, SECTIONS - 4, 3)
    context.fillStyle = section.color ?? colours.primary
    context.globalAlpha = chosen ? 0.4 : 0.2
    context.fill()
    context.globalAlpha = 1
    if (chosen) {
      context.strokeStyle = colours.primary
      context.lineWidth = 1.5
      context.stroke()
    }
    context.fillStyle = colours.text
    const left = Math.max(x, 0) + 7
    const mark = section.fit === 'repeat' ? ' ↻' : ''
    text(context, section.name + mark, left, RULER + 15, x + width - left - 4)
  }
  context.fillStyle = colours.border
  context.fillRect(0, RULER - 1, frame.width, 1)
  context.fillRect(0, HEAD - 1, frame.width, 1)
  return marks
}

/** Draws all of it. The marks of the tempo changes on the ruler, for the pointer. */
export function draw(canvas: HTMLCanvasElement, colours: Colours, frame: Frame, shown: Shown, colourOf: (track: Track) => string): readonly Mark[] {
  const context = canvas.getContext('2d')
  if (!context) return []
  const ratio = window.devicePixelRatio || 1
  const [width, height] = [Math.round(frame.width * ratio), Math.round(frame.height * ratio)]
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width
    canvas.height = height
  }
  context.setTransform(ratio, 0, 0, ratio, 0, 0)
  context.fillStyle = colours.surface
  context.fillRect(0, 0, frame.width, frame.height)

  const rows = rowsOf(shown.song)
  const bottom = Math.min(frame.height, rowTop(frame, rows.length))
  for (const [row, track] of rows.entries()) {
    const top = rowTop(frame, row)
    if (track.id !== shown.track || top > frame.height || top + ROW < HEAD) continue
    context.fillStyle = colours.primarySoft
    context.globalAlpha = 0.5
    context.fillRect(0, top, frame.width, ROW)
    context.globalAlpha = 1
  }
  const part = (APART * QUARTER) / (16 * frame.zoom)
  context.fillStyle = colours.border
  for (const line of shown.time.lines(frame.from, lastOf(frame), part)) {
    context.globalAlpha = line.kind === 'bar' ? 0.9 : line.kind === 'beat' ? 0.45 : 0.22
    context.fillRect(Math.round(xOf(frame, line.at)), HEAD, 1, bottom - HEAD)
  }
  context.globalAlpha = 1
  const moved = shown.preview.clips
  for (const [row, track] of rows.entries()) {
    const top = rowTop(frame, row)
    if (top > frame.height || top + ROW < HEAD) continue
    context.fillStyle = colours.border
    context.fillRect(0, top + ROW - 1, frame.width, 1)
    const colour = colourOf(track)
    const hint = shown.hints[track.kind]
    if (hint && !track.clips.length && !moved?.size) {
      context.fillStyle = colours.muted
      context.font = `12px ${colours.font}`
      context.fillText(hint, 12, top + ROW / 2 + 4)
    }
    const parts = partsOf(shown.song, track.clips)
    for (const [at, clip] of track.clips.entries()) if (shown.preview.copies || !moved?.has(clip.id)) drawClip(context, colours, frame, shown, clip, parts[at]!, colour, top, false)
    if (moved) for (const one of moved.values()) if (one.track === track.id) drawClip(context, colours, frame, shown, one.clip, joined(shown.song, [one.clip])[0]!, colour, top, true)
  }
  // After the song's end.
  const end = xOf(frame, shown.song.end)
  if (end < frame.width) {
    context.globalAlpha = 0.45
    context.fillStyle = colours.soft
    context.fillRect(Math.max(0, end), HEAD, frame.width - end, bottom - HEAD)
    context.globalAlpha = 1
  }
  const { marquee, drop } = shown.preview
  if (drop) {
    context.fillStyle = colours.primary
    context.fillRect(Math.round(xOf(frame, drop.beat)) - 1, rowTop(frame, drop.row), 2, ROW)
  }
  if (marquee) {
    context.fillStyle = colours.primary
    context.globalAlpha = 0.12
    context.fillRect(marquee.x, marquee.y, marquee.width, marquee.height)
    context.globalAlpha = 1
    context.strokeStyle = colours.primary
    context.lineWidth = 1
    context.strokeRect(marquee.x + 0.5, marquee.y + 0.5, marquee.width, marquee.height)
  }
  return drawHead(context, colours, frame, shown)
}

/** The beat the pointer is over, never before the start. */
export const beatUnder = (frame: Frame, x: number) => Math.max(0, beatOf(frame, x))
