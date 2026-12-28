/** What can be done with the selected notes, at the pointer. */
import { ContextMenu, MenuItem, MenuSeparator } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { deleteSelected, duplicateSelected, selectAll } from '../view/actions'
import { ToggleRow } from '../view/ToggleRow'
import { humanize, loudness, mute, quantize, selectedOf } from './edits'
import type { Shown } from './shown'

const LEVELS = [0.25, 0.5, 0.75, 1]

export function NoteMenu({ shown, at, onClose }: { shown: Shown; at: { x: number; y: number }; onClose: () => void }) {
  const music = useMusic()
  const { readOnly, t } = music
  const grid = useView((view) => view.grid)
  const notes = selectedOf(shown, useView((view) => view.notes))
  const none = readOnly || !notes.length
  return (
    <ContextMenu ownKeys at={at} onClose={onClose} label={t('notes.menu')} testId="music-notes-menu">
      <ToggleRow field="muted" of={notes.map(({ id, muted }) => ({ id, on: muted }))} from="notes" label={t('notes.mute')} labelOn={t('notes.unmute')} disabled={none} onToggle={(on) => mute(music, notes, on)} testId="music-notes-menu-mute" />
      <MenuItem label={t(notes.length ? 'notes.quantize' : 'notes.quantizeAll')} disabled={readOnly || grid <= 0} onSelect={() => void quantize(music, shown)} testId="music-notes-menu-quantize" />
      <MenuItem label={t('notes.humanize')} disabled={readOnly || !shown.notes?.length} onSelect={() => void humanize(music, shown)} testId="music-notes-menu-humanize" />
      <MenuItem label={t('notes.duplicate')} shortcut="Cmd+D" disabled={none} onSelect={() => void duplicateSelected(music)} testId="music-notes-menu-duplicate" />
      <MenuSeparator />
      {LEVELS.map((velocity) => (
        <MenuItem key={velocity} label={t('notes.velocityOf', { percent: velocity * 100 })} disabled={none} onSelect={() => void loudness(music, notes, velocity)} testId={`music-notes-menu-velocity-${velocity * 100}`} />
      ))}
      <MenuSeparator />
      <MenuItem label={t('notes.selectAll')} shortcut="Cmd+A" disabled={!shown.notes?.length} onSelect={() => selectAll(music)} testId="music-notes-menu-all" />
      <MenuItem label={t('notes.delete')} shortcut="Delete" disabled={none} onSelect={() => void deleteSelected(music)} testId="music-notes-menu-delete" />
    </ContextMenu>
  )
}
