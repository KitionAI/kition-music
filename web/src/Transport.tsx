/** The bar over the song: play, the place that is heard, tempo and time signature, the grid, loop, metronome. */
import { useEffect, useRef } from 'react'
import { ActivityIcon, KeyboardIcon, MagnetIcon, PauseIcon, PlayIcon, RepeatIcon, SkipBackIcon } from '@kition/tessera/icons/react'
import { IconButton, KitElement, Select } from '@kition/base/editor'
import { useMusic, usePlayerState, useView } from './music'
import { Tempo } from './tempo/Tempo'
import { GRIDS } from './view/view'

/** `1:02.35`, for the clock that runs. */
function running(seconds: number): string {
  const parts = Math.floor(Math.max(0, seconds) * 100)
  const minutes = Math.floor(parts / 6000)
  return `${minutes}:${String(Math.floor(parts / 100) % 60).padStart(2, '0')}.${String(parts % 100).padStart(2, '0')}`
}

/** Bar and beat, and the time, written straight into the page while the song plays. */
function Place() {
  const { player, time, t } = useMusic()
  const bars = useRef<HTMLSpanElement>(null)
  const seconds = useRef<HTMLSpanElement>(null)
  useEffect(
    () =>
      player.onFrame(() => {
        const beat = player.beat()
        if (bars.current) bars.current.textContent = time.label(beat)
        if (seconds.current) seconds.current.textContent = running(time.seconds(beat))
      }),
    [player, time],
  )
  return (
    <span className="music-place" role="timer" aria-label={t('place')} data-testid="music-place">
      <span ref={bars} className="music-place-bars" data-testid="music-place-bars" />
      <span ref={seconds} className="music-place-seconds" data-testid="music-place-seconds" />
    </span>
  )
}

const METERS = ['4/4', '3/4', '2/4', '5/4', '6/8', '7/8', '9/8', '12/8']

function MeterField() {
  const { song, run, readOnly, t } = useMusic()
  const first = song.meters[0] ?? { numerator: 4, denominator: 4 }
  const shown = `${first.numerator}/${first.denominator}`
  const all = METERS.includes(shown) ? METERS : [shown, ...METERS]
  return (
    <Select
      aria-label={t('meter')}
      title={t('meter')}
      value={shown}
      disabled={readOnly || song.meters.length > 1}
      onChange={(event) => {
        const [numerator, denominator] = event.target.value.split('/').map(Number)
        void run('song.setMeter', { meters: [{ start: 0, numerator, denominator }] })
      }}
      data-testid="music-meter"
    >
      {all.map((meter) => (
        <option key={meter}>{meter}</option>
      ))}
    </Select>
  )
}

export function Transport() {
  const { player, view, phrase, t } = useMusic()
  const playing = usePlayerState((state) => state.playing)
  const looping = usePlayerState((state) => state.looping)
  const loop = usePlayerState((state) => state.loop)
  const clicking = usePlayerState((state) => state.clicking)
  const failure = usePlayerState((state) => state.failure)
  const dropouts = usePlayerState((state) => state.dropouts)
  const grid = useView((shown) => shown.grid)
  const typing = useView((shown) => shown.typing)
  const octave = useView((shown) => shown.octave)
  return (
    <div className="kui-bar music-transport" role="toolbar" aria-label={t('transport')} data-testid="music-transport">
      <KitElement id="control:transport.start">
        <IconButton icon={SkipBackIcon} label={t('transport.start')} onClick={() => player.seek(looping && loop ? loop.start : 0)} data-testid="music-start" />
      </KitElement>
      <KitElement id="control:transport.play">
        <IconButton icon={playing ? PauseIcon : PlayIcon} variant="secondary" label={t(playing ? 'transport.pause' : 'transport.play')} onClick={player.toggle} data-testid="music-play" />
      </KitElement>
      <Place />
      <KitElement id="control:transport.loop">
        <IconButton icon={RepeatIcon} label={t('transport.loop')} pressed={looping} disabled={!loop} onClick={() => player.setLoop(loop, !looping)} data-testid="music-loop" />
      </KitElement>
      <KitElement id="control:transport.metronome">
        <IconButton icon={ActivityIcon} label={t('transport.metronome')} pressed={clicking} onClick={() => player.setClicking(!clicking)} data-testid="music-metronome" />
      </KitElement>
      <span className="music-transport-gap" />
      <Tempo />
      <MeterField />
      <span className="music-transport-gap" />
      <MagnetIcon size={14} aria-hidden="true" className="kui-muted" />
      <Select aria-label={t('grid')} title={t('grid')} value={String(grid)} onChange={(event) => view.set({ grid: Number(event.target.value) })} data-testid="music-grid">
        {GRIDS.map((one) => (
          <option key={one.grid} value={one.grid}>
            {t(one.label)}
          </option>
        ))}
      </Select>
      <KitElement id="control:transport.keyboard">
        <IconButton icon={KeyboardIcon} label={t('transport.keyboard')} pressed={typing} onClick={() => view.set({ typing: !typing })} data-testid="music-keyboard" />
      </KitElement>
      {typing ? <span className="kui-muted music-octave">{t('octave', { octave })}</span> : null}
      <span className="music-transport-rest" />
      {failure ? (
        <span role="alert" className="music-failure" data-testid="music-failure">
          {t('noSound', { why: phrase(failure) })}
        </span>
      ) : dropouts ? (
        <span className="kui-muted" data-testid="music-dropouts">
          {t('dropouts', { count: dropouts })}
        </span>
      ) : null}
    </div>
  )
}
