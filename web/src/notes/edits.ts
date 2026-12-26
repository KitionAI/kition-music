/** Changes to the notes that are selected, or to all of the pattern when none is. */
import type { Music } from '../music'
import type { Note } from '../song/notes'
import type { Shown } from './shown'

export function selectedOf(shown: Shown, selected: readonly string[]): readonly Note[] {
  const ids = new Set(selected)
  return (shown.notes ?? []).filter((note) => ids.has(note.id))
}

export async function quantize({ run, view }: Music, shown: Shown): Promise<void> {
  const { grid, notes: selected } = view.get()
  const chosen = selectedOf(shown, selected)
  if (grid > 0) await run('note.quantize', { grid, ...(chosen.length ? { ids: chosen.map((note) => note.id) } : { pattern: shown.pattern.id }) })
}

/** As a hand plays them: a little early or late, a little louder or softer. Each press gives another performance. */
export async function humanize({ run, view }: Music, shown: Shown): Promise<void> {
  const chosen = selectedOf(shown, view.get().notes)
  const seed = Math.floor(Math.random() * 2 ** 31)
  await run('note.humanize', { seed, ...(chosen.length ? { ids: chosen.map((note) => note.id) } : { pattern: shown.pattern.id }) })
}

export const mute = ({ run }: Music, notes: readonly Note[], muted: boolean) => run('note.set', { notes: notes.map(({ id }) => ({ id, muted })) })
export const loudness = ({ run }: Music, notes: readonly Note[], velocity: number) => run('note.set', { notes: notes.map(({ id }) => ({ id, velocity })) })
