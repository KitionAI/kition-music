/** Mute and solo of a track, for its head beside the clips and its strip in the mixer. */
import { useMusic } from '../music'
import type { Track } from '../song/model'
import { useDraft } from './draft'

export function useHeard(track: Track) {
  const { run } = useMusic()
  const muted = useDraft(`${track.id} muted`, track.muted, (on) => run('track.set', { id: track.id, muted: on }))
  const solo = useDraft(`${track.id} solo`, track.solo, (on) => run('track.set', { id: track.id, solo: on }))
  return {
    muted: muted.shown,
    solo: solo.shown,
    // Each press turns round what the one before it made, here or in the other, also while the song has that not yet.
    toggleMuted: () => muted.put(!muted.latest()),
    toggleSolo: () => solo.put(!solo.latest()),
  }
}
