import type { KitEngineInfo, KitModuleManifest } from '@kition/base/editor'
import { songOf, type Song } from './song/model'

/** The engine, from this package's own folder. */
export function engineManifest(): KitModuleManifest {
  return {
    kitId: 'kit.music',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_music_kit',
    documentClass: 'MusicDocument',
  }
}

/** The song in the engine's `inspect`. */
export const describe = (info: KitEngineInfo): Song => songOf(info.inspected as Readonly<Record<string, unknown>>)
