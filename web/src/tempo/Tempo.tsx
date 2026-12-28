/** The tempo in the bar over the song: that of the playhead's place, and a menu with all of its changes. */
import { useEffect, useRef, useState } from 'react'
import { TrendingUpIcon } from '@kition/tessera/icons/react'
import { IconButton, MenuButton, MenuItem, MenuSeparator } from '@kition/base/editor'
import { useMusic } from '../music'
import { movesTo, tempoAt } from '../song/tempos'
import { snapped } from '../song/time'
import { Bpm } from './Bpm'
import { TempoRows } from './TempoRows'
import { useTempos, type Tempos } from './useTempos'

/** The changes of the song by the keyboard: a row goes to its place, and the rows over it are for that. */
function Changes({ tempos }: { tempos: Tempos }) {
  const { player, time, view, t } = useMusic()
  // Where the playhead was when the menu opened: it may go on.
  const [beat, setBeat] = useState(() => {
    const now = player.beat()
    const here = tempos.all[tempoAt(tempos.all, now)]?.start
    return here === now ? now : snapped(time, now, view.get().grid)
  })
  return (
    <>
      <TempoRows tempos={tempos} beat={beat} />
      <MenuSeparator />
      {tempos.all.map(({ start, bpm }, at) => {
        const next = movesTo(tempos.all, at)
        const go = () => {
          setBeat(start)
          player.seek(start)
        }
        return <MenuItem key={start} keepOpen label={t('tempo.at', { place: time.place(start), bpm: next ? `${bpm} → ${next.bpm}` : bpm })} checked={start === beat} onSelect={go} testId="music-tempo-go" />
      })}
    </>
  )
}

export function Tempo() {
  const { player, t } = useMusic()
  const tempos = useTempos()
  const { all } = tempos
  /** The start of the tempo that is shown. It stays while the person enters another, whatever is played. */
  const [start, setStart] = useState(0)
  const busy = useRef(false)
  useEffect(
    () =>
      player.onFrame(() => {
        if (!busy.current) setStart(all[tempoAt(all, player.beat())]?.start ?? 0)
      }),
    [all, player],
  )
  return (
    <>
      <span className="music-tempo" data-testid="music-tempo">
        <Bpm key={start} tempos={tempos} at={tempoAt(all, start)} onBusy={(now) => (busy.current = now)} />
      </span>
      <MenuButton
        portal
        label={t('tempo.changes')}
        menuTestId="music-tempo-menu"
        trigger={({ open, toggle }) => <IconButton icon={TrendingUpIcon} label={t('tempo.changes')} aria-expanded={open} onClick={toggle} data-testid="music-tempo-changes" />}
      >
        <Changes tempos={tempos} />
      </MenuButton>
    </>
  )
}
