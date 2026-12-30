/**
 * The recordings of the instruments that play some of their own, as a piano does. The editor brings them
 * with it (`public/instruments`); the engine is handed those its song plays.
 */
import { useEffect, useRef, useState } from 'react'
import { toast, type KitEngine, type Strings } from '@kition/base/editor'
import type { Player } from './player'

/** Those that take longer than this are said to be read (milliseconds). */
const PATIENCE = 400
/** A file that is not there after so long is given up (milliseconds): nothing waits for one that stalls. The next change of the song asks for it again. */
const LONGEST = 60_000

type Files = readonly [zones: string, sound: Uint8Array]
/** Asked for once at a time, whoever needs them. */
const underWay = new Map<string, Promise<Files>>()

async function read(kind: string): Promise<Files> {
  const file = async (end: string) => {
    const answer = await fetch(new URL(`./instruments/${kind}.${end}`, document.baseURI), { signal: AbortSignal.timeout(LONGEST) })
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

/**
 * Hands the engine the recordings its song plays and it lacks, each instrument's as they come: `came` after each. Fails
 * when some cannot be read, once the others are there.
 */
export async function bringInstruments(doc: KitEngine, came: () => void = () => undefined): Promise<void> {
  const bring = async (kind: string) => {
    await doc.invoke('giveInstrument', kind, ...(await filesOf(kind)))
    came()
  }
  for (const one of await Promise.allSettled((await missing(doc)).map(bring))) if (one.status === 'rejected') throw one.reason
}

/**
 * As `bringInstruments`, for a song that is played: the player waits for them, until `letGo` is called because the song
 * has changed and is looked at anew.
 */
export function expectInstruments(doc: KitEngine, player: Player, came: () => void): { brought: Promise<void>; letGo: () => void } {
  const brought = bringInstruments(doc, () => {
    // Before anyone looks at the sounds there are now.
    player.came()
    came()
  })
  return { brought, letGo: player.expect(brought) }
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
    const quiet = () => {
      clearTimeout(slow)
      for (const one of said) toast.dismiss(one)
    }
    // Also after another change: that one may have found nothing missing any more.
    const { brought, letGo } = expectInstruments(doc, player, () => setGot((count) => count + 1))
    void brought
      .then(
        () => {
          told.current = false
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
      .finally(quiet)
    return () => {
      current = false
      letGo()
      quiet()
    }
  }, [change, doc, player, t])
  return got
}
