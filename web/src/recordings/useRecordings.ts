/** The sounds of the song: what is drawn of them, and how files become sounds. */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { toast, type HostConnection, type KitEngine, type Strings } from '@kition/base/editor'
import type { Player } from '../player/player'
import { TICKS_PER_SECOND, type Recording, type Song } from '../song/model'
import { LARGEST, SOUND_FILES, SoundAssets, isSoundFile } from './assets'

/** The lowest and highest sample of each stretch of `STRETCH` samples, pair by pair; `null` when the sound is not there. */
export type Peaks = ReadonlyMap<string, Float32Array | null>
export const STRETCH = 256

/** A file that is read when it is its turn; `size` in bytes. */
export type SoundFile = { name: string; size: number; read: () => Promise<Uint8Array> }
export type Taken = { name: string; asset: object; seconds: number }

export type Recordings = {
  /** By recording. One that is not in it is still being read. */
  peaks: Peaks
  /** What is said in place of the name of one that is not there: that, and why where it is known. */
  missing: (recording: Recording) => string
  /** Changes when the engine got sounds it lacked. */
  got: number
  /** Asks the person for a sound file; `null` when there is none. */
  pick: () => Promise<Taken | null>
  /**
   * Takes files in, one after another, telling the person of each that cannot be. They are for the song
   * that is open now: none, when another one is before the last is read.
   */
  take: (files: readonly SoundFile[]) => Promise<readonly Taken[]>
}

const NONE: Peaks = new Map()
const NONE_REFUSED: SoundAssets['refused'] = new Map()
/** A file that takes longer than this to read is said to be read (milliseconds). */
const PATIENCE = 300
/** The most files that come in together: each is three commands of the 1000 that are one step to undo. */
const AT_ONCE = 333
/** The engine's reason without the kind of its error. */
export const reasonOf = (error: unknown) => (error instanceof Error ? error.message : String(error)).replace(/^[a-z-]+: /, '')

export function useRecordings(host: HostConnection, doc: KitEngine | null, change: number, song: Song | null, player: Player, t: Strings): Recordings {
  const assets = useMemo(() => (doc ? new SoundAssets(host, doc) : null), [doc, host])
  const named = song?.recordings.map(({ asset }) => asset).join(' ') ?? ''
  const [got, setGot] = useState(0)
  const [refused, setRefused] = useState(NONE_REFUSED)
  const [peaks, setPeaks] = useState(NONE)
  useEffect(() => {
    if (!assets) return
    let current = true
    const { lacked, all } = assets.sync(named.split(' '))
    const tell = () => current && setRefused(assets.refused)
    const looked = lacked.then((some) => {
      // Also after another change: that one may have found nothing missing any more.
      if (some) {
        player.came()
        setGot((count) => count + 1)
      }
      tell()
    })
    const letGo = player.expect(looked)
    void all.then(tell, () => undefined)
    return () => {
      current = false
      letGo()
    }
  }, [assets, change, named, player])

  // Asked for once for each file, length and sample rate: of two sounds of one file, one can say a wrong length.
  const read = useRef(new Map<string, Float32Array>())
  const recordings = song?.recordings
  const rate = song?.sampleRate
  useEffect(() => {
    if (!doc || !recordings) return
    let current = true
    void (async () => {
      const next = new Map<string, Float32Array | null>()
      const keyOf = ({ asset, seconds }: Recording) => `${asset} ${seconds} ${rate}`
      const all = new Set(recordings.map(keyOf))
      for (const key of read.current.keys()) if (!all.has(key)) read.current.delete(key)
      for (const recording of recordings) {
        const { id } = recording
        const key = keyOf(recording)
        let found = read.current.get(key)
        if (!found) {
          const bytes = await doc.invoke<Uint8Array>('soundPeaks', id).catch(() => new Uint8Array())
          if (!current) return
          found = new Float32Array(bytes.slice().buffer)
          if (found.length) read.current.set(key, found)
        }
        next.set(id, found.length ? found : null)
      }
      setPeaks((before) => (before.size === next.size && [...next].every(([id, one]) => before.has(id) && before.get(id) === one) ? before : next))
    })()
    return () => {
      current = false
    }
  }, [doc, got, rate, recordings])

  const missing = useCallback(({ name, asset }: Recording) => t(`recording.${refused.get(asset) ?? 'missing'}`, { name }), [refused, t])

  return useMemo<Recordings>(() => {
    const may = () => {
      if (assets?.canKeep) return true
      if (assets) toast.error(t('recording.noStore'))
      return false
    }
    const take = async (files: readonly SoundFile[]) => {
      const out: Taken[] = []
      if (host.readOnly || !files.length || !may() || !assets) return out
      if (files.length > AT_ONCE) {
        toast.error(t('recording.tooMany', { count: AT_ONCE }))
        return out
      }
      for (const { name, size, read: bytesOf } of files) {
        if (!isSoundFile(name)) {
          toast.error(t('recording.noSound', { name }))
          continue
        }
        if (size > LARGEST) {
          toast.error(t('recording.tooLarge', { name }))
          continue
        }
        const said: ReturnType<typeof toast.loading>[] = []
        const slow = setTimeout(() => said.push(toast.loading(t('recording.reading', { name }))), PATIENCE)
        try {
          const { asset, ticks } = await assets.take(name, await bytesOf())
          out.push({ name: name.replace(/\.[^.]+$/, '').trim().slice(0, 200) || t('recording.one'), asset, seconds: ticks / TICKS_PER_SECOND })
        } catch (error) {
          if (await assets.isOpen()) toast.error(t('recording.refused', { name, why: reasonOf(error) }))
        } finally {
          clearTimeout(slow)
          for (const one of said) toast.dismiss(one)
        }
        if (await assets.isOpen()) continue
        toast.error(t('recording.replaced'))
        return []
      }
      return out
    }
    const pick = async () => {
      if (!may()) return null
      try {
        const path = await host.pick(t('recording.pick'), SOUND_FILES)
        if (!path) return null
        const name = path.split('/').at(-1) ?? path
        const taken = await take([{ name, size: 0, read: async () => new Uint8Array((await host.files.read(path)).bytes) }])
        return taken[0] ?? null
      } catch (error) {
        toast.error(t('recording.notPicked', { why: reasonOf(error) }))
        return null
      }
    }
    return { peaks, missing, got, pick, take }
  }, [assets, got, host, missing, peaks, t])
}
