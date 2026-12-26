/**
 * What was sent to the song and is not in what is drawn yet, by the object and the field it is for:
 * every control of a field shows it, and goes on from it. Each document has its own.
 */

/** An answered command that is not drawn by then never is (milliseconds). */
const LATEST = 2_000

/** What a value is drawn from: the notes are read after the rest of the song. */
export type Source = 'song' | 'notes'
type Entry = { value: unknown; from: Source; /** The revision of the engine that has it; `null` until it has answered. */ revision: number | null }

export type Sent = {
  subscribe: (listener: () => void) => () => void
  /** What was sent last for a field (`<object> <field>`), while it is not drawn yet; else `own`, the song's value. */
  latest: <T>(field: string, own: T) => T
  /** Keeps `value` for the fields a command sets, until the song that has it is drawn. The answer is `null` when it was refused. */
  put: (fields: readonly string[], value: unknown, answer: Promise<unknown>, from?: Source) => void
  /** What is read from `from` is drawn as it is at `revision`. */
  drawn: (from: Source, revision: number) => void
}

/** `revision` tells the engine's own, which has every command it has answered. */
export function createSent(revision: () => number): Sent {
  const all = new Map<string, Entry>()
  const shown: Record<Source, number> = { song: -1, notes: -1 }
  const listeners = new Set<() => void>()
  const tell = () => {
    for (const listener of [...listeners]) listener()
  }
  const drop = (over: (entry: Entry) => boolean) => {
    const gone = [...all].filter(([, entry]) => over(entry))
    for (const [field] of gone) all.delete(field)
    if (gone.length) tell()
  }
  return {
    subscribe: (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    latest: <T>(field: string, own: T) => {
      const entry = all.get(field)
      return entry ? (entry.value as T) : own
    },
    put: (fields, value, answer, from = 'song') => {
      const mine: Entry = { value, from, revision: null }
      const forget = () => drop((entry) => entry === mine)
      for (const field of fields) all.set(field, mine)
      tell()
      void answer.then((said) => {
        mine.revision = revision()
        if (said === null || shown[from] >= mine.revision) forget()
        else window.setTimeout(forget, LATEST)
      }, forget)
    },
    drawn: (from, now) => {
      shown[from] = now
      drop((entry) => entry.from === from && entry.revision !== null && entry.revision <= now)
    },
  }
}
