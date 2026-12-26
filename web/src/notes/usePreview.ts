/** What a gesture shows before the engine has done it, held until the changed notes have come back. */
import { useCallback, useLayoutEffect, useRef, useState } from 'react'
import type { Note } from '../song/notes'
import type { Preview } from './lanes'

/** A command that changed nothing brings no new notes: then the preview goes after this long. */
export const LATEST = 400

export function usePreview(notes: readonly Note[] | null) {
  const [preview, setPreview] = useState<Preview | null>(null)
  /** Counts what is waited for; 0 while nothing is. */
  const waiting = useRef(0)
  const count = useRef(0)

  const show = useCallback((next: Preview | null) => {
    waiting.current = 0
    setPreview(next)
  }, [])

  /** Keeps `next` in sight while `done` runs and its notes are read. */
  const settle = useCallback(async (next: Preview | null, done: Promise<unknown>) => {
    count.current += 1
    const own = count.current
    waiting.current = own
    setPreview(next)
    const finish = () => {
      if (waiting.current !== own) return
      waiting.current = 0
      setPreview(null)
    }
    if ((await done) === null) finish()
    else window.setTimeout(finish, LATEST)
  }, [])

  useLayoutEffect(() => {
    if (!waiting.current) return
    waiting.current = 0
    setPreview(null)
  }, [notes])

  return { preview, show, settle }
}

/** Ends a gesture on Escape, before anything else hears the key. */
export function useEscape(cancel: () => boolean): void {
  const latest = useRef(cancel)
  latest.current = cancel
  useLayoutEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || !latest.current()) return
      event.preventDefault()
      event.stopPropagation()
    }
    window.addEventListener('keydown', down, true)
    return () => window.removeEventListener('keydown', down, true)
  }, [])
}
