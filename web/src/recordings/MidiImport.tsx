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

/** Imports a file into the song that is open, as one step to undo, and tells the person when it cannot be. */
export type ImportMidi = (file: SoundFile) => Promise<void>

/** What an import asks of the editor. */
type Editor = {
  /** The song that is open. */
  open: () => unknown
  add: (params: Record<string, unknown>) => Promise<string | null>
  /** Whether the person takes the notes of the file `name` without its tempos. */
  askAlone: (name: string) => Promise<boolean>
  tell: (key: 'midi.tooLarge' | 'recording.replaced' | 'recording.refused', values?: Record<string, string>) => void
}

/**
 * Imports the file that `choose` gets into the song that is open when this is called, and into no other: one may
 * take its place while the file is chosen or read, and while the person is asked. Answers what was added.
 */
export async function importInto({ open, add, askAlone, tell }: Editor, choose: () => Promise<SoundFile | null>): Promise<string | null> {
  const song = open()
  const file = song ? await choose() : null
  if (!file) return null
  const { name, size, read } = file
  if (size > LARGEST_MIDI) {
    tell('midi.tooLarge', { name })
    return null
  }
  const addHere = async (params: Record<string, unknown>) => {
    if (open() === song) return add(params)
    tell('recording.replaced')
    return null
  }
  try {
    const params = { base64: base64(await read()) }
    return await addHere(params).catch(async (error: unknown) => {
      // Its notes are as good without them: the person says whether to take those alone.
      if (!reasonOf(error).includes(NOTES_ONLY)) throw error
      return (await askAlone(name)) ? addHere({ ...params, tempos: false }) : null
    })
  } catch (error) {
    tell('recording.refused', { name, why: reasonOf(error) })
    return null
  }
}

/** Serves File > Import, and hands the editor `into` the import of a file it has. */
export function MidiImport({ into }: { into: RefObject<ImportMidi> }) {
  const { session, opens } = useKitEditor()
  const { view, readOnly, t } = useMusic()
  const { can, pick } = useHostPick()
  const confirm = useConfirm()
  const { doc, run } = session
  const open = useRef(doc)
  open.current = doc

  const bring = useCallback(
    async (choose: () => Promise<SoundFile | null>) => {
      if (readOnly) return
      const askAlone = (name: string) =>
        confirm({ title: t('midi.notesOnlyTitle'), message: t('midi.notesOnly', { name }), confirmLabel: t('midi.importNotes'), cancelLabel: t('cancel'), testId: 'music-import-notes' })
      const editor = { open: () => open.current, add: (params: Record<string, unknown>) => run('file.import', params), askAlone, tell: (key: string, values?: Record<string, string>) => void toast.error(t(key, values)) }
      const answer = await importInto(editor, choose)
      const first = answer === null ? undefined : (JSON.parse(answer) as { tracks: readonly string[] }).tracks[0]
      if (first) view.set({ track: first, clips: [], notes: [], section: null, area: 'arrange' })
    },
    [confirm, readOnly, run, t, view],
  )
  useEffect(() => {
    into.current = (file) => bring(async () => file)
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
      void bring(choose)
    })
  }, [bring, can, opens, pick, readOnly, t])
  return null
}
