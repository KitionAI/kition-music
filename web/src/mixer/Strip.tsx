/** A track as a channel of the mixer. */
import { useEffect, useRef, useState } from 'react'
import { ArrowLeftIcon, ArrowRightIcon, CopyIcon, EllipsisIcon, PencilIcon, SplineIcon, TrashIcon } from '@kition/tessera/icons/react'
import { ContextMenu, IconButton, LevelMeter, MenuItem, MenuSeparator, RenameField, Select, type ContextMenuPoint, type LevelMeterHandle } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { valueAt } from '../automation/curve'
import { trackColour } from '../song/colour'
import type { Track } from '../song/model'
import { showAutomation } from '../sound/shown'
import { kindName } from '../sound/kindName'
import { DragBar } from './DragBar'
import { FADER, LEVEL_MARKS, LEVEL_NUMBERS, LOUDEST, PAN, QUIETEST, levelText, panText } from './fader'
import { LevelField } from './LevelField'
import { useDraft } from './draft'
import { useLevels } from './levels'
import { submixesFor } from './routes'
import { Slots } from './Slots'
import { useHeard } from './useHeard'

const QUIET = [0, 0]

/** Shows where an automation has a control now, by `move`; without one the control is at the track's `own` value. */
function useMoved(track: Track, param: string, own: number, move: (value: number) => void): void {
  const { player } = useMusic()
  const keys = track.automations.find((one) => one.param === param)?.keys
  const latest = useRef({ own, move })
  latest.current = { own, move }
  useEffect(() => {
    if (!keys?.length) return
    const off = player.onFrame(() => latest.current.move(valueAt(keys, player.beat())))
    return () => {
      off()
      latest.current.move(latest.current.own)
    }
  }, [keys, player])
}

function Meter({ track }: { track: Track }) {
  const { player, t } = useMusic()
  const meter = useRef<LevelMeterHandle>(null)
  useLevels(player, track.id, meter)
  return (
    <div className="music-strip-meter">
      <LevelMeter ref={meter} bare peaks={QUIET} testId="music-strip-meter" channels={[{ name: t('mixer.left'), testId: 'music-strip-level-left' }, { name: t('mixer.right'), testId: 'music-strip-level-right' }]} />
    </div>
  )
}

