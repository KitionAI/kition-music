/** How a value of the chosen track changes over the song: which value, and its lane. */
import { useEffect, useMemo, useRef, useState } from 'react'
import { EraserIcon, MaximizeIcon, PlusIcon, TrashIcon, ZoomInIcon, ZoomOutIcon } from '@kition/tessera/icons/react'
import { ContextMenu, IconButton, MenuItem, MenuSeparator, Select, type ContextMenuPoint } from '@kition/base/editor'
import { useDraft } from '../mixer/draft'
import { keepsKeys } from '../mixer/keepsKeys'
import { useMusic } from '../music'
import { trackColour } from '../song/colour'
import type { Key, Track } from '../song/model'
import { snapped } from '../song/time'
import { shown } from '../sound/shown'
import { TrackChoice, useTrack } from '../sound/TrackChoice'
import { useStore } from '../view/store'
import { EASINGS, eased, easingName, valueAt } from './curve'
import { KeyBar } from './KeyBar'
import { changed, withKey, withoutKeys } from './keys'
import { Lane, LaneRuler, LaneScale } from './Lane'
import { useLaneWindow } from './laneWindow'
import { targetsOf, type Target } from './targets'

const NONE: ReadonlySet<number> = new Set()
/** The least a lane shows, in bars. */
const LEAST_BARS = 4

/** Every value there is, those that are automated first. */
function TargetChoice({ targets, target }: { targets: readonly Target[]; target: Target }) {
  const { t } = useMusic()
  const automated = targets.filter((one) => one.keys.length)
  const groups = new Map<string, Target[]>()
  for (const one of targets) if (!one.keys.length) groups.set(one.group, [...(groups.get(one.group) ?? []), one])
  return (
    <Select size="xs" className="music-lane-target" value={target.key} onChange={(event) => shown.set({ target: event.target.value })} aria-label={t('lane.target')} title={t('lane.target')} data-testid="music-lane-target">
      {automated.length ? (
        <optgroup label={t('sound.automated')}>
          {automated.map((one) => (
            <option key={one.key} value={one.key}>
              {`● ${one.name}`}
            </option>
          ))}
        </optgroup>
      ) : null}
      {[...groups].map(([group, all]) => (
        <optgroup key={group} label={group}>
          {all.map((one) => (
            <option key={one.key} value={one.key}>
              {one.key === target.key ? one.name : one.short}
            </option>
          ))}
        </optgroup>
      ))}
    </Select>
  )
}

const placesOf = (keys: readonly Key[]) => keys.map((key) => key.time).join()

