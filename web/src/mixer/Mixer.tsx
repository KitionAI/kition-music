/** The mixer: a strip for each track in the song's order, a submix marked among them, the master always in sight. */
import { useMemo } from 'react'
import { AddTrack } from '../arrange/AddTrack'
import { useMusic } from '../music'
import { keepsKeys } from './keepsKeys'
import { leftOut } from './routes'
import { Strip } from './Strip'

export function Mixer() {
  const { song, t } = useMusic()
  const silent = useMemo(() => leftOut(song), [song])
  const master = song.tracks.find((track) => track.kind === 'master')
  return (
    <div className="music-mixer" role="group" aria-label={t('panel.mixer')} onKeyDown={keepsKeys} data-testid="music-mixer-strips">
      {song.tracks.map((track) => (track === master ? null : <Strip key={track.id} track={track} leftOut={silent.has(track.id)} />))}
      <div className="music-mixer-add">
        <AddTrack />
      </div>
      {master ? <Strip track={master} leftOut={false} /> : null}
    </div>
  )
}
