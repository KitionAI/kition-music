/** The notes of MIDI files: File > Import, and files let go of over the editor. */
import { useCallback, useEffect, useRef, type RefObject } from 'react'
import { base64, toast, useConfirm, useHostPick, useKitEditor } from '@kition/base/editor'
import { openFileChooser } from '@kition/tessera/ui'
import { useMusic } from '../music'
import { MIDI_FILES } from './files'
import { reasonOf, type SoundFile } from './useRecordings'

/** The largest file that is read, in bytes, as the engine says (`MAX_MIDI`). */
const LARGEST_MIDI = 32 * 2 ** 20
/** What the engine advises where only a file's tempos and time signatures cannot be the song's; `tests/import.mjs` takes it from its source. */
const NOTES_ONLY = '`tempos: false`'

type Added = { tracks: readonly string[] }

/** Imports a file into the song that is open, as one step to undo, and tells the person when it cannot be. */
export type ImportMidi = (file: SoundFile) => Promise<void>

/** Serves File > Import, and hands the editor `into` the import of a file it has. */
export function MidiImport({ into }: { into: RefObject<ImportMidi> }) {
  const { session, opens } = useKitEditor()
  const { view, readOnly, t } = useMusic()
  const { can, pick } = useHostPick()
  const confirm = useConfirm()
  const { doc, run } = session
  const open = useRef(doc)
  open.current = doc

  const bring = useCallback<ImportMidi>(
    async ({ name, size, read }) => {
      if (readOnly || !doc) return
      if (size > LARGEST_MIDI) {
        toast.error(t('midi.tooLarge', { name }))
        return
      }
      const add = async (params: Record<string, unknown>) => {
        // For the song it was chosen for: another one may have been opened since.
        if (open.current === doc) return run('file.import', params)
        toast.error(t('recording.replaced'))
        return null
      }
      try {
        const params = { base64: base64(await read()) }
        const answer = await add(params).catch(async (error: unknown) => {
          // Its notes are as good without them: the person says whether to take those alone.
          if (!reasonOf(error).includes(NOTES_ONLY)) throw error
          const alone = await confirm({ title: t('midi.notesOnlyTitle'), message: t('midi.notesOnly', { name }), confirmLabel: t('midi.importNotes'), cancelLabel: t('cancel'), testId: 'music-import-notes' })
          return alone ? add({ ...params, tempos: false }) : null
        })
        const first = answer === null ? undefined : (JSON.parse(answer) as Added).tracks[0]
        if (first) view.set({ track: first, clips: [], notes: [], section: null, area: 'arrange' })
      } catch (error) {
        toast.error(t('recording.refused', { name, why: reasonOf(error) }))
      }
    },
    [confirm, doc, readOnly, run, t, view],
  )
  useEffect(() => {
    into.current = bring
  }, [bring, into])

  useEffect(() => {
    if (readOnly) return
    return opens('file.import', () => {
      const choose = async (): Promise<SoundFile | null> => {
        if (can) {
          const file = await pick(t('midi.pick'), MIDI_FILES)
          return file && { name: file.name, size: file.bytes.byteLength, read: async () => new Uint8Array(file.bytes) }
        }
        const [file] = await openFileChooser({ accept: MIDI_FILES.map((end) => `.${end}`).join(), multiple: false })
        return file ? { name: file.name, size: file.size, read: async () => new Uint8Array(await file.arrayBuffer()) } : null
      }
      void choose().then((file) => file && into.current(file))
    })
  }, [can, into, opens, pick, readOnly, t])
  return null
}
