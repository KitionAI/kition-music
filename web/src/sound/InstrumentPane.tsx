/** A track's instrument: which it is, its preset, its parameters and keys to try it. */
import { RotateCcwIcon } from '@kition/tessera/icons/react'
import { FolderOpenIcon } from '@kition/tessera/icons/react'
import { IconButton, Select, toast } from '@kition/base/editor'
import { useMusic } from '../music'
import { loadSampler, soundForSampler } from '../recordings/edits'
import type { Instrument, Track } from '../song/model'
import { Drums, Keyboard } from './Keys'
import { ParamForm } from './ParamForm'
import { ownValues } from './params'
import { showAutomation } from './shown'
import { SAMPLER, instrumentOf } from './sounds'
import { TrackChoice } from './TrackChoice'

/** What a sampler plays: a sound of the song, or another file. */
function SamplerSound({ track, instrument }: { track: Track; instrument: Instrument }) {
  const music = useMusic()
  const { song, recordings, run, readOnly, t } = music
  const missing = instrument.recording !== null && recordings.peaks.get(instrument.recording) === null
  return (
    <>
      <Select
        size="xs"
        value={instrument.recording ?? ''}
        disabled={readOnly}
        onChange={(event) => void run('instrument.set', { id: track.id, recording: event.target.value })}
        aria-label={t('recording.played')}
        title={t('recording.played')}
        data-testid="music-sampler-sound"
      >
        {song.recordings.map((one) => (
          <option key={one.id} value={one.id}>
            {one.id === instrument.recording && missing ? recordings.missing(one) : one.name}
          </option>
        ))}
      </Select>
      <IconButton icon={FolderOpenIcon} label={t('recording.load')} disabled={readOnly} onClick={() => void loadSampler(music, track.id)} data-testid="music-sampler-load" />
    </>
  )
}

export function InstrumentPane({ track, instrument }: { track: Track; instrument: Instrument }) {
  const music = useMusic()
  const { sounds, run, steps, view, readOnly, phrase, t } = music
  const sound = instrumentOf(sounds, instrument.kind)
  if (!sound) return null
  // Without a preset an instrument sounds as the first one, which sets nothing.
  const preset = instrument.preset ?? sound.presets.find((one) => !Object.keys(one.params).length)?.preset ?? ''
  const own = ownValues(sound, preset)
  const changed = sound.params.filter((one) => Math.abs((instrument.params[one.param] ?? one.default) - own[one.param]!) > 1e-9)
  // What the sound itself has is taken out of the song; what the preset sets is written.
  const written = (param: string, value: number) => (value === sound.params.find((one) => one.param === param)?.default ? null : value)
  const change = async (kind: string, next?: string) => {
    const automated = instrument.automations.length > 0
    const plays = kind !== SAMPLER ? null : instrument.recording ? { first: [], recording: instrument.recording } : await soundForSampler(music)
    if (kind === SAMPLER && !plays) return
    const command = { command: 'instrument.change', params: { id: track.id, kind, ...(next ? { preset: next } : {}), ...(plays ? { recording: plays.recording } : {}) } }
    const made = (await steps([...(plays?.first ?? []), command]))?.at(-1) as { notesOutOfRange?: number } | undefined
    if (made && automated) toast.info(t('sound.automationGone'))
    if (made?.notesOutOfRange) toast.info(t(made.notesOutOfRange === 1 ? 'sound.outside.one' : 'sound.outside.other', { count: made.notesOutOfRange }))
  }
  return (
    <section className="music-sound-pane" aria-label={t('sound.instrument')} data-testid="music-sound-instrument">
      <header className="music-sound-head">
        <TrackChoice track={track} />
        <Select size="xs" value={instrument.kind} disabled={readOnly} onChange={(event) => void change(event.target.value)} aria-label={t('sound.instrument')} title={t('sound.instrument')} data-testid="music-sound-kind">
          {sounds.instruments.map((one) => (
            <option key={one.kind} value={one.kind}>
              {phrase(one.name)}
            </option>
          ))}
        </Select>
        <Select size="xs" value={preset} disabled={readOnly} onChange={(event) => void change(instrument.kind, event.target.value)} aria-label={t('sound.preset')} title={t('sound.preset')} data-testid="music-sound-preset">
          {sound.presets.map((one) => (
            <option key={one.preset} value={one.preset}>
              {phrase(one.name)}
            </option>
          ))}
        </Select>
        {instrument.kind === SAMPLER ? <SamplerSound track={track} instrument={instrument} /> : null}
        {changed.length ? (
          <IconButton
            icon={RotateCcwIcon}
            label={t('sound.backAll')}
            disabled={readOnly}
            onClick={() => void run('instrument.set', { id: track.id, params: Object.fromEntries(changed.map(({ param }) => [param, written(param, own[param]!)])) })}
            data-testid="music-sound-back"
          />
        ) : null}
      </header>
      <div className="music-sound-body">
        {sound.drums ? null : <Keyboard track={track.id} sound={sound} />}
        <ParamForm
          key={instrument.id}
          owner={instrument.id}
          params={sound.params}
          values={instrument.params}
          own={own}
          automations={instrument.automations}
          onCommit={(param, value) => run('instrument.set', { id: track.id, params: { [param]: written(param, value) } })}
          canAutomate={() => true}
          onAutomation={(param) => showAutomation(view, track.id, instrument.id, param)}
        />
        {sound.drums ? <Drums track={track.id} sound={sound} /> : null}
      </div>
    </section>
  )
}
