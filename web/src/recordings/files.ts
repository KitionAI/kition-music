/** Files a person drags in. */
import type { SoundFile } from './useRecordings'

export const holdsFiles = (data: DataTransfer) => data.types.includes('Files')

/** The files let go of, taken at once, as the browser forgets them after the event; none is read yet. */
export const filesOf = (data: DataTransfer): readonly SoundFile[] =>
  [...data.files].map((file) => ({ name: file.name, size: file.size, read: async () => new Uint8Array(await file.arrayBuffer()) }))
