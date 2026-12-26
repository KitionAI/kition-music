/** How the chosen track sounds: its instrument beside its effects. */
import { keepsKeys } from '../mixer/keepsKeys'
import { EffectsPane } from './EffectsPane'
import { InstrumentPane } from './InstrumentPane'
import { useTrack } from './TrackChoice'

export function SoundPanel() {
  const track = useTrack()
  if (!track) return null
  return (
    <div className="music-sound" onKeyDown={keepsKeys} data-testid="music-sound-panel" data-track={track.id}>
      {track.instrument ? <InstrumentPane track={track} instrument={track.instrument} /> : null}
      <EffectsPane track={track} choice={!track.instrument} />
    </div>
  )
}
