import { useEffect, useMemo, useState } from 'react'
import type { KitEngine } from '@kition/base/editor'
import type { Song } from '../song/model'
import { SongTime, roughTime } from '../song/time'
import { Player, type PlayedSound, type Tail } from './player'

/** The editor's player, silent until it is given a song (`usePlayed`). */
export function usePlayer(): Player {
  const player = useMemo(() => new Player(document.baseURI), [])
  useEffect(() => () => player.close(), [player])
  return player
}

/** Gives the player the open song with every change of it, and of the sounds the engine has (`got`). The song's time. */
export function usePlayed(player: Player, doc: KitEngine | null, change: number, song: Song | null, got: number): SongTime | null {
  const [told, setTold] = useState<{ doc: KitEngine; time: SongTime } | null>(null)
  const rate = song?.sampleRate
  // Before anything tells the player of the next song.
  useEffect(() => () => player.reset(), [doc, player])
  useEffect(() => {
    if (rate) player.prepare(rate)
  }, [player, rate])
  useEffect(() => {
    if (!doc || !song) return
    let current = true
    const known = song
    // Those that come after this are told of by the next look.
    const { arrivals } = player
    const made = doc.invoke<Uint8Array>('playPlan').then(
      (plan) => ({ plan, refusal: null }),
      // The engine says why, after the kind of its error.
      (error: unknown) => ({ plan: null, refusal: (error instanceof Error ? error.message : String(error)).replace(/^[a-z-]+: /, '') }),
    )
    const loaded = Promise.all([doc.invoke<string>('songTempos'), made, doc.invoke<string>('playSounds')])
      .then(([tempos, { plan, refusal }, sounds]) => {
        if (!current) return
        const now = new SongTime(JSON.parse(tempos) as [number, number][], known.meters)
        setTold({ doc, time: now })
        player.load(plan, now, known.tracks.map((track) => track.id), known.end, async () => JSON.parse(await doc.invoke<string>('playTail')) as Tail, refusal)
        player.setSounds(JSON.parse(sounds) as PlayedSound[], (sound, from, frames) => doc.invoke<Uint8Array>('soundPart', sound.recording ?? sound.instrument, from, frames), arrivals)
      })
      .catch(() => undefined)
    // What is played right after a change is the song with it.
    const letGo = player.expect(loaded)
    return () => {
      current = false
      letGo()
    }
    // `song` is read anew with every change.
  }, [doc, change, player, got]) // eslint-disable-line react-hooks/exhaustive-deps
  return told?.doc === doc ? told.time : song ? roughTime(song) : null
}
