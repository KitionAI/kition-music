/**
 * The open song as the editor reads it: the engine's `inspect`, with what it leaves out filled in.
 * Positions and lengths in the music are `kdm.Beat` units, `QUARTER` to a quarter note.
 */

/** Beat units in a quarter note. */
export const QUARTER = 10_080
/** Clock time in a second, the unit of the engine's `duration` (`kdm.Tick`). */
export const TICKS_PER_SECOND = 254_016_000_000

export type Key = { time: number; value: number; easing?: unknown }
export type Automation = { id: string; param: string; keys: readonly Key[] }
export type Clip = {
  id: string
  start: number
  duration: number
  /** What it plays: a pattern, or on an audio track a recording. */
  pattern: string | null
  recording: string | null
  /** How far into that it starts. */
  sourceIn: number
  gain: number
  fadeIn: number
  fadeOut: number
  muted: boolean
}
export type Instrument = { id: string; kind: string; preset: string | null; /** What a sampler plays. */ recording: string | null; params: Readonly<Record<string, number>>; automations: readonly Automation[] }
export type Effect = { id: string; kind: string; enabled: boolean; mix: number; params: Readonly<Record<string, number>>; automations: readonly Automation[] }
export type Send = { id: string; submix: string | null; level: number; preFader: boolean; automations: readonly Automation[] }
export type TrackKind = 'instrument' | 'audio' | 'submix' | 'master'
export type Track = {
  id: string
  name: string
  kind: TrackKind
  color: string | null
  volume: number
  pan: number
  muted: boolean
  solo: boolean
  /** The submix it plays into; `null` for the master. */
  output: string | null
  instrument: Instrument | null
  effects: readonly Effect[]
  sends: readonly Send[]
  automations: readonly Automation[]
  /** In the order they start. */
  clips: readonly Clip[]
}
export type Section = { id: string; name: string; color: string | null; start: number; duration: number; fit: 'fixed' | 'repeat'; phrase: number | null }
export type Pattern = { id: string; name: string; duration: number; swing: number | null; notes: number; lowest: number | null; highest: number | null; clips: number }
/** A sound from a file. `asset` names its bytes, which the host keeps. */
export type Recording = { id: string; name: string; asset: string; seconds: number; clips: number }
export type Tempo = { start: number; bpm: number; ramp: boolean }
export type Meter = { start: number; numerator: number; denominator: number }

export type Song = {
  name: string
  tonic: string | null
  scale: string | null
  swing: number
  swingGrid: 'eighth' | 'sixteenth'
  sampleRate: number
  /** Where the last clip or section ends. */
  end: number
  seconds: number
  bars: number
  tempos: readonly Tempo[]
  meters: readonly Meter[]
  sections: readonly Section[]
  tracks: readonly Track[]
  patterns: readonly Pattern[]
  recordings: readonly Recording[]
}

type Raw = Readonly<Record<string, unknown>>
const number = (value: unknown, otherwise = 0) => (typeof value === 'number' ? value : otherwise)
const text = (value: unknown) => (typeof value === 'string' ? value : null)
const list = <T>(value: unknown, of: (raw: Raw) => T): readonly T[] => (Array.isArray(value) ? value.map((raw) => of(raw as Raw)) : [])
const table = (value: unknown) => (value && typeof value === 'object' ? (value as Readonly<Record<string, number>>) : {})

/** A color of the song, `{"rgb": "#RRGGBB"}`, as CSS. */
function css(value: unknown): string | null {
  return text((value as { rgb?: unknown } | null | undefined)?.rgb)
}

const automations = (value: unknown) => list(value, (raw): Automation => ({ id: String(raw.id), param: String(raw.param), keys: list(raw.keys, (key) => ({ time: number(key.time), value: number(key.value), ...(key.easing === undefined ? {} : { easing: key.easing }) })) }))

function track(raw: Raw): Track {
  const made = raw.instrument as Raw | undefined
  return {
    id: String(raw.id),
    name: String(raw.name ?? ''),
    kind: (text(raw.kind) ?? 'instrument') as TrackKind,
    color: css(raw.color),
    volume: number(raw.volume),
    pan: number(raw.pan),
    muted: raw.muted === true,
    solo: raw.solo === true,
    output: text(raw.output),
    instrument: made ? { id: String(made.id), kind: String(made.kind), preset: text(made.preset), recording: text(made.recording), params: table(made.params), automations: automations(made.automations) } : null,
    effects: list(raw.effects, (effect) => ({ id: String(effect.id), kind: String(effect.kind), enabled: effect.enabled !== false, mix: number(effect.mix, 1), params: table(effect.params), automations: automations(effect.automations) })),
    sends: list(raw.sends, (send) => ({ id: String(send.id), submix: text(send.submix), level: number(send.level), preFader: send.preFader === true, automations: automations(send.automations) })),
    automations: automations(raw.automations),
    clips: list(raw.clips, (clip) => ({
      id: String(clip.id),
      start: number(clip.start),
      duration: number(clip.duration),
      pattern: text(clip.pattern),
      recording: text(clip.recording),
      sourceIn: number(clip.sourceIn),
      gain: number(clip.gain),
      fadeIn: number(clip.fadeIn),
      fadeOut: number(clip.fadeOut),
      muted: clip.muted === true,
    })),
  }
}

