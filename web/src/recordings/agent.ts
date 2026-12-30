/** The sounds in an agent's commands, and those the engine of its draft lacks. */
import { getAsset, type HostConnection, type KitEngine, type ReadAgentAttachments } from '@kition/base/editor'

type Params = Record<string, unknown>
type Step = { command?: unknown; params?: Params }
/** A file is given as one of these; the host's reference takes their place. */
const GIVEN = ['path', 'data', 'mimeType', 'asset']
/** The most steps the engine takes at once (its `MAX_STEPS`): it refuses more, so no file of them is read. */
const MOST_STEPS = 1_000

/** An audio file, as the engine read it. */
type Read = { ref: string; mime: string; name?: string; bytes: Uint8Array }

const brings = ({ command, params }: Step) => command === 'recording.add' && (params?.data != null || params?.path != null)

/** Takes apart what `readRecording` answers: a file, what it is as JSON, and how long that is in four bytes. */
function readFrom(all: Uint8Array): Read {
  const end = all.length - 4
  const from = end - new DataView(all.buffer, all.byteOffset + end).getUint32(0, true)
  return { ...(JSON.parse(new TextDecoder().decode(all.subarray(from, end))) as Omit<Read, 'bytes'>), bytes: all.subarray(0, from) }
}

/** The files `steps` give, each of them once, and which of them is each step's. */
async function filesOf(engine: KitEngine, steps: Step[]) {
  const files: Read[] = []
  const ways: { params: Params; file: number }[] = []
  const fileOf = new Map<Step, number>()
  for (const step of steps) {
    const params = step.params ?? {}
    let way = ways.find((known) => GIVEN.every((key) => known.params[key] === params[key]))
    if (!way) {
      const beside = files.reduce((size, { bytes }) => size + bytes.length, 0)
      const read = readFrom(await engine.invoke<Uint8Array>('readRecording', JSON.stringify(params), beside))
      const known = files.findIndex(({ ref }) => ref === read.ref)
      way = { params, file: known < 0 ? files.push(read) - 1 : known }
      ways.push(way)
    }
    fileOf.set(step, way.file)
  }
  return { files, fileOf }
}

/**
 * Has the host keep each audio file an agent adds before the command runs, which then names it as a person's import
 * does (`useKitSession`'s `agentAttachments`). A draft has an engine of its own that is gone with it: the song it is
 * merged into gets its sounds from the host, and what the draft lacks of the song's is handed to it here. `open`
 * answers the engine of the open song, which `useRecordings` looks after.
 */
export function agentSounds(host: HostConnection, open: () => KitEngine | null): ReadAgentAttachments {
  /** What each draft was given, or cannot be. */
  const asked = new WeakMap<KitEngine, Set<string>>()
  const lend = async (engine: KitEngine) => {
    const known = asked.get(engine) ?? new Set()
    asked.set(engine, known)
    for (const ref of JSON.parse(await engine.invoke<string>('missingAssets')) as string[]) {
      if (known.has(ref)) continue
      known.add(ref)
      const asset = await getAsset(host, ref).catch(() => null)
      if (asset) await engine.invoke('giveAsset', ref, new Uint8Array(asset.bytes)).catch(() => undefined)
    }
  }
  return async (command, params, engine) => {
    if (engine !== open()) await lend(engine)
    const all = command === 'edit.steps' && Array.isArray(params.steps)
    const steps = all ? (params.steps as Step[]) : [{ command, params }]
    const from = steps.filter(brings)
    if (!from.length || steps.length > MOST_STEPS) return null
    // Each is refused as its command would refuse it. The engine holds none of them until the host has them all.
    const { files, fileOf } = await filesOf(engine, from)
    return {
      files,
      params: async (assets) => {
        const staged: string[] = []
        try {
          for (const [at, { bytes }] of files.entries()) {
            const ref = assets[at].asset
            staged.push(ref)
            await engine.invoke('stageAsset', ref, bytes)
          }
        } catch (error) {
          // The command does not run, and what was to be its own takes no room.
          for (const ref of staged) await engine.invoke('releaseAsset', ref).catch(() => undefined)
          throw error
        }
        const kept = steps.map((step) => {
          const at = fileOf.get(step)
          if (at === undefined) return step
          return { ...step, params: { ...Object.fromEntries(Object.entries(step.params ?? {}).filter(([key]) => !GIVEN.includes(key))), asset: assets[at] } }
        })
        return all ? { ...params, steps: kept } : (kept[0]?.params ?? params)
      },
    }
  }
}
