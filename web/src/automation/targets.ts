/** What of a track can change over the song: its volume and pan, its sends, its instrument's and effects' parameters. */
import type { Music } from '../music'
import type { Automation, Key, Track } from '../song/model'
import { trackOf } from '../song/model'
import { FADER, LEVEL_MARKS, LOUDEST, PAN, QUIETEST, levelText, panText, type Travel } from '../mixer/fader'
import { isSwitch, isWave, isWhole, stepOf, tidy, travelOf, unitOf } from '../sound/params'
import { targetKey } from '../sound/shown'
import { effectOf, instrumentOf, type Param } from '../sound/sounds'

export type Mark = { value: number; label: string }
export type Target = {
  key: string
  owner: string
  param: string
  /** With whose it is: `Reverb: Decay`. */
  name: string
  /** What it is of, for the list. */
  group: string
  short: string
  keys: readonly Key[]
  /** The value while nothing automates it. */
  value: number
  minimum: number
  maximum: number
  travel: Travel
  tidy: (value: number) => number
  marks: readonly Mark[]
  /** Values without anything between them: choices, on and off. */
  stepped: boolean
  text: (value: number) => string
  /** How a field shows it: a share is written in percent. */
  field: { unit?: string; times: number; step: number }
}

const thousands = (value: number) => (value >= 1000 ? `${value / 1000}k` : String(value))

/** Round numbers over a range: by 1, 2 and 5 in each decade when equal distances are ratios, else about five of one distance. */
function marksOf(param: Param): Mark[] {
  const { minimum, maximum } = param
  const out: number[] = []
  if (isWave(param)) {
    for (let decade = 10 ** Math.floor(Math.log10(minimum)); decade <= maximum; decade *= 10) out.push(...[1, 2, 5].map((times) => Number((times * decade).toPrecision(1))))
  } else {
    const rough = (maximum - minimum) / 4
    const decade = 10 ** Math.floor(Math.log10(rough))
    const step = ([1, 2, 5, 10].find((times) => times * decade >= rough) ?? 10) * decade
    for (let value = Math.ceil(minimum / step) * step; value <= maximum + step / 1e6; value += step) out.push(Number(value.toFixed(3)))
  }
  return out.filter((value) => value >= minimum && value <= maximum).map((value) => ({ value, label: thousands(value) }))
}

export function targetsOf({ song, sounds, phrase, t }: Pick<Music, 'song' | 'sounds' | 'phrase' | 't'>, track: Track): readonly Target[] {
  const out: Target[] = []
  type Rest = Omit<Target, 'key' | 'owner' | 'param' | 'keys' | 'name' | 'short' | 'group'>
  const add = (owner: string, param: string, automations: readonly Automation[], group: string, short: string, name: string, rest: Rest) =>
    out.push({ key: targetKey(owner, param), owner, param, keys: automations.find((one) => one.param === param)?.keys ?? [], group, short, name, ...rest })
  const level = (value: number): Rest => ({
    value,
    minimum: QUIETEST,
    maximum: LOUDEST,
    travel: FADER,
    tidy: (db) => Math.min(LOUDEST, Math.max(QUIETEST, Math.round(db * 10) / 10)),
    marks: LEVEL_MARKS.map((db) => ({ value: db, label: String(db) })),
    stepped: false,
    text: (db) => `${levelText(db)} dB`,
    field: { unit: 'dB', times: 1, step: 0.5 },
  })
  const share = (value: number): Rest => ({
    value,
    minimum: 0,
    maximum: 1,
    travel: { place: (part) => part, value: (place) => Math.round(place * 100) / 100 },
    tidy: (part) => Math.min(1, Math.max(0, Math.round(part * 1000) / 1000)),
    marks: [0, 0.25, 0.5, 0.75, 1].map((part) => ({ value: part, label: `${part * 100}%` })),
    stepped: false,
    text: (part) => `${Math.round(part * 100)}%`,
    field: { unit: '%', times: 100, step: 1 },
  })
  const pan: Rest = {
    value: track.pan,
    minimum: -1,
    maximum: 1,
    travel: PAN,
    tidy: (side) => Math.min(1, Math.max(-1, Math.round(side * 100) / 100)),
    marks: [-1, -0.5, 0, 0.5, 1].map((side) => ({ value: side, label: panText(side) })),
    stepped: false,
    text: panText,
    field: { times: 100, step: 1 },
  }
  const parameter = (param: Param, value: number): Rest => {
    const travel = travelOf(param)
    const unit = (now: number) => unitOf(param, t, now)
    const words = isSwitch(param) ? [t('lane.off'), t('lane.on')] : param.choices?.map((choice) => phrase(choice))
    return {
      value,
      minimum: param.minimum,
      maximum: param.maximum,
      travel,
      tidy: (next) => tidy(param, next),
      marks: words ? words.map((label, at) => ({ value: at, label })) : marksOf(param),
      stepped: isWhole(param),
      text: (now) => words?.[Math.round(now)] ?? `${now} ${unit(now)}`.trimEnd(),
      field: { ...(unit(value) ? { unit: unit(value) } : {}), times: 1, step: stepOf(param, value) },
    }
  }

  add(track.id, 'volume', track.automations, t('lane.track'), t('mixer.volume'), t('mixer.volume'), level(track.volume))
  add(track.id, 'pan', track.automations, t('lane.track'), t('mixer.pan'), t('mixer.pan'), pan)
  for (const send of track.sends) {
    const name = t('lane.sendTo', { name: trackOf(song, send.submix)?.name ?? '' })
    add(send.id, 'level', send.automations, t('mixer.sends'), name, name, level(send.level))
  }
  const { instrument } = track
  const sound = instrumentOf(sounds, instrument?.kind)
  if (instrument && sound) {
    const group = phrase(sound.name)
    for (const param of sound.params) {
      const short = phrase(param.name)
      add(instrument.id, param.param, instrument.automations, group, short, `${group}: ${short}`, parameter(param, instrument.params[param.param] ?? param.default))
    }
  }
  for (const [at, effect] of track.effects.entries()) {
    const known = effectOf(sounds, effect.kind)
    if (!known) continue
    const twins = track.effects.filter((one) => one.kind === effect.kind)
    const group = twins.length > 1 ? `${phrase(known.name)} ${track.effects.slice(0, at + 1).filter((one) => one.kind === effect.kind).length}` : phrase(known.name)
    add(effect.id, 'mix', effect.automations, group, t('sound.amount'), `${group}: ${t('sound.amount')}`, share(effect.mix))
    for (const param of known.params) {
      // `mix` names how much of the effect there is, not the parameter some effects have by that name.
      if (param.param === 'mix') continue
      const short = phrase(param.name)
      add(effect.id, param.param, effect.automations, group, short, `${group}: ${short}`, parameter(param, effect.params[param.param] ?? param.default))
    }
  }
  return out
}
