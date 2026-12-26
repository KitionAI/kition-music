/** The pattern the note editors show, with what they need to know of its clip, track and instrument. */
import { useEffect, useMemo } from 'react'
import { useMusic, useView, type Music } from '../music'
import { trackColour } from '../song/colour'
import { QUARTER, clipOf, patternOf, pitchName, trackOf, type Clip, type Pattern, type Track } from '../song/model'
import type { Note } from '../song/notes'
import { SongTime } from '../song/time'
import { instrumentOf } from '../sound/sounds'
import { keyOf, type Key } from './scale'

export type Shown = {
  pattern: Pattern
  /** The clip it is shown through; `null` when none is chosen. */
  clip: Clip | null
  /** The track that sounds it. */
  track: Track | null
  /** `null` until the engine has answered them. */
  notes: readonly Note[] | null
  /** The pattern's own time: it starts on a bar, in the time signature of the place it is played at. */
  time: SongTime
  /** A bar and a counted beat of it. */
  bar: number
  beat: number
  colour: string
  /** The drums by pitch, when a drum kit plays it. */
  drums: ReadonlyMap<number, string> | null
  lowest: number
  highest: number
  key: Key | null
}

/** The track's instrument plays it: the clip's track, else the first that plays the pattern, else the chosen one. */
function trackOfPattern({ song }: Music, pattern: string, clip: string | null, chosen: string | null): Track | null {
  return clipOf(song, clip)?.track ?? song.tracks.find((track) => track.clips.some((one) => one.pattern === pattern)) ?? trackOf(song, chosen)
}

export function useShown(): Shown | null {
  const music = useMusic()
  const { song, notes, sounds, time, view, phrase } = music
  const chosen = useView((shown) => shown.pattern)
  const through = useView((shown) => shown.clip)
  const track = useView((shown) => shown.track)
  const shown = useMemo<Shown | null>(() => {
    const pattern = patternOf(song, chosen)
    if (!pattern) return null
    const found = clipOf(song, through)?.clip ?? null
    const clip = found?.pattern === pattern.id ? found : null
    const plays = trackOfPattern(music, pattern.id, clip?.id ?? null, track)
    const sound = instrumentOf(sounds, plays?.instrument?.kind)
    const { numerator, denominator } = time.meterAt(clip?.start ?? 0)
    const own = new SongTime([], [{ start: 0, numerator, denominator }])
    const drums = sound?.drums?.length ? new Map(sound.drums.map((drum) => [drum.pitch, phrase(drum.name)])) : null
    return {
      pattern,
      clip,
      track: plays,
      notes: notes.get(pattern.id) ?? null,
      time: own,
      bar: own.barAt(0),
      beat: own.beatAt(0),
      colour: plays ? trackColour(song, plays) : 'gray',
      drums,
      lowest: drums ? Math.min(...drums.keys()) : (sound?.lowest ?? 0),
      highest: drums ? Math.max(...drums.keys()) : (sound?.highest ?? 127),
      key: keyOf(song),
    }
  }, [chosen, music, notes, phrase, song, sounds, through, time, track])

  // Lets go of notes that are gone (undone, or of the pattern shown before).
  const there = shown?.notes
  useEffect(() => {
    if (!there) return
    const { notes: selected } = view.get()
    if (!selected.length) return
    const ids = new Set(there.map((note) => note.id))
    if (!selected.every((id) => ids.has(id))) view.set({ notes: selected.filter((id) => ids.has(id)) })
  }, [there, view])
  return shown
}

/** What a pitch is called here: the drum, else the note. */
export const nameOf = ({ drums }: Pick<Shown, 'drums'>, pitch: number) => drums?.get(pitch) ?? pitchName(pitch)

/** A length in counted beats, `1.5`. */
export const beatsOf = ({ beat }: Pick<Shown, 'beat'>, duration: number) => String(Math.round((duration / beat) * 100) / 100)

/** The grid new notes are laid on: the one chosen, else sixteenths. */
export const stepOf = (grid: number) => grid || QUARTER / 4

/** Where in the pattern the song is now; `null` when it is not in the clip that is shown. */
export function placeIn({ clip, pattern }: Shown, beat: number): number | null {
  if (!clip || beat < clip.start || beat >= clip.start + clip.duration) return null
  return (beat - clip.start + clip.sourceIn) % pattern.duration
}

/** The song's beat at which the clip plays `place` of its pattern: in the round that is heard now, else in the first. */
export function beatOfPlace({ clip, pattern }: Shown, place: number, now: number): number | null {
  if (!clip) return null
  const ahead = place - (clip.sourceIn % pattern.duration)
  const first = clip.start + (ahead < 0 ? ahead + pattern.duration : ahead)
  const inClip = (beat: number) => beat >= clip.start && beat < clip.start + clip.duration
  if (inClip(now)) {
    const round = first + (Math.floor((now - clip.start + (clip.sourceIn % pattern.duration)) / pattern.duration) - (ahead < 0 ? 1 : 0)) * pattern.duration
    if (inClip(round)) return round
  }
  return inClip(first) ? first : null
}
