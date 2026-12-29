/** The tracks' names beside their clips, with mute, solo and how loud each is now. */
import { useEffect, useRef, useState, type DragEvent, type Ref } from 'react'
import { ContextMenu, MenuItem, MenuSeparator, RenameField, type ContextMenuPoint } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { useHeard } from '../mixer/useHeard'
import type { Track } from '../song/model'
import { bringFiles, filesOf, holdsFiles } from '../recordings/files'
import { trackColour } from '../song/colour'
import { snapped } from '../song/time'
import { kindName } from '../sound/kindName'
import { AddTrack } from './AddTrack'
import { ColourMenu } from './ColourMenu'
import { HEAD, ROW, rowsOf } from './frame'

/** How much of its height a level falls in a second, however many pictures are drawn in it. */
const FALL = 2.4

/** The level over a color edge: its height is the track's peak, falling slowly. */
function Level({ track, colour }: { track: Track; colour: string }) {
  const { player } = useMusic()
  const bar = useRef<HTMLSpanElement>(null)
  const shown = useRef({ height: 0, at: 0 })
  useEffect(
    () =>
      player.onFrame(() => {
        const [left, right] = player.levels(track.id)
        const peak = Math.max(left, right)
        // −60 to 0 dB up the bar.
        const now = peak > 0.001 ? 1 + Math.log10(peak) / 3 : 0
        const at = performance.now()
        const { height: before, at: then } = shown.current
        const height = Math.max(Math.min(1, now), before - (FALL * (at - then)) / 1000)
        shown.current = { height, at }
        if (bar.current) bar.current.style.transform = `scaleY(${height.toFixed(3)})`
      }),
    [player, track.id],
  )
  return (
    <span className="music-head-edge" style={{ background: `color-mix(in oklab, ${colour} 30%, transparent)` }} aria-hidden="true">
      <span ref={bar} style={{ background: colour }} />
    </span>
  )
}

function Head({ track, onMenu, onDrop }: { track: Track; onMenu: (track: Track, at: ContextMenuPoint) => void; onDrop: (dropped: DataTransfer, on: Track) => void }) {
  const { song, sounds, run, view, readOnly, phrase, t } = useMusic()
  const chosen = useView((shown) => shown.track === track.id)
  const [name, setName] = useState<string | null>(null)
  const [over, setOver] = useState(false)
  const master = track.kind === 'master'
  const under = kindName({ sounds, phrase, t }, track)
  const { muted, solo, toggleMuted, toggleSolo } = useHeard(track)
  return (
    <div
      className="music-head"
      style={{ height: ROW }}
      data-chosen={chosen || undefined}
      data-over={over || undefined}
      data-track={track.id}
      data-testid="music-head"
      draggable={!readOnly && !master && name === null}
      onPointerDown={() => view.set({ track: track.id, area: 'arrange' })}
      onContextMenu={(event) => {
        event.preventDefault()
        view.set({ track: track.id })
        onMenu(track, { x: event.clientX, y: event.clientY })
      }}
      onDragStart={(event: DragEvent) => event.dataTransfer.setData('text/kition-track', track.id)}
      onDragOver={(event) => {
        if (readOnly || !(event.dataTransfer.types.includes('text/kition-track') || holdsFiles(event.dataTransfer))) return
        event.preventDefault()
        setOver(true)
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault()
        setOver(false)
        if (!readOnly) onDrop(event.dataTransfer, track)
      }}
    >
      <Level track={track} colour={trackColour(song, track)} />
      <span className="music-head-names">
        {name !== null ? (
          <RenameField
            value={name}
            label={t('track.name')}
            maxLength={200}
            onChange={setName}
            onDone={(commit) => {
              setName(null)
              if (commit && name.trim() && name !== track.name) void run('track.rename', { id: track.id, name: name.trim() })
            }}
            testId="music-head-rename"
          />
        ) : (
          <button type="button" className="music-head-name" onDoubleClick={() => !readOnly && !master && setName(track.name)} onFocus={() => view.set({ track: track.id })} title={track.name}>
            {track.name}
          </button>
        )}
        <span className="kui-muted music-head-under">{under}</span>
      </span>
      {master ? null : (
        <span className="music-head-buttons">
          <button type="button" className="music-letter" data-tone="mute" aria-pressed={muted} aria-label={t('track.mute')} title={t('track.mute')} disabled={readOnly} onClick={toggleMuted} data-testid="music-head-mute">
            M
          </button>
          <button type="button" className="music-letter" data-tone="solo" aria-pressed={solo} aria-label={t('track.solo')} title={t('track.solo')} disabled={readOnly} onClick={toggleSolo} data-testid="music-head-solo">
            S
          </button>
        </span>
      )}
    </div>
  )
}

export function TrackHeads({ rows }: { rows: Ref<HTMLDivElement> }) {
  const music = useMusic()
  const { song, time, player, run, view, readOnly, t } = music
  const now = useRef(music)
  now.current = music
  const [menu, setMenu] = useState<{ track: Track; at: ContextMenuPoint } | null>(null)
  const close = () => setMenu(null)
  const track = menu ? song.tracks.find((one) => one.id === menu.track.id) : undefined
  const at = track ? song.tracks.indexOf(track) : -1
  const [above, below] = [song.tracks[at - 1], song.tracks[at + 2]]
  const show = (panel: 'mixer' | 'sound' | 'automation') => () => view.set({ panel, open: true, area: panel })
  return (
    <div className="music-heads" role="group" aria-label={t('tracks')}>
      <div className="music-heads-top" style={{ height: HEAD }}>
        <AddTrack />
      </div>
      <div className="music-heads-rows">
        <div ref={rows}>
          {rowsOf(song).map((one) => (
            <Head
              key={one.id}
              track={one}
              onMenu={(chosen, place) => setMenu({ track: chosen, at: place })}
              onDrop={(dropped, on) => {
                const moved = dropped.getData('text/kition-track')
                // A name has no place in time: files begin where the song is, as they do beside the arrangement.
                if (holdsFiles(dropped)) void bringFiles(() => now.current, filesOf(dropped), on.id, snapped(time, player.beat(), view.get().grid))
                else if (moved && moved !== on.id) void run('track.move', { id: moved, ...(on.kind === 'master' ? {} : { before: on.id }) })
              }}
            />
          ))}
        </div>
      </div>
      {menu && track ? (
        <ContextMenu ownKeys at={menu.at} onClose={close} label={track.name} testId="music-head-menu">
          <MenuItem label={t('panel.sound')} onSelect={show('sound')} />
          <MenuItem label={t('panel.mixer')} onSelect={show('mixer')} />
          <MenuItem label={t('panel.automation')} onSelect={show('automation')} />
          {readOnly || track.kind === 'master' ? null : (
            <>
              <MenuSeparator />
              <ColourMenu now={track.color} set={(color) => void run('track.set', { id: track.id, color })} />
              <MenuItem label={t('track.up')} disabled={!above} onSelect={() => above && void run('track.move', { id: track.id, before: above.id })} />
              <MenuItem label={t('track.down')} disabled={!below} onSelect={() => below && void run('track.move', { id: track.id, ...(below.kind === 'master' ? {} : { before: below.id }) })} />
              <MenuItem label={t('duplicate')} onSelect={() => void run('edit.duplicate', { ids: [track.id] })} />
              <MenuItem label={t('delete')} tone="danger" onSelect={() => void run('edit.delete', { ids: [track.id] })} testId="music-head-delete" />
            </>
          )}
        </ContextMenu>
      ) : null}
    </div>
  )
}
