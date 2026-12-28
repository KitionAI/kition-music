import { useEffect, useMemo, useState } from 'react'
import type { KitEngine } from '@kition/base/editor'
import type { Song } from '../song/model'
import { SongTime, roughTime } from '../song/time'
import { Player, type PlayedSound } from './player'

/** The song's player and its time, kept up with every change of the song, and of the sounds the engine has (`got`). */
export function usePlayer(doc: KitEngine | null, change: number, song: Song | null, got: number): { player: Player; time: SongTime | null } {
  const player = useMemo(() => new Player(document.baseURI), [])
  useEffect(() => () => player.close(), [player])
  const [time, setTime] = useState<SongTime | null>(null)
  const rate = song?.sampleRate
  useEffect(() => {
    if (rate) player.prepare(rate)
  }, [player, rate])
  useEffect(() => {
    if (!doc || !song) return
    let current = true
    const known = song
    const made = doc.invoke<Uint8Array>('playPlan').then(
      (plan) => ({ plan, refusal: null }),
      // The engine says why, after the kind of its error.
      (error: unknown) => ({ plan: null, refusal: (error instanceof Error ? error.message : String(error)).replace(/^[a-z-]+: /, '') }),
    )
    void Promise.all([doc.invoke<string>('songTempos'), made, doc.invoke<string>('playSounds')])
      .then(([tempos, { plan, refusal }, sounds]) => {
        if (!current) return
        const now = new SongTime(JSON.parse(tempos) as [number, number][], known.meters)
        setTime(now)
        player.load(plan, now, known.tracks.map((track) => track.id), known.end, refusal)
        player.setSounds(JSON.parse(sounds) as PlayedSound[], (sound, from, frames) => doc.invoke<Uint8Array>('soundPart', sound.recording ?? sound.instrument, from, frames))
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
    // `song` is read anew with every change.
  }, [doc, change, player, got]) // eslint-disable-line react-hooks/exhaustive-deps
  return { player, time: time ?? (song ? roughTime(song) : null) }
}
