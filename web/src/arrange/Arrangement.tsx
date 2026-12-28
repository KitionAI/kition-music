/** The song over time: bars, sections, and the tracks with their clips. */
import { useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type DragEvent, type PointerEvent, type RefObject } from 'react'
import { RenameField, type KitCanvasHandle } from '@kition/base/editor'
import { useMusic, usePlayerState, useView } from '../music'
import { trackColour } from '../song/colour'
import { QUARTER, clipName, clipOf, madeTracks, recordingOf, patternOf, trackOf, type Track } from '../song/model'
import { snapped } from '../song/time'
import { usePremise } from '../view/premise'
import { addSounds } from '../recordings/edits'
import { filesOf, holdsFiles } from '../recordings/files'
import { ArrangeMenu, type On, type Opened } from './ArrangeMenu'
import { Start } from './Start'
import { TrackHeads } from './TrackHeads'
import { beatUnder, coloursOf, draw, type Preview } from './draw'
import { HEAD, PX, ROW, RULER, SECTIONS, beatOf, deepest, fitted, hit, lastOf, rowAt, rowsOf, wideAs, xOf, zoomed, type Frame } from './frame'
import { markAt, type Mark } from './tempoMarks'
import { addPattern, asNow, between, finish, gridAt, openNotes, previewOf, type Drag, type Place } from './gestures'

/** The pointer has to go this far before a press is a drag. */
const SLACK = 3
/** Nearer the edge than this, a drag scrolls. */
const NEAR = 24
const NOTHING: Preview = {}