function Panel({ track, targets, target }: { track: Track; targets: readonly Target[]; target: Target }) {
  const { song, time, run, view: editor, player, readOnly, t } = useMusic()
  const draft = useDraft<readonly Key[]>(`${target.key} keys`, target.keys, (keys) => {
    // Without its last key it is no automation any more, but still what the person looks at.
    shown.set({ target: target.key })
    return run('automation.set', { id: target.owner, param: target.param, keys })
  })
  const keys = draft.shown
  const [choice, setChoice] = useState({ of: target.key, keys: NONE })
  const setChosen = (keys: ReadonlySet<number>) => setChoice({ of: target.key, keys })
  // Those of the value that was shown before are not of this one.
  const chosen = choice.of === target.key ? choice.keys : NONE
  const [menu, setMenu] = useState<ContextMenuPoint | null>(null)
  // A key is chosen by its place among the others: when another change moved them, none is.
  const times = placesOf(target.keys)
  const known = useRef(times)
  const own = useRef(times)
  useEffect(() => {
    if (times !== known.current && times !== own.current) setChoice({ of: target.key, keys: NONE })
    known.current = times
  }, [target.key, times])
  const put = (next: readonly Key[]) => {
    own.current = placesOf(next)
    draft.put(next)
  }
  const held = useMemo(() => (([...chosen].every((index) => index < keys.length)) ? chosen : new Set([...chosen].filter((index) => index < keys.length))), [chosen, keys.length])
  const field = useRef<HTMLDivElement>(null)
  const end = Math.max(song.end, target.keys.at(-1)?.time ?? 0, LEAST_BARS * time.barAt(0))
  const view = useLaneWindow(field, time.barStart(end - 1) + time.barAt(end))
  const colour = trackColour(song, track)
  const addHere = () => {
    const at = snapped(time, player.beat(), editor.get().grid)
    const made = withKey(keys, at, keys.length ? target.tidy(valueAt(keys, at)) : target.value, target.stepped)
    setChosen(new Set([made.index]))
    put(made.keys)
  }
  return (
    <div className="music-automation" onKeyDown={keepsKeys} data-testid="music-lane-panel" data-track={track.id} data-target={target.key}>
      <header className="music-sound-head">
        <TrackChoice track={track} />
        <TargetChoice targets={targets} target={target} />
        <KeyBar target={target} keys={keys} chosen={held} onChoose={setChosen} onPreview={draft.preview} onPut={put} />
        <span className="music-sound-rest" />
        <IconButton icon={PlusIcon} size="xs" label={t('lane.add')} disabled={readOnly} onClick={addHere} data-testid="music-lane-add" />
        <IconButton icon={EraserIcon} size="xs" label={t('lane.remove')} disabled={readOnly || !keys.length} onClick={() => { setChosen(NONE); put([]) }} data-testid="music-lane-remove" />
        <IconButton icon={ZoomOutIcon} size="xs" label={t('lane.zoomOut')} onClick={() => view.zoom(0.5)} />
        <IconButton icon={ZoomInIcon} size="xs" label={t('lane.zoomIn')} onClick={() => view.zoom(2)} />
        <IconButton icon={MaximizeIcon} size="xs" label={t('lane.zoomFit')} onClick={() => view.zoom(null)} />
      </header>
      <div className="music-lane-grid">
        <span />
        <LaneRuler view={view} />
        <LaneScale target={target} height={view.height} />
        <div ref={field} className="music-lane-field">
          {view.width ? <Lane key={target.key} target={target} keys={keys} chosen={held} onChoose={setChosen} onPreview={draft.preview} onPut={put} onMenu={setMenu} view={view} colour={colour} /> : null}
          {keys.length ? null : <p className="music-lane-hint">{t(readOnly ? 'lane.none' : 'lane.hint', { value: target.text(target.value) })}</p>}
        </div>
      </div>
      <ContextMenu ownKeys at={menu} onClose={() => setMenu(null)} label={t('lane.easing')} portal testId="music-lane-menu">
        {EASINGS.map((name) => (
          <MenuItem
            key={name}
            label={t(`lane.easing.${name}`)}
            checked={[...held].every((index) => keys[index] && easingName(keys[index]) === name)}
            disabled={readOnly}
            onSelect={() => put(changed(keys, held, (key) => eased(key, name)))}
            testId={`music-lane-menu-${name}`}
          />
        ))}
        <MenuSeparator />
        <MenuItem
          icon={TrashIcon}
          label={t('lane.delete')}
          tone="danger-hover"
          disabled={readOnly}
          onSelect={() => {
            put(withoutKeys(keys, held))
            setChosen(NONE)
          }}
          testId="music-lane-menu-delete"
        />
      </ContextMenu>
    </div>
  )
}

export function Automation() {
  const music = useMusic()
  const { song, sounds, phrase, t } = music
  const track = useTrack()
  const wanted = useStore(shown, (now) => now.target)
  const targets = useMemo(() => (track ? targetsOf({ song, sounds, phrase, t }, track) : []), [phrase, song, sounds, t, track])
  const target = targets.find((one) => one.key === wanted) ?? targets.find((one) => one.keys.length) ?? targets[0]
  if (!track || !target) return null
  return <Panel key={track.id} track={track} targets={targets} target={target} />
}
