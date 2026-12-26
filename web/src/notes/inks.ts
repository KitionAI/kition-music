/** The theme's colours for what is drawn on a canvas, read again when the host changes them. */
import { useEffect, useState } from 'react'

export type Inks = { surface: string; shade: string; border: string; text: string; muted: string; primary: string; soft: string; font: string }

const TOKENS: Readonly<Record<keyof Inks, string>> = {
  surface: '--kit-surface',
  shade: '--kit-canvas',
  border: '--kit-border',
  text: '--kit-text',
  muted: '--kit-text-muted',
  primary: '--kit-primary',
  soft: '--kit-primary-soft',
  font: '--kit-font-sans',
}

function read(): Inks {
  const style = getComputedStyle(document.documentElement)
  return Object.fromEntries(Object.entries(TOKENS).map(([name, token]) => [name, style.getPropertyValue(token).trim()])) as Inks
}

export function useInks(): Inks {
  const [inks, setInks] = useState(read)
  useEffect(() => {
    const again = () => setInks((before) => {
      const now = read()
      return (Object.keys(now) as (keyof Inks)[]).every((name) => now[name] === before[name]) ? before : now
    })
    again()
    const watch = new MutationObserver(again)
    watch.observe(document.documentElement, { attributes: true })
    return () => watch.disconnect()
  }, [])
  return inks
}

type Rgb = readonly [number, number, number]
let probe: CanvasRenderingContext2D | null = null
const known = new Map<string, Rgb>()

function rgb(css: string): Rgb {
  const found = known.get(css)
  if (found) return found
  probe ??= Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })
  if (!probe) return [128, 128, 128]
  probe.fillStyle = css
  probe.fillRect(0, 0, 1, 1)
  const [red = 0, green = 0, blue = 0] = probe.getImageData(0, 0, 1, 1).data
  known.set(css, [red, green, blue])
  return [red, green, blue]
}

/** `share` of `over` on `under`, as a solid colour. */
export function mixed(under: string, over: string, share: number): string {
  const [a, b] = [rgb(under), rgb(over)]
  return `rgb(${a.map((part, at) => Math.round(part + (b[at]! - part) * share)).join(' ')})`
}

/** The relative luminance, by which contrast is measured. */
function light(css: string): number {
  const [red, green, blue] = rgb(css).map((part) => (part / 255 <= 0.04045 ? part / 255 / 12.92 : ((part / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number]
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue
}
const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)

const CLEAR = 3.2
export const darker = (a: string, b: string) => light(a) < light(b)
/** The theme's text colour, or its ground colour where that is read more easily on `ground`. */
export function legible(ground: string, { text, surface }: Inks): string {
  const [on, own, other] = [light(ground), light(text), light(surface)]
  return contrast(own, on) >= Math.min(CLEAR, contrast(other, on)) ? text : surface
}
