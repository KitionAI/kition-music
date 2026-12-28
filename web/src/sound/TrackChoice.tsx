/** Which track the sound and automation panels show: the chosen one, everywhere in the editor. */
import { Select } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { trackColour } from '../song/colour'
import { trackOf, type Track } from '../song/model'

/** The chosen track. */
export function useTrack(): Track | null {
  const { song } = useMusic()
  return trackOf(song, useView((view) => view.track))
}

export function TrackChoice({ track }: { track: Track }) {
  const { song, view, t } = useMusic()
  return (
    <span className="music-track-choice">
      <span className="music-track-dot" style={{ background: trackColour(song, track) }} aria-hidden="true" />
      <Select size="xs" value={track.id} onChange={(event) => view.set({ track: event.target.value })} aria-label={t('sound.track')} title={t('sound.track')} data-testid="music-sound-track">
        {song.tracks.map((one) => (
          <option key={one.id} value={one.id}>
            {one.name}
          </option>
        ))}
      </Select>
    </span>
  )
}
