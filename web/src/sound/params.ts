/** How the parameters of instruments and effects are shown: their travel, their numbers, their groups. */
import type { Travel } from '../mixer/fader'
import { pitchName } from '../song/model'
import type { Param, Sound } from './sounds'

/** From this many times the least on, equal distances are equal ratios: pitches and times are heard that way. */
const RATIO = 10
/** Whether its travel goes by ratios. */
export const isWave = (param: Param) => param.minimum > 0 && param.maximum / param.minimum >= RATIO

/** On or off. The engine lists such a parameter as a number from 0 to 1. */
export const isSwitch = (param: Param) => !param.choices && !param.unit && param.minimum === 0 && param.maximum === 1 && (/(^|\.)on$/.test(param.param) || param.param === 'truePeak' || param.param === 'oneShot')
/** Whether it has only whole values. */
export const isWhole = (param: Param) => isSwitch(param) || param.choices !== undefined || param.param === 'stages'

/** `value` as the person means it: in range, with no more digits than are heard. */
export function tidy(param: Param, value: number): number {
  const kept = Math.min(param.maximum, Math.max(param.minimum, value))
  if (isWhole(param)) return Math.round(kept)
  const digits = isWave(param) ? Math.max(0, 2 - Math.floor(Math.log10(Math.max(kept, 1e-6)))) : param.maximum - param.minimum >= 100 ? 0 : param.maximum - param.minimum > 10 ? 1 : 2
  const by = 10 ** Math.min(3, digits)
  return Math.min(param.maximum, Math.max(param.minimum, Math.round(kept * by) / by))
}

export function travelOf(param: Param): Travel {
  const { minimum, maximum } = param
  if (!isWave(param)) return { place: (value) => (value - minimum) / (maximum - minimum), value: (place) => tidy(param, minimum + place * (maximum - minimum)) }
  const whole = Math.log(maximum / minimum)
  return { place: (value) => Math.log(Math.max(value, minimum) / minimum) / whole, value: (place) => tidy(param, minimum * Math.exp(place * whole)) }
}

/** What an arrow key moves a field by. */
export function stepOf(param: Param, value: number): number {
  if (isWhole(param) || param.unit === 'semitone') return 1
  if (isWave(param)) return 10 ** Math.max(-2, Math.floor(Math.log10(Math.max(value, param.minimum))) - 1)
  const range = param.maximum - param.minimum
  return range >= 100 ? 1 : range > 10 ? 0.5 : 0.01
}

/** The unit as the editor writes it: `semitone` and `bpm` are words, and a key of the keyboard is called by its name. */
export const unitOf = (param: Param, t: (key: string) => string, value: number) =>
  param.param === 'root' ? pitchName(Math.round(value)) : param.unit === 'semitone' || param.unit === 'bpm' ? t(`unit.${param.unit}`) : param.unit

export type Group = { name: string | null; params: readonly Param[] }

/** `Band 1` of `Band 1 Type`, `Tremolo` of `Tremolo Rate`. */
const headOf = (name: string) => /^(\w+ \d+) /.exec(name)?.[1] ?? name.split(' ')[0]!

/** Parameters that follow one another and whose names begin alike are a group; the others stay between them, in the order given. */
export function groupsOf(params: readonly Param[]): readonly Group[] {
  const groups: { name: string | null; params: Param[] }[] = []
  for (const param of params) {
    const head = headOf(param.name)
    const last = groups.at(-1)
    if (last?.name === head) last.params.push(param)
    else groups.push({ name: head, params: [param] })
  }
  const out: { name: string | null; params: Param[] }[] = []
  for (const group of groups) {
    if (group.params.length > 1) out.push(group)
    else if (out.at(-1)?.name === null) out.at(-1)!.params.push(...group.params)
    else out.push({ name: null, params: group.params })
  }
  return out
}

/** A group's parameter without the group's name: `Type` of `Band 1 Type`; the name itself when that is all of it. */
export const shortName = (group: Group, param: Param) => (group.name && param.name.startsWith(`${group.name} `) ? param.name.slice(group.name.length + 1) : param.name)

/** Whether many groups hold the same parameters, as the bands of an equalizer: they are shown as rows under one another. */
export function isBank(groups: readonly Group[]): boolean {
  const named = groups.filter((group) => group.name !== null)
  const shape = (group: Group) => group.params.map((param) => shortName(group, param)).join()
  return named.length >= 3 && named.every((group) => shape(group) === shape(named[0]!))
}

/** What the parameters of an instrument are when nobody changed them: the preset's, else the sound's own. */
export function ownValues(sound: Sound, preset: string | null): Readonly<Record<string, number>> {
  const chosen = sound.presets.find((one) => one.preset === preset)
  return { ...Object.fromEntries(sound.params.map((param) => [param.param, param.default])), ...chosen?.params }
}