export function Arrangement({ canvas: handle, onZoom }: { canvas: RefObject<KitCanvasHandle | null>; onZoom: (zoom: number) => void }) {
  const music = useMusic()
  const { song, notes, time, player, view, recordings, readOnly, run, t } = music
  const now = useRef(music)
  now.current = music
  const surface = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const heads = useRef<HTMLDivElement>(null)
  const playhead = useRef<HTMLDivElement>(null)
  const frame = useRef<Frame>({ zoom: 1, from: 0, top: 0, width: 0, height: 0 })
  const marks = useRef<readonly Mark[]>([])
  const preview = useRef<Preview>(NOTHING)
  const drag = useRef<{ drag: Drag; now: Place; going: boolean; pressed: () => void } | null>(null)
  const waiting = useRef(0)
  const [menu, setMenu] = useState<Opened | null>(null)
  const [renaming, setRenaming] = useState<{ on: On; name: string; x: number; y: number; width: number } | null>(null)

  const clips = useView((shown) => shown.clips)
  const section = useView((shown) => shown.section)
  const track = useView((shown) => shown.track)
  const loop = usePlayerState((state) => state.loop)
  const looping = usePlayerState((state) => state.looping)
  const chosen = useMemo(() => new Set(clips), [clips])
  const shown = useRef({ clips: chosen, section, track, loop, looping })
  shown.current = { clips: chosen, section, track, loop, looping }

  const placePlayhead = useCallback(() => {
    const x = xOf(frame.current, now.current.player.beat())
    if (!playhead.current) return
    playhead.current.style.transform = `translateX(${x.toFixed(1)}px)`
    playhead.current.style.visibility = x < 0 || x > frame.current.width ? 'hidden' : 'visible'
  }, [])

  const redraw = useCallback(() => {
    if (waiting.current) return
    waiting.current = requestAnimationFrame(() => {
      waiting.current = 0
      const { current } = canvas
      if (!current || !frame.current.width) return
      const { song: open, notes: all, time: clock, recordings: sounds, readOnly: still, t: say } = now.current
      const hints = still ? {} : { instrument: say('track.empty'), audio: say('track.audioEmpty') }
      marks.current = draw(current, coloursOf(current), frame.current, { song: open, notes: all, time: clock, peaks: sounds.peaks, missing: sounds.missing, preview: preview.current, hints, ...shown.current }, (one: Track) => trackColour(open, one))
      const { from, top, zoom } = frame.current
      Object.assign(current.dataset, { from: String(Math.round(from)), top: String(Math.round(top)), quarter: String(PX * zoom) })
      if (heads.current) heads.current.style.transform = `translateY(${-top}px)`
      placePlayhead()
    })
  }, [placePlayhead])

  /** Shows another part, never past the song's start nor far past its end. */
  const go = useCallback(
    (next: Frame) => {
      const { song: open } = now.current
      const before = frame.current.zoom
      const last = Math.max(open.end, 16 * QUARTER)
      frame.current = { ...next, from: Math.max(0, Math.min(next.from, last)), top: Math.max(0, Math.min(next.top, deepest(next, open))) }
      if (before !== next.zoom) onZoom(next.zoom)
      redraw()
    },
    [onZoom, redraw],
  )

  useLayoutEffect(redraw, [redraw, notes, time, recordings.peaks, recordings.missing, chosen, section, track, loop, looping])
  useEffect(() => () => cancelAnimationFrame(waiting.current), [])

  // Its size, and the theme: both change without the song.
  useLayoutEffect(() => {
    const element = surface.current
    if (!element) return
    const sized = new ResizeObserver(([entry]) => {
      if (!entry) return
      const { width, height } = entry.contentRect
      const first = !frame.current.width
      const next = { ...frame.current, width, height }
      if (width && height) go(first ? fitted(next, now.current.song) : next)
    })
    sized.observe(element)
    const themed = new MutationObserver(redraw)
    for (const root of [document.documentElement, document.body]) themed.observe(root, { attributes: true })
    void document.fonts?.ready.then(redraw)
    return () => {
      sized.disconnect()
      themed.disconnect()
    }
  }, [go, redraw])

  useImperativeHandle(
    handle,
    (): KitCanvasHandle => ({
      view: () => (frame.current.width ? { zoom: frame.current.zoom, x: (frame.current.from * PX) / QUARTER, y: frame.current.top / frame.current.zoom, width: frame.current.width, height: frame.current.height } : null),
      fit: () => go(fitted(frame.current, now.current.song)),
      show: ({ x0, x1 }) => {
        const quarters = Math.max(1, (x1 - x0) / PX)
        go({ ...zoomed(frame.current, frame.current.width / (quarters * PX), 0), from: (x0 * QUARTER) / PX })
      },
      zoomTo: (zoom) => go(zoomed(frame.current, zoom, frame.current.width / 2)),
      zoomBy: (factor) => go(zoomed(frame.current, frame.current.zoom * factor, frame.current.width / 2)),
      panTo: (x, y) => go({ ...frame.current, from: (x * QUARTER) / PX, top: y * frame.current.zoom }),
      redraw,
      retryRender: async () => {
        redraw()
        return true
      },
    }),
    [go, redraw],
  )

  useEffect(
    () =>
      player.onFrame(() => {
        const { width, from } = frame.current
        if (width && player.state.get().playing && view.get().follow && !drag.current) {
          const x = xOf(frame.current, player.beat())
          // Page by page: a still picture is easier to read than one that slides.
          if (x > width - NEAR || x < 0) go({ ...frame.current, from: Math.max(0, player.beat() - wideInBeats(frame.current, 60)) })
          if (frame.current.from !== from) return
        }
        placePlayhead()
      }),
    [go, placePlayhead, player, view],
  )

  // The page would scroll or zoom with it unless the listener may stop it, which React's cannot.
  useEffect(() => {
    const element = surface.current
    if (!element) return
    const wheel = (event: WheelEvent) => {
      event.preventDefault()
      const lines = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 20 : 1
      const [dx, dy] = [event.deltaX * lines, event.deltaY * lines]
      if (event.ctrlKey || event.metaKey) {
        const x = event.clientX - element.getBoundingClientRect().left
        go(zoomed(frame.current, frame.current.zoom * Math.exp(-Math.max(-60, Math.min(60, dy)) * 0.008), x))
        return
      }
      const [along, down] = event.shiftKey && !dx ? [dy, 0] : [dx, dy]
      go({ ...frame.current, from: frame.current.from + wideInBeats(frame.current, along), top: frame.current.top + down })
    }
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  }, [go])

  const placeOf = (event: { clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean; altKey: boolean }): Place => {
    const box = surface.current?.getBoundingClientRect()
    const [x, y] = [event.clientX - (box?.left ?? 0), event.clientY - (box?.top ?? 0)]
    return { x, y, beat: beatOf(frame.current, x), row: rowAt(frame.current, y), free: event.metaKey || event.ctrlKey, copy: event.altKey }
  }

  /** The beat a press on the ruler is for: that of the tempo change under it, or of the nearest line. */
  const beatOn = ({ x, beat, free }: Place): number =>
    markAt(marks.current, x)?.start ?? (free ? beatUnder(frame.current, x) : snapped(time, beat, gridAt(frame.current, time, view.get().grid, beat)))

  /** The next picture in which the arrangement scrolls, 0 for none. */
  const scrolling = useRef(0)
  /** Shows what the drag does with the pointer where it is, and scrolls with each picture while that is at an edge. */
  const follow = (scroll = false) => {
    const { current } = drag
    if (!current?.going) return
    const { song: open, time: clock } = now.current
    const { x } = current.now
    const past = x > frame.current.width - NEAR ? x - frame.current.width + NEAR : x < NEAR && frame.current.from > 0 ? x - NEAR : 0
    if (past && current.drag.kind !== 'marquee') {
      if (scroll) {
        go({ ...frame.current, from: frame.current.from + wideInBeats(frame.current, Math.max(-20, Math.min(20, past / 2))) })
        current.now = { ...current.now, beat: beatOf(frame.current, x) }
      }
      scrolling.current ||= requestAnimationFrame(() => {
        scrolling.current = 0
        latestFollow.current(true)
      })
    }
    preview.current = previewOf(current.drag, current.now, frame.current, open, clock, view.get().grid)
    redraw()
  }

  const latestFollow = useRef(follow)
  latestFollow.current = follow

  const cancel = () => {
    premise.letGo()
    drag.current = null
    preview.current = NOTHING
    redraw()
  }
  const premise = usePremise<{ start: number; duration: number; track?: string }>(
    song,
    (id) => {
      const found = clipOf(song, id)
      return found ? { ...found.clip, track: found.track.id } : song.sections.find((one) => one.id === id)
    },
    cancel,
  )
  // A drag goes on in the song as it is now; what else was shown is in it, or came to nothing.
  useLayoutEffect(() => {
    if (drag.current) drag.current.drag = asNow(drag.current.drag, song)
    else preview.current = NOTHING
    latestFollow.current()
    redraw()
  }, [redraw, song])

  const down = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || renaming) return
    surface.current?.focus({ preventScroll: true })
    const from = placeOf(event)
    const at = hit(frame.current, song, from.x, from.y)
    const more = event.shiftKey || event.metaKey || event.ctrlKey
    const start = (one: Drag, pressed: () => void = () => undefined, holds: readonly string[] = []) => {
      surface.current?.setPointerCapture(event.pointerId)
      // Where it is and how long: its gain, its fades or its name may change meanwhile.
      premise.hold(holds, ({ start, duration, track }) => [start, duration, track])
      drag.current = { drag: one, now: from, going: false, pressed }
    }
    view.set({ area: 'arrange', notes: [] })
    if (at.on === 'ruler') {
      const beat = beatOn(from)
      start({ kind: 'loop', from }, () => player.seek(beat))
    } else if (at.on === 'section') {
      view.set({ section: at.section.id, clips: [] })
      if (at.edge && !readOnly) start({ kind: 'section', from, section: at.section, edge: at.edge }, undefined, [at.section.id])
    } else if (at.on === 'sections') {
      view.set({ section: null, clips: [] })
      if (!readOnly) start({ kind: 'newSection', from })
    } else if (at.on === 'clip') {
      const { clip, track: on } = at
      const held = view.get().clips
      const was = held.includes(clip.id)
      const next = more ? (was ? held.filter((id) => id !== clip.id) : [...held, clip.id]) : was ? held : [clip.id]
      view.set({ clips: next, section: null, track: on.id, clip: clip.id, pattern: clip.pattern })
      if (readOnly || !next.includes(clip.id)) return
      if (at.edge) start({ kind: 'length', from, clip, track: on, edge: at.edge }, undefined, [clip.id])
      else {
        const all = next.map((id) => clipOf(song, id)).filter((found) => found !== null)
        // A press on one of several chooses it alone, unless they are dragged.
        start({ kind: 'move', from, clip, clips: all }, () => !more && view.set({ clips: [clip.id] }), next)
      }
    } else {
      if (at.on === 'track') view.set({ track: at.track.id })
      if (!more) view.set({ clips: [], section: null })
      start({ kind: 'marquee', from })
    }
  }

  const move = (event: PointerEvent<HTMLDivElement>) => {
    const { current } = drag
    const place = placeOf(event)
    if (!current) {
      const at = hit(frame.current, song, place.x, place.y)
      const edge = 'edge' in at && at.edge && !readOnly
      event.currentTarget.style.cursor = edge ? 'ew-resize' : at.on === 'clip' && !readOnly ? 'grab' : at.on === 'ruler' ? 'pointer' : 'default'
      return
    }
    current.now = place
    if (!current.going && Math.hypot(place.x - current.drag.from.x, place.y - current.drag.from.y) < SLACK) return
    const first = !current.going
    current.going = true
    if (current.drag.kind === 'move') event.currentTarget.style.cursor = place.copy ? 'copy' : 'grabbing'
    if (first || Math.abs(place.x - frame.current.width / 2) <= frame.current.width / 2) follow()
  }

  const up = async () => {
    const { current } = drag
    premise.letGo()
    drag.current = null
    if (!current) return
    if (!current.going) {
      current.pressed()
      return
    }
    const last = preview.current
    if (current.drag.kind === 'marquee') {
      const inside = between(song, current.drag.from, current.now)
      view.set({ clips: [...new Set([...view.get().clips, ...inside])] })
    } else if (current.drag.kind === 'newSection') {
      if (last.section) await addSection(last.section.start, last.section.duration)
    } else await finish(now.current, current.drag, last)
    // The song as it is now is drawn first; this lets go of a preview nothing came of.
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (drag.current || preview.current !== last) return
        preview.current = NOTHING
        redraw()
      }),
    )
  }

  const rename = (on: On) => {
    if ('section' in on) {
      const one = now.current.song.sections.find((each) => each.id === on.section)
      if (one) setRenaming({ on, name: one.name, x: Math.max(0, xOf(frame.current, one.start)), y: RULER, width: Math.max(120, wideAs(frame.current, one.duration)) })
    } else if ('clip' in on) {
      const found = clipOf(now.current.song, on.clip)
      const plays = found && (recordingOf(now.current.song, found.clip.recording) ?? patternOf(now.current.song, found.clip.pattern))
      if (!plays) return
      const row = now.current.song.tracks.indexOf(found.track)
      setRenaming({ on: { clip: found.clip.id }, name: plays.name, x: Math.max(0, xOf(frame.current, found.clip.start)), y: HEAD + row * ROW - frame.current.top, width: Math.max(120, Math.min(320, wideAs(frame.current, found.clip.duration))) })
    }
  }

  /** Names a stretch: as long as asked, or four bars, or what is free. */
  const addSection = async (start: number, duration?: number) => {
    const { song: open, time: clock } = now.current
    const bar = clock.barStart(Math.max(0, start))
    const next = Math.min(...open.sections.filter((one) => one.start > bar).map((one) => one.start))
    let end = bar
    for (let bars = 0; bars < 4; bars += 1) end += clock.barAt(end)
    const long = duration ?? Math.min(end, next) - bar
    const made = await run<{ id: string }>('section.add', { name: t('section.new', { count: open.sections.length + 1 }), start: bar, duration: long })
    if (!made) return
    view.set({ section: made.id, clips: [] })
    // The song with the new section is there after the next picture.
    requestAnimationFrame(() => requestAnimationFrame(() => rename({ section: made.id })))
  }

  const twice = (event: { clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean; altKey: boolean }) => {
    const place = placeOf(event)
    const at = hit(frame.current, song, place.x, place.y)
    if (at.on === 'clip') {
      openNotes(music, at.track)
    } else if (readOnly) return
    else if (at.on === 'section') rename({ section: at.section.id })
    else if (at.on === 'sections') void addSection(place.beat)
    else if (at.on === 'track' && at.track.kind === 'instrument') void addPattern(music, at.track, place.beat)
  }

  const context = (event: { preventDefault: () => void; clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean; altKey: boolean }) => {
    event.preventDefault()
    const place = placeOf(event)
    const at = hit(frame.current, song, place.x, place.y)
    const point = { x: event.clientX, y: event.clientY }
    view.set({ area: 'arrange', notes: [] })
    if (at.on === 'clip') {
      const { clips: held } = view.get()
      view.set({ clips: held.includes(at.clip.id) ? held : [at.clip.id], section: null, track: at.track.id, clip: at.clip.id, pattern: at.clip.pattern })
      setMenu({ on: { clip: at.clip.id }, at: point })
    } else if (at.on === 'section') {
      view.set({ section: at.section.id, clips: [] })
      setMenu({ on: { section: at.section.id }, at: point })
    } else if (at.on === 'track') {
      view.set({ track: at.track.id })
      setMenu({ on: { track: at.track.id, beat: place.beat }, at: point })
    } else if (at.on === 'ruler') setMenu({ on: { bar: place.beat, tempo: Math.round(beatOn(place)) }, at: point })
    else if (at.on !== 'none') setMenu({ on: { bar: place.beat }, at: point })
  }

  /** Shows where files held over the arrangement would go: `null` when they are gone again. */
  const showDrop = (drop: Preview['drop'] | null) => {
    preview.current = drop ? { drop } : NOTHING
    redraw()
  }
  const dropAt = (event: DragEvent<HTMLDivElement>) => {
    const { beat, row } = placeOf(event)
    return { beat: snapped(time, Math.max(0, beat), gridAt(frame.current, time, view.get().grid, Math.max(0, beat))), row: Math.max(0, Math.min(row, rowsOf(song).length - 1)) }
  }
  const dragOver = (event: DragEvent<HTMLDivElement>) => {
    if (readOnly || !holdsFiles(event.dataTransfer)) return
    event.preventDefault()
    event.dataTransfer.dropEffect = 'copy'
    showDrop(dropAt(event))
  }
  const drop = async (event: DragEvent<HTMLDivElement>) => {
    if (readOnly || !holdsFiles(event.dataTransfer)) return
    event.preventDefault()
    const { beat, row } = dropAt(event)
    const on = rowsOf(song)[row]?.id
    showDrop(null)
    const sounds = await recordings.take(filesOf(event.dataTransfer))
    // The song may have changed while they were read.
    await addSounds(now.current, sounds, trackOf(now.current.song, on ?? null), beat)
  }

  const of = trackOf(song, track)
  return (
    <div className="music-arrange">
      <TrackHeads rows={heads} />
      <div
        ref={surface}
        className="music-surface"
        data-testid="music-canvas"
        tabIndex={-1}
        role="group"
        aria-label={t('arrangement')}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={() => void up()}
        onPointerCancel={cancel}
        onDoubleClick={twice}
        onContextMenu={context}
        onDragOver={dragOver}
        onDragLeave={() => showDrop(null)}
        onDrop={(event) => void drop(event)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape' || !drag.current) return
          event.stopPropagation()
          cancel()
        }}
      >
        <canvas ref={canvas} aria-hidden="true" />
        <div ref={playhead} className="music-playhead" data-testid="music-playhead" aria-hidden="true" />
        {/* The chosen track's clips for the keyboard and for those who do not see the picture. */}
        <ul className="music-unseen" aria-label={t('clips.of', { track: of?.name ?? '' })}>
          {of?.clips.map((clip) => (
            <li key={clip.id}>
              <button
                type="button"
                aria-pressed={chosen.has(clip.id)}
                data-clip={clip.id}
                onClick={() => view.set({ clips: [clip.id], clip: clip.id, pattern: clip.pattern, section: null, area: 'arrange' })}
              >
                {t('clip.at', { name: clipName(song, clip), from: time.place(clip.start), to: time.place(clip.start + clip.duration) })}
              </button>
            </li>
          ))}
        </ul>
        {madeTracks(song) || readOnly ? null : <Start />}
        {renaming ? (
          <div className="music-rename" style={{ left: renaming.x, top: renaming.y, width: renaming.width, height: SECTIONS }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
            <RenameField
              value={renaming.name}
              label={t('rename')}
              maxLength={200}
              onChange={(name) => setRenaming({ ...renaming, name })}
              onDone={(commit) => {
                setRenaming(null)
                const name = renaming.name.trim()
                if (!commit || !name) return
                if ('section' in renaming.on) void run('section.rename', { id: renaming.on.section, name })
                else if ('clip' in renaming.on) {
                  const plays = clipOf(song, renaming.on.clip)?.clip
                  void run(plays?.recording ? 'recording.rename' : 'pattern.rename', { id: plays?.recording ?? plays?.pattern, name })
                }
              }}
              testId="music-rename"
            />
          </div>
        ) : null}
      </div>
      {menu ? <ArrangeMenu opened={menu} onClose={() => setMenu(null)} onRename={rename} onSection={(beat) => void addSection(beat)} /> : null}
    </div>
  )
}

/** So many pixels as beats. */
const wideInBeats = (frame: Frame, pixels: number) => (pixels * QUARTER) / (PX * frame.zoom)
