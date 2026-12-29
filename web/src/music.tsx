/** What every part of the editor works with: the open song, its notes and time, the player and the view. */
import { createContext, useContext, type ReactNode } from 'react'
import type { Phrases, Strings } from '@kition/base/editor'
import type { Song } from './song/model'
import type { Notes } from './song/notes'
import type { SongTime } from './song/time'
import type { Player, PlayerState } from './player/player'
import type { ImportMidi } from './recordings/MidiImport'
import type { Recordings } from './recordings/useRecordings'
import type { Sounds } from './sound/sounds'
import type { Sent } from './view/sent'
import { useStore, type Store } from './view/store'
import type { View } from './view/view'

export type Step = { command: string; params: Record<string, unknown> }

export type Music = {
  song: Song
  /** The notes of every pattern; a pattern's list is the same object until one of its notes changes. */
  notes: Notes
  time: SongTime
  player: Player
  view: Store<View>
  sounds: Sounds
  recordings: Recordings
  /** Adds the tracks of a MIDI file to this song; nothing, when another has taken its place. */
  importMidi: ImportMidi
  /** What was sent to this song and is not drawn yet. Another document has another. */
  sent: Sent
  /** Runs a command of the engine as one step to undo. Its answer; `null` when it was refused, which the person is told. */
  run: <R = Record<string, unknown>>(command: string, params: Record<string, unknown>) => Promise<R | null>
  /**
   * Runs several commands as one step to undo: all, or none. A later step names what the first one made
   * as `$0`, the second `$1`. What each answered.
   */
  steps: (steps: readonly Step[]) => Promise<readonly Record<string, unknown>[] | null>
  readOnly: boolean
  t: Strings
  /** The engine's own names (instruments, effects, parameters, drums) in the person's language. */
  phrase: Phrases
}

const MusicContext = createContext<Music | null>(null)

export function MusicProvider({ value, children }: { value: Music; children: ReactNode }) {
  return <MusicContext.Provider value={value}>{children}</MusicContext.Provider>
}

export function useMusic(): Music {
  const music = useContext(MusicContext)
  if (!music) throw new Error('useMusic outside the editor')
  return music
}

/** A part of what is shown; the component is drawn again when that part changes. */
export function useView<R>(pick: (view: View) => R): R {
  return useStore(useMusic().view, pick)
}

export function usePlayerState<R>(pick: (state: PlayerState) => R): R {
  return useStore(useMusic().player.state, pick)
}