/** Pan, fader and meter, the level in numbers, mute and solo. */
function Levels({ track, leftOut }: { track: Track; leftOut: boolean }) {
  const { run, view, readOnly, t } = useMusic()
  const volume = useDraft(`${track.id} volume`, track.volume, (value) => run('track.set', { id: track.id, volume: value }))
  const pan = useDraft(`${track.id} pan`, track.pan, (value) => run('track.set', { id: track.id, pan: value }))
  const { muted, solo, toggleMuted, toggleSolo } = useHeard(track)
  const moves = (param: string) => track.automations.some((one) => one.param === param)
  const follow =
    (draft: typeof volume) =>
    (value: number | null, final: boolean): void =>
      final && value !== null ? draft.put(value) : draft.preview(value)
  const cap = useRef<HTMLSpanElement>(null)
  const knob = useRef<HTMLSpanElement>(null)
  const fill = useRef<HTMLSpanElement>(null)
  useMoved(track, 'volume', track.volume, (value) => {
    if (cap.current) cap.current.style.bottom = `${FADER.place(value) * 100}%`
  })
  useMoved(track, 'pan', track.pan, (value) => {
    const at = PAN.place(value) * 100
    if (knob.current) knob.current.style.left = `${at}%`
    if (fill.current) Object.assign(fill.current.style, { left: `${Math.min(50, at)}%`, width: `${Math.abs(at - 50)}%` })
  })
  const place = `${FADER.place(volume.shown) * 100}%`
  const side = PAN.place(pan.shown) * 100
  const mark = (param: string) => (
    <IconButton icon={SplineIcon} size="4xs" pressed label={t('sound.showAutomation')} onClick={() => showAutomation(view, track.id, track.id, param)} data-testid={`music-strip-${param}-automation`} />
  )
  return (
    <div className="music-strip-levels">
      <div className="music-strip-pan" data-automated={moves('pan') || undefined}>
        <DragBar className="music-pan" label={t('mixer.pan')} value={pan.shown} minimum={-1} maximum={1} travel={PAN} rest={0} step={0.05} readOnly={readOnly || moves('pan')} text={panText(pan.shown)} onChange={follow(pan)} testId="music-strip-pan">
          <span ref={fill} className="music-pan-fill" style={{ left: `${Math.min(50, side)}%`, width: `${Math.abs(side - 50)}%` }} />
          <span ref={knob} className="music-pan-knob" style={{ left: `${side}%` }} />
        </DragBar>
        {moves('pan') ? mark('pan') : <span className="music-pan-text">{panText(pan.shown)}</span>}
      </div>
      <div className="music-strip-fader">
        <span className="music-fader-marks" aria-hidden="true">
          {LEVEL_MARKS.map((db) => (
            <span key={db} style={{ bottom: `${FADER.place(db) * 100}%` }} data-number={LEVEL_NUMBERS.includes(db) || undefined}>
              {LEVEL_NUMBERS.includes(db) ? Math.abs(db) : null}
            </span>
          ))}
        </span>
        <DragBar
          className="music-fader"
          label={t('mixer.volume')}
          value={volume.shown}
          minimum={QUIETEST}
          maximum={LOUDEST}
          travel={FADER}
          rest={0}
          step={0.5}
          vertical
          readOnly={readOnly || moves('volume')}
          text={`${levelText(volume.shown)} dB`}
          onChange={follow(volume)}
          testId="music-strip-fader"
        >
          <span ref={cap} className="music-fader-cap" style={{ bottom: place }} />
        </DragBar>
        <Meter track={track} />
      </div>
      <div className="music-strip-level">
        <LevelField label={t('mixer.volume')} value={volume.shown} {...(moves('volume') ? { says: t('sound.auto') } : {})} onChange={(value, final) => (final ? volume.put(value) : volume.preview(value))} width="100%" testId="music-strip-volume" />
        {moves('volume') ? mark('volume') : null}
      </div>
      <div className="music-strip-heard">
        <button
          type="button"
          className="music-mute"
          aria-pressed={muted}
          aria-label={t('mixer.mute')}
          title={t(leftOut && !muted ? 'mixer.leftOut' : 'mixer.mute')}
          data-left-out={(leftOut && !muted) || undefined}
          disabled={readOnly}
          onClick={toggleMuted}
          data-testid="music-strip-mute"
        >
          {t('mixer.muteLetter')}
        </button>
        {track.kind === 'master' ? null : (
          <button type="button" className="music-solo" aria-pressed={solo} aria-label={t('mixer.solo')} title={t('mixer.solo')} disabled={readOnly} onClick={toggleSolo} data-testid="music-strip-solo">
            {t('mixer.soloLetter')}
          </button>
        )}
      </div>
    </div>
  )
}

function Output({ track }: { track: Track }) {
  const { song, run, readOnly, t } = useMusic()
  const master = song.tracks.find((one) => one.kind === 'master')
  if (!master || track.kind === 'master') return null
  return (
    <Select size="3xs" className="music-strip-output" value={track.output ?? master.id} disabled={readOnly} onChange={(event) => void run('track.set', { id: track.id, output: event.target.value })} aria-label={t('mixer.output')} title={t('mixer.output')} data-testid="music-strip-output">
      <option value={master.id}>{master.name}</option>
      {submixesFor(song, track).map((submix) => (
        <option key={submix.id} value={submix.id}>
          {submix.name}
        </option>
      ))}
    </Select>
  )
}

