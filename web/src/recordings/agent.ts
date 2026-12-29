/** The sounds in an agent's commands, and those the engine of its draft lacks. */
import { getAsset, type HostConnection, type KitEngine, type ReadAgentAttachments } from '@kition/base/editor'

type Step = { command?: unknown; params?: Record<string, unknown> }
/** A file is given as one of these; the host's reference takes their place. */
const GIVEN = ['path', 'data', 'mimeType']

const brings = ({ command, params }: Step) => command === 'recording.add' && (params?.data != null || params?.path != null)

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
    if (!from.length) return null
    const files = []
    for (const step of from) {
      // As the command would read it: it holds the file, and refuses it in the same words.
      const { ref, mime, name } = JSON.parse(await engine.invoke<string>('readRecording', JSON.stringify(step.params))) as { ref: string; mime: string; name?: string }
      files.push({ bytes: await engine.invoke<Uint8Array>('assetBytes', ref), mime, ...(name === undefined ? {} : { name }) })
    }
    return {
      files,
      params: (assets) => {
        const kept = steps.map((step) => {
          const at = from.indexOf(step)
          if (at < 0) return step
          return { ...step, params: { ...Object.fromEntries(Object.entries(step.params ?? {}).filter(([key]) => !GIVEN.includes(key))), asset: assets[at] } }
        })
        return all ? { ...params, steps: kept } : (kept[0]?.params ?? params)
      },
    }
  }
}
