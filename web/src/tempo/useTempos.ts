/** The song's tempos, as they are and as an edit makes them: one command, so one step to undo, for each. */
import { useDraft } from '../mixer/draft'
import { useMusic } from '../music'
import type { Tempo } from '../song/model'

type Edit = (tempos: readonly Tempo[]) => readonly Tempo[]

export type Tempos = {
  all: readonly Tempo[]
  /** The same without what is only shown. */
  latest: () => readonly Tempo[]
  /** Only shows what `edit` would make of them. */
  look: (edit: Edit) => void
  change: (edit: Edit) => void
}

export function useTempos(): Tempos {
  const { song, run } = useMusic()
  const { shown, latest, preview, put } = useDraft('song tempos', song.tempos, (tempos) =>
    run('song.setTempo', { tempos: tempos.map(({ start, bpm, ramp }) => ({ start, bpm, ...(ramp ? { ramp } : {}) })) }),
  )
  return { all: shown, latest, look: (edit) => preview(edit(latest())), change: (edit) => put(edit(latest())) }
}