export function Strip({ track, leftOut }: { track: Track; leftOut: boolean }) {
  const { song, sounds, run, view, readOnly, phrase, t } = useMusic()
  const chosen = useView((shown) => shown.track === track.id)
  const [name, setName] = useState<string | null>(null)
  const [menu, setMenu] = useState<ContextMenuPoint | null>(null)
  const strip = useRef<HTMLElement>(null)
  useEffect(() => {
    if (chosen) strip.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [chosen])
  const master = track.kind === 'master'
  const under = kindName({ sounds, phrase, t }, track)
  const others = song.tracks.filter((one) => one.kind !== 'master')
  const place = others.indexOf(track)
  const move = (before: string | undefined) => void run('track.move', { id: track.id, ...(before ? { before } : {}) })
  const duplicate = async () => {
    const made = await run<{ ids?: string[] }>('edit.duplicate', { ids: [track.id] })
    if (made?.ids?.[0]) view.set({ track: made.ids[0] })
  }
  const choose = () => view.set({ track: track.id })
  return (
    <section
      ref={strip}
      className="music-strip"
      aria-label={track.name}
      data-kind={track.kind}
      data-chosen={chosen || undefined}
      data-silent={track.muted || leftOut || undefined}
      data-testid="music-strip"
      data-track={track.id}
      onPointerDownCapture={choose}
      onFocusCapture={choose}
      onContextMenu={(event) => {
        event.preventDefault()
        setMenu({ x: event.clientX, y: event.clientY })
      }}
    >
      <span className="music-strip-edge" style={{ background: trackColour(song, track) }} aria-hidden="true" />
      <header className="music-strip-head">
        {name === null ? (
          <button
            type="button"
            className="music-strip-name"
            title={track.name}
            onDoubleClick={() => {
              if (!readOnly) setName(track.name)
            }}
            data-testid="music-strip-name"
          >
            {track.name}
          </button>
        ) : (
          <RenameField
            value={name}
            label={t('track.name')}
            maxLength={200}
            onChange={setName}
            onDone={(kept) => {
              setName(null)
              if (kept && name.trim() && name.trim() !== track.name) void run('track.rename', { id: track.id, name: name.trim() })
            }}
            testId="music-strip-rename"
          />
        )}
        <IconButton icon={EllipsisIcon} size="3xs" label={t('mixer.trackMenu', { name: track.name })} aria-haspopup="menu" onClick={(event) => { const box = event.currentTarget.getBoundingClientRect(); setMenu({ x: box.left, y: box.bottom + 4 }) }} data-testid="music-strip-more" />
        <button type="button" className="music-strip-under" onClick={() => view.set({ track: track.id, panel: 'sound', area: 'sound' })} title={t('mixer.openSound')} data-testid="music-strip-sound">
          {under}
        </button>
      </header>
      <Slots track={track} />
      <Output track={track} />
      <Levels track={track} leftOut={leftOut} />
      <ContextMenu ownKeys at={menu} onClose={() => setMenu(null)} label={track.name} portal testId="music-strip-menu">
        <MenuItem icon={PencilIcon} label={t('mixer.rename')} disabled={readOnly} onSelect={() => setName(track.name)} testId="music-strip-menu-rename" />
        <MenuItem icon={SplineIcon} label={t('mixer.automateVolume')} onSelect={() => showAutomation(view, track.id, track.id, 'volume')} />
        {master ? null : (
          <>
            <MenuItem icon={ArrowLeftIcon} label={t('mixer.moveLeft')} disabled={readOnly || place <= 0} onSelect={() => move(others[place - 1]?.id)} testId="music-strip-menu-left" />
            <MenuItem icon={ArrowRightIcon} label={t('mixer.moveRight')} disabled={readOnly || place === others.length - 1} onSelect={() => move(others[place + 2]?.id)} testId="music-strip-menu-right" />
            <MenuItem icon={CopyIcon} label={t('mixer.duplicate')} disabled={readOnly} onSelect={() => void duplicate()} testId="music-strip-menu-duplicate" />
            <MenuSeparator />
            <MenuItem icon={TrashIcon} label={t('mixer.delete')} tone="danger-hover" disabled={readOnly} onSelect={() => void run('edit.delete', { ids: [track.id] })} testId="music-strip-menu-delete" />
          </>
        )}
      </ContextMenu>
    </section>
  )
}
