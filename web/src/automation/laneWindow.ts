/** The stretch of the song a lane shows: scrolled and zoomed by the wheel, all of it at first. */
import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from 'react'
import { QUARTER } from '../song/model'

export type LaneWindow = {
  width: number
  height: number
  from: number
  /** Beat units in a pixel. */
  scale: number
  x: (time: number) => number
  time: (x: number) => number
  /** Zooms about the middle, or shows everything. */
  zoom: (times: number | null) => void
}

/** The closest look: a quarter note over this many pixels. */
const CLOSEST = 400
const PIXELS_PER_LINE = 16

export function useLaneWindow(box: RefObject<HTMLElement | null>, total: number): LaneWindow {
  const [size, setSize] = useState({ width: 0, height: 0 })
  /** `null` shows the whole song, also when it gets longer. */
  const [shown, setShown] = useState<{ from: number; scale: number } | null>(null)
  useEffect(() => {
    const element = box.current
    if (!element) return
    const watch = new ResizeObserver(([entry]) => {
      if (entry) setSize({ width: Math.round(entry.contentRect.width), height: Math.round(entry.contentRect.height) })
    })
    watch.observe(element)
    return () => watch.disconnect()
  }, [box])
  const { width, height } = size
  const whole = total / Math.max(1, width)
  const scale = Math.min(shown?.scale ?? whole, whole)
  const from = shown ? Math.min(Math.max(0, shown.from), total - width * scale) : 0

  const now = useRef({ from, scale, whole, width })
  now.current = { from, scale, whole, width }
  const about = useCallback((at: number, times: number) => {
    const held = now.current
    const next = Math.max(QUARTER / CLOSEST, held.scale / times)
    setShown(next >= held.whole ? null : { scale: next, from: held.from + at * (held.scale - next) })
  }, [])
  // React listens for the wheel without the right to keep the page from zooming.
  useEffect(() => {
    const element = box.current
    if (!element) return
    const wheel = (event: WheelEvent) => {
      event.preventDefault()
      const lines = event.deltaMode === 1 ? PIXELS_PER_LINE : 1
      if (event.metaKey || event.ctrlKey) {
        about(event.clientX - element.getBoundingClientRect().left, Math.exp(-event.deltaY * lines * (event.ctrlKey && Math.abs(event.deltaY) < 20 ? 0.01 : 0.002)))
        return
      }
      const by = (Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY) * lines
      const held = now.current
      if (held.scale < held.whole) setShown({ scale: held.scale, from: Math.min(Math.max(0, held.from + by * held.scale), (held.whole - held.scale) * held.width) })
    }
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  }, [about, box])

  return useMemo(
    () => ({
      width,
      height,
      from,
      scale,
      x: (time) => (time - from) / scale,
      time: (x) => from + x * scale,
      zoom: (times) => (times === null ? setShown(null) : about(width / 2, times)),
    }),
    [about, from, height, scale, width],
  )
}
