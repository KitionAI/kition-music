/** The row over the note editors: the tool, and the pattern's name, length and swing. */
import { useState } from 'react'
import { AlignStartVerticalIcon, ChevronsDownUpIcon, ChevronsUpDownIcon, MousePointerIcon, PencilIcon, StretchHorizontalIcon, WandSparklesIcon, ZoomInIcon, ZoomOutIcon } from '@kition/tessera/icons/react'
import { Button, IconButton, RenameField, Segmented } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { SongNumber } from '../view/SongNumber'
import { useStore } from '../view/store'
import { humanize, quantize } from './edits'
import { drawn, roll, rowWithin, scaleWithin, type Tool } from './settings'
import type { Shown } from './shown'

function Name({ shown: { pattern } }: { shown: Shown }) {
  const { run, readOnly, t } = useMusic()
  const [typed, setTyped] = useState<string | null>(null)
  const done = (commit: boolean) => {
    const name = typed?.trim()
    setTyped(null)
    if (commit && name && name !== pattern.name) void run('pattern.rename', { id: pattern.id, name })
  }
  if (typed !== null) return <RenameField value={typed} label={t('notes.name')} onChange={setTyped} onDone={done} check={(text) => text.trim() !== ''} maxLength={200} grow testId="music-notes-name-field" />
  return (
    <Button variant="ghost" size="xs" className="music-notes-name" title={t('notes.rename')} disabled={readOnly} onClick={() => setTyped(pattern.name)} data-testid="music-notes-name">
      {pattern.name}
    </Button>
  )
}

function Shape({ shown: { pattern, bar, beat } }: { shown: Shown }) {
  const { song, run, readOnly, t } = useMusic()
  return (
    <>
      <SongNumber
        field={`${pattern.id} bars`}
        label={t('notes.bars')}
        value={pattern.duration / bar}
        min={beat / bar}
        max={999}
        step={1}
        precision={3}
        width={92}
        disabled={readOnly}
        onCommit={(value) => run('pattern.set', { id: pattern.id, duration: Math.round((value ?? 1) * bar) })}
        inputTestId="music-notes-bars"
      />
      <SongNumber
        field={`${pattern.id} swing`}
        label={t('notes.swing')}
        value={pattern.swing === null ? null : pattern.swing * 100}
        placeholder={String(Math.round(song.swing * 100))}
        empties
        min={0}
        max={100}
        step={1}
        precision={0}
        unit="%"
        width={104}
        disabled={readOnly}
        onCommit={(value) => run('pattern.set', { id: pattern.id, swing: value === null ? null : value / 100 })}
        inputTestId="music-notes-swing"
        inputProps={{ title: t('notes.swingOf') }}
      />
    </>
  )
}

/** An edit changes every clip that plays the pattern: that is said, with a way out. */
function Sharing({ shown: { pattern, clip } }: { shown: Shown }) {
  const { run, view, readOnly, t } = useMusic()
  if (pattern.clips < 2) return null
  const alone = async () => {
    if (!clip) return
    const made = await run<{ pattern?: string }>('clip.makeUnique', { id: clip.id })
    if (made?.pattern) view.set({ pattern: made.pattern, notes: [] })
  }
  return (
    <>
      <span className="kui-hint" title={t('notes.sharedHint')} data-testid="music-notes-shared">
        {t('notes.shared', { count: pattern.clips })}
      </span>
      {clip && !readOnly ? (
        <Button variant="ghost" size="xs" title={t('notes.uniqueHint')} onClick={() => void alone()} data-testid="music-notes-unique">
          {t('notes.unique')}
        </Button>
      ) : null}
    </>
  )
}

function Zoom() {
  const { t } = useMusic()
  const [wide, high] = [(factor: number) => () => roll.set({ scale: scaleWithin(drawn.scale * factor) }), (by: number) => () => roll.set({ row: rowWithin(drawn.row + by) })]
  return (
    <span className="music-notes-group">
      <IconButton icon={ZoomOutIcon} size="xs" label={t('notes.zoomOut')} onClick={wide(1 / 1.4)} data-testid="music-notes-zoom-out" />
      <IconButton icon={ZoomInIcon} size="xs" label={t('notes.zoomIn')} onClick={wide(1.4)} data-testid="music-notes-zoom-in" />
      <IconButton icon={StretchHorizontalIcon} size="xs" label={t('notes.zoomFit')} onClick={() => roll.set({ scale: null })} data-testid="music-notes-zoom-fit" />
      <IconButton icon={ChevronsDownUpIcon} size="xs" label={t('notes.rowsLower')} onClick={high(-3)} data-testid="music-notes-rows-lower" />
      <IconButton icon={ChevronsUpDownIcon} size="xs" label={t('notes.rowsHigher')} onClick={high(3)} data-testid="music-notes-rows-higher" />
    </span>
  )
}

/** `pencil`: the editor has a tool that draws, and a zoom (the piano roll). */
export function NotesTools({ shown, pencil = false }: { shown: Shown; pencil?: boolean }) {
  const music = useMusic()
  const { readOnly, t } = music
  const tool = useStore(roll, (now) => now.tool)
  const grid = useView((view) => view.grid)
  const some = useView((view) => view.notes.length > 0)
  return (
    <div className="music-notes-tools" role="toolbar" aria-label={t('notes.tools')} data-testid="music-notes-tools">
      {pencil ? (
        <Segmented<Tool>
          label={t('notes.tool')}
          value={tool}
          disabled={readOnly}
          onChange={(next) => roll.set({ tool: next })}
          segments={[
            { value: 'select', icon: MousePointerIcon, label: t('notes.select'), testId: 'music-notes-tool-select' },
            { value: 'pencil', icon: PencilIcon, label: t('notes.pencil'), testId: 'music-notes-tool-pencil' },
          ]}
        />
      ) : null}
      <IconButton
        icon={AlignStartVerticalIcon}
        size="xs"
        label={t(some ? 'notes.quantize' : 'notes.quantizeAll')}
        disabled={readOnly || grid <= 0 || !shown.notes?.length}
        onClick={() => void quantize(music, shown)}
        data-testid="music-notes-quantize"
      />
      <IconButton icon={WandSparklesIcon} size="xs" label={t('notes.humanize')} disabled={readOnly || !shown.notes?.length} onClick={() => void humanize(music, shown)} data-testid="music-notes-humanize" />
      <span className="music-notes-gap" />
      <Name key={shown.pattern.id} shown={shown} />
      <Shape key={`shape ${shown.pattern.id}`} shown={shown} />
      <Sharing shown={shown} />
      <span className="music-transport-rest" />
      {pencil ? <Zoom /> : null}
    </div>
  )
}
