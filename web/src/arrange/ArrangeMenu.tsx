/** The menus on a clip, a section, and the empty places of the arrangement. */
import { ContextMenu, MenuItem, MenuSeparator, SubMenu, type ContextMenuPoint } from '@kition/base/editor'
import { useMusic } from '../music'
import { QUARTER, clipOf, patternOf } from '../song/model'
import { snapped } from '../song/time'
import { importSound } from '../recordings/edits'
import { deleteSelected, duplicateSelected, eachClip, paste, splitAtPlayhead } from '../view/actions'
import { MenuFields } from '../view/MenuFields'
import { SongNumber } from '../view/SongNumber'
import { ToggleRow } from '../view/ToggleRow'
import { TempoRows } from '../tempo/TempoRows'
import { useTempos } from '../tempo/useTempos'
import { ColourMenu } from './ColourMenu'
import { addPattern, openNotes } from './gestures'

export type On = { clip: string } | { section: string } | { track: string; beat: number } | { bar: number; /** On the ruler: the beat of the tempo change that is meant. */ tempo?: number }
export type Opened = { on: On; at: ContextMenuPoint }

function ClipRows({ id, onRename }: { id: string; onRename: () => void }) {
  const music = useMusic()
  const { song, view, run, readOnly, t } = music
  const found = clipOf(song, id)
  if (!found) return null
  const { clip, track } = found
  const pattern = patternOf(song, clip.pattern)
  const chosen = view.get().clips
  const open = () => {
    openNotes(music, track)
    view.set({ area: 'notes' })
  }
  const alone = async () => {
    const made = await run<{ pattern?: string }>('clip.makeUnique', { id })
    if (made?.pattern && view.get().clip === id) view.set({ pattern: made.pattern })
  }
  const mute = (muted: boolean) => eachClip(music, chosen.map((one) => ({ command: 'clip.set', params: { id: one, muted } })))
  /** On to the next clip, or to the end of the song. */
  const fill = () => {
    const next = Math.min(...track.clips.filter((one) => one.start > clip.start).map((one) => one.start))
    const end = Number.isFinite(next) ? next : Math.max(song.end, clip.start + clip.duration)
    if (end > clip.start + clip.duration) void run('clip.set', { id, duration: end - clip.start })
  }
  const fade = (field: 'fadeIn' | 'fadeOut') => (value: number | null) => run('clip.set', { id, [field]: Math.round((value ?? 0) * QUARTER) })
  /** As long as the clip leaves room for, or as it is: that of a split clip may go on in the next. */
  const longest = (own: number, other: number) => Math.max(own, clip.duration - other) / QUARTER
  return (
    <>
      {clip.recording ? null : <MenuItem label={t('clip.open')} onSelect={open} testId="music-clip-open" />}
      {readOnly ? null : (
        <>
          <MenuItem label={t(clip.recording ? 'recording.rename' : 'pattern.rename')} disabled={!pattern && !clip.recording} onSelect={onRename} testId="music-clip-rename" />
          {clip.recording ? null : <MenuItem label={t('clip.unique')} disabled={(pattern?.clips ?? 0) < 2} onSelect={() => void alone()} testId="music-clip-unique" />}
          <MenuSeparator />
          <ToggleRow field="muted" of={[{ id, on: clip.muted }]} turns={chosen} label={t('clip.mute')} labelOn={t('clip.unmute')} onToggle={mute} testId="music-clip-mute" />
          <SubMenu path="clip/level" label={t('clip.level')} testId="music-clip-level">
            <MenuFields>
              <SongNumber field={`${id} gain`} label={t('clip.gain')} value={clip.gain} min={-60} max={12} step={0.5} precision={1} unit="dB" onCommit={(gain) => run('clip.set', { id, gain })} />
              <SongNumber field={`${id} fadeIn`} label={t('clip.fadeIn')} value={clip.fadeIn / QUARTER} min={0} max={longest(clip.fadeIn, clip.fadeOut)} step={0.25} precision={3} onCommit={fade('fadeIn')} />
              <SongNumber field={`${id} fadeOut`} label={t('clip.fadeOut')} value={clip.fadeOut / QUARTER} min={0} max={longest(clip.fadeOut, clip.fadeIn)} step={0.25} precision={3} onCommit={fade('fadeOut')} />
            </MenuFields>
          </SubMenu>
          {clip.recording ? null : <MenuItem label={t('clip.fill')} onSelect={fill} testId="music-clip-fill" />}
          <MenuItem label={t('clip.splitAtPlayhead')} shortcut="S" onSelect={() => void splitAtPlayhead(music)} />
          <MenuSeparator />
          <MenuItem label={t('duplicate')} onSelect={() => void duplicateSelected(music)} testId="music-clip-duplicate" />
          <MenuItem label={t('delete')} tone="danger" onSelect={() => void deleteSelected(music)} testId="music-clip-delete" />
        </>
      )}
    </>
  )
}

