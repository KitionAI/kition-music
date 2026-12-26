/** The notes in sight as elements over the drawing: for assistive technology, and to find a note by. */
import { memo } from 'react'
import { useMusic } from '../music'
import type { Note } from '../song/notes'
import { topOf, widthOf, type Lanes } from './lanes'
import { beatsOf, nameOf, type Shown } from './shown'

export const elementOf = (id: string) => `music-${id}`

export const NoteList = memo(function NoteList({ shown, notes, selected, scale, row }: Lanes & { shown: Shown; notes: readonly Note[]; selected: ReadonlySet<string> }) {
  const { t } = useMusic()
  return notes.map((note) => (
    <div
      key={note.id}
      id={elementOf(note.id)}
      role="option"
      aria-selected={selected.has(note.id)}
      aria-label={t(note.muted ? 'notes.muted' : 'notes.note', { pitch: nameOf(shown, note.pitch), at: shown.time.place(note.start), beats: beatsOf(shown, note.duration) })}
      className="music-roll-note"
      style={{ left: note.start * scale, top: topOf(note.pitch, row), width: widthOf(note, scale), height: row }}
      data-note={note.id}
      data-start={note.start}
      data-duration={note.duration}
      data-pitch={note.pitch}
      data-velocity={note.velocity}
      data-muted={note.muted}
      data-selected={selected.has(note.id)}
    />
  ))
})
