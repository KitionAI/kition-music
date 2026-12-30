/**
 * The song's sounds and the host's asset store (`asset.put`, `asset.get`): the song names a sound's
 * bytes, the host keeps them, and the engine is handed those it lacks. None of this is an edit.
 */
import { getAsset, hostKeepsAssets, putAsset, putAssetRef, type HostConnection, type KitEngine } from '@kition/base/editor'

const TYPES: Readonly<Record<string, string>> = {
  wav: 'audio/wav',
  aif: 'audio/aiff',
  aiff: 'audio/aiff',
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  aac: 'audio/aac',
  flac: 'audio/flac',
  ogg: 'audio/ogg',
  opus: 'audio/ogg',
}
/** The files a sound is read from. */
export const SOUND_FILES = Object.keys(TYPES)
const endOf = (name: string) => name.split('.').at(-1)?.toLowerCase() ?? ''
export const isSoundFile = (name: string) => endOf(name) in TYPES

/** The most a file may have, in bytes, as the engine says (`MAX_FILE`). */
export const LARGEST = 450 * 2 ** 20

/** Why the engine plays no file of a sound the song names, where that can be told: it is not as long as the song says. */
export type Refusal = 'otherLength'
/** The engine says it in words only; `tests/recordings.mjs` takes them from its source. */
function refusalOf(error: unknown): Refusal | null {
  const why = error instanceof Error ? error.message : String(error)
  return why.includes('it is not the file it names') ? 'otherLength' : null
}

type Held = { ref: string; mime: string; name?: string }

export class SoundAssets {
  /** What the host has already. */
  private readonly kept = new Set<string>()
  /**
   * What the engine refused of the sounds the song names, and why where it is one of `Refusal`: not given
   * again as long as the song names it. Another map after every change.
   */
  refused: ReadonlyMap<string, Refusal | null> = new Map()
  /** The sounds the song named at the last look. */
  private named: ReadonlySet<string> = new Set()
  private running: Promise<void> | null = null
  private again = false
  /** Who waits for what the engine lacks at the next look. */
  private asking: ((some: boolean) => void)[] = []

  constructor(
    private readonly host: HostConnection,
    private readonly doc: KitEngine,
  ) {}

  get canKeep(): boolean {
    return hostKeepsAssets(this.host)
  }

  /** Whether its song is the open one still: the engine of a song that was replaced answers no more. */
  isOpen(): Promise<boolean> {
    return this.doc.invoke('heldAssets').then(
      () => true,
      () => false,
    )
  }

  /** Has the host keep a file and the engine read it: its reference, and its length in the engine's ticks. */
  async take(name: string, bytes: Uint8Array): Promise<{ asset: object; ticks: number }> {
    const asset = await putAssetRef(this.host, bytes, TYPES[endOf(name)] ?? 'application/octet-stream', name)
    if (!asset) throw new Error('the host keeps no attachments')
    this.kept.add(asset.asset)
    const ticks = await this.doc.invoke<number>('giveAsset', asset.asset, bytes)
    // It comes in as a sound of its own length now, whatever was refused of it before.
    if (this.refused.has(asset.asset)) this.refused = new Map([...this.refused].filter(([ref]) => ref !== asset.asset))
    return { asset, ticks }
  }

  /**
   * Hands the engine what it lacks, a sound it never had or let go of while the song did not name it, and
   * then has the host keep what only the song's file brought. `named` are the sounds of the song now.
   * `lacked` is settled once the engine has what there was, with whether it got any; `all` when all is done.
   */
  sync(named: readonly string[]): { lacked: Promise<boolean>; all: Promise<void> } {
    const lacked = new Promise<boolean>((done) => this.asking.push(done))
    return { lacked, all: this.look(named) }
  }

  private look(named: readonly string[]): Promise<void> {
    this.named = new Set(named)
    // The engine keeps a file of another length, and does not ask for it again: what was said of it stays.
    const refused = [...this.refused].filter(([ref, why]) => why === 'otherLength' || this.named.has(ref))
    if (refused.length < this.refused.size) this.refused = new Map(refused)
    if (this.running) {
      this.again = true
      return this.running
    }
    const run = async () => {
      do {
        this.again = false
        const asking = this.asking.splice(0)
        let got = false
        try {
          got = await this.fetch()
        } finally {
          for (const done of asking) done(got)
        }
        await this.keep()
      } while (this.again)
    }
    this.running = run().finally(() => {
      this.running = null
      // After an error nobody waits for a look that is not taken.
      for (const done of this.asking.splice(0)) done(false)
    })
    return this.running
  }

  private async keep(): Promise<void> {
    const { doc, host, kept } = this
    if (!this.canKeep) return
    for (const { ref, mime, name } of JSON.parse(await doc.invoke<string>('heldAssets')) as Held[]) {
      if (kept.has(ref)) continue
      const bytes = await doc.invoke<Uint8Array>('assetBytes', ref)
      if (bytes.byteLength && (await putAsset(host, bytes, mime, name).catch(() => null)) === ref) kept.add(ref)
    }
  }

  /** Whether the engine got any of what it lacks. */
  private async fetch(): Promise<boolean> {
    const { doc, host, kept } = this
    let got = false
    for (const ref of JSON.parse(await doc.invoke<string>('missingAssets')) as string[]) {
      if (this.refused.has(ref)) continue
      const asset = await getAsset(host, ref).catch(() => null)
      if (!asset) continue
      kept.add(ref)
      const taken = await doc.invoke('giveAsset', ref, new Uint8Array(asset.bytes)).then(
        () => true,
        (error: unknown) => {
          const why = refusalOf(error)
          // One the song named when it was asked for, and does not now, may have found no room: it is given again when the song names it.
          if (why || this.named.has(ref)) this.refused = new Map([...this.refused, [ref, why]])
          return false
        },
      )
      got ||= taken
    }
    return got
  }
}