/** The song in the engine's `inspect`. */
export function songOf(raw: Raw): Song {
  return {
    name: String(raw.name ?? ''),
    tonic: text(raw.tonic),
    scale: text(raw.scale),
    swing: number(raw.swing),
    swingGrid: raw.swingGrid === 'sixteenth' ? 'sixteenth' : 'eighth',
    sampleRate: number(raw.sampleRate, 48_000),
    end: number(raw.end),
    seconds: number(raw.duration) / TICKS_PER_SECOND,
    bars: number(raw.bars),
    tempos: list(raw.tempos, (tempo) => ({ start: number(tempo.start), bpm: number(tempo.bpm, 120), ramp: tempo.ramp === true })),
    meters: list(raw.meters, (meter) => ({ start: number(meter.start), numerator: number(meter.numerator, 4), denominator: number(meter.denominator, 4) })),
    sections: list(raw.sections, (section) => ({
      id: String(section.id),
      name: String(section.name ?? ''),
      color: css(section.color),
      start: number(section.start),
      duration: number(section.duration),
      fit: section.fit === 'repeat' ? 'repeat' : 'fixed',
      phrase: typeof section.phrase === 'number' ? section.phrase : null,
    })),
    tracks: list(raw.tracks, track),
    patterns: list(raw.patterns, (pattern) => ({
      id: String(pattern.id),
      name: String(pattern.name ?? ''),
      duration: number(pattern.duration, 4 * QUARTER),
      swing: typeof pattern.swing === 'number' ? pattern.swing : null,
      notes: number(pattern.notes),
      lowest: typeof pattern.lowest === 'number' ? pattern.lowest : null,
      highest: typeof pattern.highest === 'number' ? pattern.highest : null,
      clips: number(pattern.clips),
    })),
    recordings: list(raw.recordings, (recording) => ({
      id: String(recording.id),
      name: String(recording.name ?? ''),
      asset: text((recording.asset as Raw | undefined)?.asset) ?? '',
      seconds: number(recording.duration) / TICKS_PER_SECOND,
      clips: number(recording.clips),
    })),
  }
}

/** How many tracks a person made: all but the master, which every song has. */
export const madeTracks = (song: Song) => song.tracks.filter((one) => one.kind !== 'master').length
export const trackOf = (song: Song, id: string | null) => song.tracks.find((one) => one.id === id) ?? null
export const patternOf = (song: Song, id: string | null) => song.patterns.find((one) => one.id === id) ?? null
export const recordingOf = (song: Song, id: string | null) => song.recordings.find((one) => one.id === id) ?? null
/** What a clip is called: as what it plays. */
export const clipName = (song: Song, clip: Clip) => (clip.recording ? recordingOf(song, clip.recording) : patternOf(song, clip.pattern))?.name ?? '?'
/** What a clip plays, as `clip.add` takes it. */
export const playedBy = (clip: Clip) => (clip.recording ? { recording: clip.recording } : { pattern: clip.pattern })

/** A clip with the track it is on. */
export function clipOf(song: Song, id: string | null): { clip: Clip; track: Track } | null {
  for (const one of song.tracks) {
    const clip = one.clips.find((each) => each.id === id)
    if (clip) return { clip, track: one }
  }
  return null
}

/** A fade over a stretch of the song: it begins or ends at `at`. */
export type Fade = { at: number; duration: number }
/** What of a clip's sound goes on over its ends: where the first of the clips it is a part of starts, and the fades it is in. */
export type Joined = { from: number; rise: Fade | null; fall: Fade | null }

/** Whether `next` goes on with what `clip` plays, as the second part of a split clip does; as the engine sees it. */
function continues(song: Song, clip: Clip, next: Clip): boolean {
  if (next.start !== clip.start + clip.duration || clip.muted || next.muted || next.pattern !== clip.pattern || next.recording !== clip.recording) return false
  const apart = clip.sourceIn + clip.duration - next.sourceIn
  return clip.recording ? apart === 0 : apart % (patternOf(song, clip.pattern)?.duration ?? 1) === 0
}

/** Each clip of a track with what goes on in it. A fade that is longer than its clip goes on until the next has one of its own. */
export function joined(song: Song, clips: readonly Clip[]): readonly Joined[] {
  const goesOn = clips.map((clip, at) => at > 0 && continues(song, clips[at - 1]!, clip))
  const out: Joined[] = []
  for (const [at, clip] of clips.entries()) {
    const before = goesOn[at] ? out[at - 1] : undefined
    const rise = before?.rise && before.rise.at + before.rise.duration > clip.start ? before.rise : null
    out.push({ from: before?.from ?? clip.start, rise: clip.fadeIn ? { at: clip.start, duration: clip.fadeIn } : rise, fall: null })
  }
  for (let at = clips.length - 1; at >= 0; at -= 1) {
    const clip = clips[at]!
    const end = clip.start + clip.duration
    const after = goesOn[at + 1] ? out[at + 1] : undefined
    const fall = after?.fall && after.fall.at - after.fall.duration < end ? after.fall : null
    out[at] = { ...out[at]!, fall: clip.fadeOut ? { at: end, duration: clip.fadeOut } : fall }
  }
  return out
}

/** The names of the twelve pitches; a black key is named by the sharp. */
const PITCHES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']
/** `60` as `C4`. */
export const pitchName = (pitch: number) => `${PITCHES[((pitch % 12) + 12) % 12]}${Math.floor(pitch / 12) - 1}`
export const isBlackKey = (pitch: number) => [1, 3, 6, 8, 10].includes(((pitch % 12) + 12) % 12)

/** `95.4` seconds as `1:35`. */
export function clock(seconds: number): string {
  const whole = Math.round(seconds)
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`
}
