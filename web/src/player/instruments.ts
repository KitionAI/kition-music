/**
 * The recordings of the instruments that play some of their own, as a piano does. The editor brings them
 * with it (`public/instruments`); the engine is handed those its song plays.
 */
import { useEffect, useRef, useState } from 'react'
import { toast, type KitEngine, type Strings } from '@kition/base/editor'
import type { Player } from './player'

/** Those that take longer than this are said to be read (milliseconds). */
const PATIENCE = 400

type Files = readonly [zones: string, sound: Uint8Array]
/** Asked for once at a time, whoever needs them. */
const underWay = new Map<string, Promise<Files>>()

async function read(kind: string): Promise<Files> {
  const file = async (end: string) => {
    const answer = await fetch(new URL(`./instruments/${kind}.${end}`, document.baseURI))
    if (!answer.ok) throw new Error(`${kind}.${end}: ${answer.status}`)
    return answer
  }
  const [zones, sound] = await Promise.all([file('json').then((answer) => answer.text()), file('opus').then((answer) => answer.arrayBuffer())])
  return [zones, new Uint8Array(sound)]
}

function filesOf(kind: string): Promise<Files> {
  const files = underWay.get(kind) ?? read(kind).finally(() => underWay.delete(kind))
  underWay.set(kind, files)
  return files
}

const missing = async (doc: KitEngine) => JSON.parse(await doc.invoke<string>('missingInstruments')) as string[]

/** Hands the engine the recordings its song plays and it lacks: whether there were any. Fails when one cannot be read. */
export async function bringInstruments(doc: KitEngine): Promise<boolean> {
  const kinds = await missing(doc)
  await Promise.all(kinds.map(async (kind) => doc.invoke('giveInstrument', kind, ...(await filesOf(kind)))))
  return kinds.length > 0
}

/** Keeps the engine in recordings with every change of the song, and has the player wait for them; what it answers changes when it got some. */
export function useInstruments(doc: KitEngine | null, change: number, player: Player, t: Strings): number {
  const [got, setGot] = useState(0)
  /** Whether the person was told, which is once until they are there. */
  const told = useRef(false)
  useEffect(() => {
    if (!doc) return
    let current = true
    const said: ReturnType<typeof toast.loading>[] = []
    const slow = setTimeout(() => void missing(doc).then((kinds) => kinds.length && current && said.push(toast.loading(t('sound.reading'))), () => undefined), PATIENCE)
    const brought = bringInstruments(doc)
    player.expect(brought)
    void brought
      .then(
        (some) => {
          told.current = false
          // Also after another change: that one may have found nothing missing any more.
          if (some) setGot((count) => count + 1)
        },
        async () => {
          // The engine of a song that was replaced answers no more.
          const lost = await missing(doc).then((kinds) => kinds.length > 0, () => false)
          // After another change that one tells it.
          if (!lost || told.current || !current) return
          told.current = true
          toast.error(t('sound.notRead'))
        },
      )
      .finally(() => {
        clearTimeout(slow)
        for (const one of said) toast.dismiss(one)
      })
    return () => {
      current = false
    }
  }, [change, doc, player, t])
  return got
}
