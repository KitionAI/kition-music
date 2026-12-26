/** Where the sound of a track goes: what is heard beside a solo, and where it can go without a circle. */
import type { Song, Track } from '../song/model'

const masterOf = (song: Song) => song.tracks.find((track) => track.kind === 'master')?.id ?? ''

/** The tracks a track plays into and is sent to. */
function feeds(song: Song, track: Track): string[] {
  if (track.kind === 'master') return []
  return [track.output ?? masterOf(song), ...track.sends.flatMap((send) => (send.submix ? [send.submix] : []))]
}

function reached(from: readonly string[], next: (id: string) => readonly string[]): Set<string> {
  const seen = new Set<string>()
  const waiting = [...from]
  for (let id = waiting.pop(); id !== undefined; id = waiting.pop()) {
    if (seen.has(id)) continue
    seen.add(id)
    waiting.push(...next(id))
  }
  return seen
}

/** The tracks another track's solo leaves out; the same rule as the engine's mixer (`Graph::heard`). */
export function leftOut(song: Song): ReadonlySet<string> {
  const soloed = song.tracks.filter((track) => track.solo && track.kind !== 'master').map((track) => track.id)
  if (!soloed.length) return new Set()
  const ways = new Map(song.tracks.map((track) => [track.id, feeds(song, track)]))
  const fed = reached(soloed, (id) => ways.get(id) ?? [])
  const feeding = reached(soloed, (id) => song.tracks.filter((track) => ways.get(track.id)?.includes(id)).map((track) => track.id))
  const master = masterOf(song)
  return new Set(song.tracks.filter((track) => track.id !== master && !fed.has(track.id) && !feeding.has(track.output ?? master)).map((track) => track.id))
}

/** The submixes `track` can play into or be sent to: not itself, nor one whose sound comes back to it. */
export function submixesFor(song: Song, track: Track): readonly Track[] {
  const ways = new Map(song.tracks.map((one) => [one.id, feeds(song, one)]))
  return song.tracks.filter((one) => one.kind === 'submix' && one.id !== track.id && !reached([one.id], (id) => ways.get(id) ?? []).has(track.id))
}
