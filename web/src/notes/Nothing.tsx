/** The note editors when no pattern is chosen: why, and a way to begin. */
import { Button } from '@kition/base/editor'
import { useMusic, useView } from '../music'
import { trackOf } from '../song/model'

export function Nothing() {
  const { song, time, player, view, steps, readOnly, t } = useMusic()
  const chosen = trackOf(song, useView((now) => now.track))
  const track = chosen?.kind === 'instrument' ? chosen : null
  const add = async () => {
    if (!track) return
    // The playhead's bar, or the first after it that is free on the track.
    let start = time.barStart(player.beat())
    for (const clip of track.clips) if (clip.start < start + time.barAt(start) && clip.start + clip.duration > start) start = nextBar(clip.start + clip.duration)
    const made = await steps([
      { command: 'pattern.add', params: { name: track.name, duration: time.barAt(start) } },
      { command: 'clip.add', params: { track: track.id, pattern: '$0', start } },
    ])
    const [pattern, clip] = (made ?? []).map((answer) => (typeof answer.id === 'string' ? answer.id : null))
    if (pattern && clip) view.set({ pattern, clip, clips: [clip], notes: [] })
  }
  const nextBar = (beat: number) => {
    const bar = time.barStart(beat)
    return bar === beat ? bar : bar + time.barAt(bar)
  }
  return (
    <div className="music-notes-nothing" data-testid="music-notes-nothing">
      <p>{t(track ? 'notes.nothing' : chosen?.kind === 'audio' ? 'recording.noNotes' : 'notes.nothingChosen')}</p>
      {track && !readOnly ? (
        <Button variant="secondary" size="sm" onClick={() => void add()} data-testid="music-notes-new">
          {t('notes.newOn', { track: track.name })}
        </Button>
      ) : null}
    </div>
  )
}
