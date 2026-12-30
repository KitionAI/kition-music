import { exportedFiles, toast, type ExportedFile, type ExportOptions, type ExportRun, type KitEditor } from '@kition/base/editor'
import { bringInstruments } from './player/instruments'

/**
 * What one step of an export to WAV files answers (the engine's `exportStep`): `outputs`, the file it finished;
 * `over`, how many dB the song is louder than its file holds, or 0; `cut`, whether something sounds on where a file ends.
 */
type Report = { finished: boolean; progress: number; outputs: unknown[]; over: number; cut: boolean }

/** What is heard in the song and is not in its files, in words. */
export const lost = (t: KitEditor['t'], { over, cut }: Pick<Report, 'over' | 'cut'>): string[] => [
  ...(over > 0 ? [t('export.over', { over: over.toFixed(1) })] : []),
  ...(cut ? [t('export.cut')] : []),
]

/**
 * An export: a MIDI file at once, WAV files a second of the song at a time, so the page goes on, tells
 * how far it is and can stop.
 */
const run = (t: KitEditor['t']): ExportRun => async (params, { signal, progress, editor }) => {
  const { doc } = editor.session
  if (!doc) throw new Error('no song is open')
  const files = (answer: unknown) => exportedFiles(answer, { format: String(params.format), baseName: 'song', takeOutput: (id) => doc.takeOutput(id) })
  if (params.format !== 'wav') {
    const answer = JSON.parse((await editor.session.run('file.export', params)) ?? 'null') as { warnings?: string[] } | null
    // The one thing the engine warns of: tracks of sounds are heard in the song and not in this file.
    if (answer?.warnings?.length) toast.warning(t('export.notesOnly'))
    return files(answer)
  }
  // One whose recordings are still being read is not left out of the file.
  await bringInstruments(doc)
  const job = await doc.invoke<number>('exportStart', JSON.stringify(params))
  const made: ExportedFile[] = []
  try {
    for (;;) {
      signal.throwIfAborted()
      const report = JSON.parse(await doc.invoke<string>('exportStep', job)) as Report
      // Taken as it is made: the engine holds one file at a time.
      if (report.outputs.length) made.push(...(await files(report)))
      if (report.finished) {
        for (const words of lost(t, report)) toast.warning(words)
        return made
      }
      progress({ fraction: report.progress })
    }
  } catch (error) {
    await doc.invoke('exportCancel', job).catch(() => undefined)
    throw error
  }
}

/** The export dialog's options: what its fields are called, and how an export runs. */
export function exportOptions(t: KitEditor['t']): ExportOptions {
  const depth = (bits: number, name: string) => ({ value: String(bits), label: t(name, { bits }) })
  return {
    run: run(t),
    formatLabels: { wav: t('export.wav'), mid: t('export.mid') },
    fields: {
      bitDepth: { label: t('export.bitDepth'), options: [depth(16, 'export.bits'), depth(24, 'export.bits'), depth(32, 'export.floating')] },
      stems: { label: t('export.stems') },
    },
    // Each stem is a file of its own.
    multipleFiles: (value) => value.format === 'wav' && value.stems === true,
  }
}
