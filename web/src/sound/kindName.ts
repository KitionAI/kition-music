import type { Music } from '../music'
import type { Track } from '../song/model'
import { instrumentOf } from './sounds'

/** What a track is, under its name: its instrument, or its kind. */
export function kindName({ sounds, phrase, t }: Pick<Music, 'sounds' | 'phrase' | 't'>, track: Track): string {
  if (track.kind !== 'instrument') return t(`track.${track.kind}`)
  const sound = instrumentOf(sounds, track.instrument?.kind)
  return sound ? phrase(sound.name) : (track.instrument?.kind ?? '')
}