function SectionRows({ id, onRename }: { id: string; onRename: () => void }) {
  const music = useMusic()
  const { song, player, run, readOnly, t } = music
  const at = song.sections.findIndex((one) => one.id === id)
  const section = song.sections[at]
  if (!section) return null
  const [before, after] = [song.sections[at - 1], song.sections[at + 1]]
  const later = song.sections[at + 2]
  return (
    <>
      <MenuItem label={t('section.loop')} onSelect={() => player.setLoop({ start: section.start, end: section.start + section.duration })} testId="music-section-loop" />
      {readOnly ? null : (
        <>
          <MenuSeparator />
          <MenuItem label={t('rename')} onSelect={onRename} testId="music-section-rename" />
          <ColourMenu now={section.color} set={(color) => void run('section.set', { id, color })} />
          <ToggleRow field="fit" of={[{ id, on: section.fit === 'repeat' }]} label={t('section.repeat')} onToggle={(repeats) => run('section.set', { id, fit: repeats ? 'repeat' : 'fixed' })} testId="music-section-repeat" />
          <MenuSeparator />
          <MenuItem label={t('section.earlier')} disabled={!before} onSelect={() => before && void run('section.move', { id, before: before.id })} testId="music-section-earlier" />
          <MenuItem label={t('section.later')} disabled={!after} onSelect={() => after && void run('section.move', { id, ...(later ? { before: later.id } : {}) })} testId="music-section-later" />
          <MenuItem label={t('section.duplicate')} onSelect={() => void run('edit.duplicate', { ids: [id] })} testId="music-section-duplicate" />
          <MenuItem label={t('delete')} tone="danger" onSelect={() => void run('edit.delete', { ids: [id] })} testId="music-section-delete" />
        </>
      )}
    </>
  )
}

function RulerRows({ beat }: { beat: number }) {
  return (
    <>
      <TempoRows tempos={useTempos()} beat={beat} />
      <MenuSeparator />
    </>
  )
}

export function ArrangeMenu({ opened, onClose, onRename, onSection }: { opened: Opened; onClose: () => void; onRename: (on: On) => void; onSection: (beat: number) => void }) {
  const music = useMusic()
  const { song, time, view, player, readOnly, t } = music
  const { on, at } = opened
  const track = 'track' in on ? song.tracks.find((one) => one.id === on.track) : undefined
  return (
    <ContextMenu ownKeys at={at} onClose={onClose} label={t('arrangement')} testId="music-arrange-menu">
      {'clip' in on ? <ClipRows id={on.clip} onRename={() => onRename(on)} /> : null}
      {'section' in on ? <SectionRows id={on.section} onRename={() => onRename(on)} /> : null}
      {track && 'beat' in on ? (
        <>
          {track.kind === 'audio' ? null : <MenuItem label={t('pattern.add')} disabled={readOnly || track.kind !== 'instrument'} onSelect={() => void addPattern(music, track, on.beat)} testId="music-pattern-add" />}
          <MenuItem label={t('recording.importHere')} disabled={readOnly} onSelect={() => void importSound(music, track, snapped(time, on.beat, view.get().grid))} testId="music-import-here" />
          <MenuItem label={t('keys.paste')} disabled={readOnly} onSelect={() => void paste(music)} />
        </>
      ) : null}
      {'bar' in on ? (
        <>
          {on.tempo === undefined ? null : <RulerRows beat={on.tempo} />}
          <MenuItem label={t('section.add')} disabled={readOnly} onSelect={() => onSection(on.bar)} testId="music-section-add" />
          <MenuItem label={t('loop.clear')} onSelect={() => player.setLoop(null)} />
        </>
      ) : null}
    </ContextMenu>
  )
}
