/** The instruments and effects there are, as the engine's `preset.list` tells them. */
import { useEffect, useState } from 'react'
import type { KitEngine } from '@kition/base/editor'

export type Param = { param: string; name: string; minimum: number; maximum: number; default: number; unit?: string; choices?: readonly string[] }
export type Preset = { preset: string; name: string; params: Readonly<Record<string, number>> }
export type Sound = {
  kind: string
  name: string
  params: readonly Param[]
  presets: readonly Preset[]
  /** The range an instrument is made for. */
  lowest?: number
  highest?: number
  /** The drums of a drum kit, by the pitch that plays each. */
  drums?: readonly { pitch: number; name: string }[]
}
export type Sounds = { instruments: readonly Sound[]; effects: readonly Sound[] }

const NONE: Sounds = { instruments: [], effects: [] }
type Listed = { instruments?: Partial<Sound>[]; effects?: Partial<Sound>[] }
const whole = (sound: Partial<Sound>): Sound => ({ kind: '', name: '', params: [], presets: [], ...sound })

/** Read once: they do not change while the editor is open. */
export function useSounds(doc: KitEngine | null): Sounds {
  const [sounds, setSounds] = useState(NONE)
  useEffect(() => {
    if (!doc) return
    let current = true
    const list = async (params: Record<string, unknown>) => JSON.parse(await doc.execute('preset.list', params)) as Listed
    void list({})
      .then(async (all) => {
        const each = (family: 'instrument' | 'effect', of: Partial<Sound>[] | undefined, key: 'instruments' | 'effects') =>
          Promise.all((of ?? []).map(async ({ kind }) => whole((await list({ family, kind }))[key]?.[0] ?? {})))
        const [instruments, effects] = await Promise.all([each('instrument', all.instruments, 'instruments'), each('effect', all.effects, 'effects')])
        if (current) setSounds({ instruments, effects })
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc])
  return sounds
}

export const instrumentOf = (sounds: Sounds, kind: string | undefined) => sounds.instruments.find((sound) => sound.kind === kind) ?? null
export const effectOf = (sounds: Sounds, kind: string | undefined) => sounds.effects.find((sound) => sound.kind === kind) ?? null
/** The instrument that plays a recording. */
export const SAMPLER = 'sampler'
/** Whether each of its pitches is a drum of its own, which steps are made for. */
export const isDrums = (sound: Sound | null | undefined) => (sound?.drums?.length ?? 0) > 0
