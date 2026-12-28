/** The notes of the song's patterns, read again only for patterns that changed. */
import { useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { KitEngine } from '@kition/base/editor'
import type { Sent } from '../view/sent'

export type Note = { id: string; start: number; duration: number; pitch: number; velocity: number; muted: boolean }
/** The notes by pattern, each in the order they start. */
export type Notes = ReadonlyMap<string, readonly Note[]>

type Answer = Record<string, { print: string; notes: [string, number, number, number, number, boolean][] }>
const NONE: Notes = new Map()

/**
 * The notes of every pattern at the revision `change`. A pattern nobody touched keeps the same list,
 * so what is drawn of it need not be drawn again. `sent` is told once they are drawn.
 */
export function useNotes(doc: KitEngine | null, change: number, patterns: readonly { id: string }[], sent: Sent): Notes {
  const kept = useRef<{ doc: KitEngine | null; prints: Map<string, string> }>({ doc: null, prints: new Map() })
  const [notes, setNotes] = useState<Notes>(NONE)
  const ids = useRef(patterns)
  ids.current = patterns
  useEffect(() => {
    if (!doc) return
    if (kept.current.doc !== doc) kept.current = { doc, prints: new Map() }
    const { prints } = kept.current
    let current = true
    const { revision } = doc.info
    void doc
      .invoke<string>('patternNotes', JSON.stringify(Object.fromEntries(prints)))
      .then((answer) => {
        if (!current || kept.current.doc !== doc) return
        const read = Object.entries(JSON.parse(answer) as Answer)
        const there = new Set(ids.current.map((pattern) => pattern.id))
        // At once, so that nothing of them is on its way and drawn, nor neither.
        flushSync(() =>
          setNotes((before) => {
            const next = new Map([...before].filter(([id]) => there.has(id)))
            for (const [id, { print, notes: all }] of read) {
              prints.set(id, print)
              next.set(id, all.map(([note, start, duration, pitch, velocity, muted]) => ({ id: note, start, duration, pitch, velocity, muted })))
            }
            for (const id of [...prints.keys()]) if (!there.has(id)) prints.delete(id)
            return read.length || next.size !== before.size ? next : before
          }),
        )
        sent.drawn('notes', revision)
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change, sent])
  return notes
}
