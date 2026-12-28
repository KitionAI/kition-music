/** Adds a track with one of the instruments, or a submix, after the chosen track. */
import { PlusIcon } from '@kition/tessera/icons/react'
import { Button, MenuButton, MenuItem, MenuSeparator } from '@kition/base/editor'
import { useMusic, type Music } from '../music'
import { importSound, soundForSampler } from '../recordings/edits'
import { SAMPLER, isDrums } from '../sound/sounds'

/** Adds a track, with `writing` also an empty pattern at the start of the song, and opens its notes. */
export async function addTrack(music: Music, kind: string | null, writing = false): Promise<void> {
  const { steps, song, time, sounds, view, phrase, t } = music
  const sound = sounds.instruments.find((one) => one.kind === kind)
  const chosen = song.tracks.findIndex((track) => track.id === view.get().track)
  const before = song.tracks[chosen + 1]
  const name = sound ? phrase(sound.name) : t('track.submix')
  const drums = isDrums(sound)
  const bar = time.barAt(0)
  // A sampler plays a sound of the song, or one that comes with it.
  const plays = sound?.kind === SAMPLER ? await soundForSampler(music) : null
  if (sound?.kind === SAMPLER && !plays) return
  const first = plays?.first ?? []
  const made = await steps([
    ...first,
    {
      command: 'track.add',
      params: { name, ...(sound ? { instrument: { kind: sound.kind, ...(plays ? { recording: plays.recording } : {}) } } : { kind: 'submix' }), ...(chosen >= 0 && before && before.kind !== 'master' ? { before: before.id } : {}) },
    },
    ...(writing
      ? [
          { command: 'pattern.add', params: { name, duration: drums ? bar : 4 * bar } },
          { command: 'clip.add', params: { track: `$${first.length}`, pattern: `$${first.length + 1}`, start: 0, duration: 4 * bar } },
        ]
      : []),
  ])
  if (!made) return
  const [track, pattern, clip] = made.slice(first.length).map((answer) => String(answer.id))
  view.set({ track, section: null, ...(pattern && clip ? { pattern, clip, clips: [clip], notes: [], panel: drums ? 'steps' : 'notes', open: true } : {}) })
}

export function AddTrack({ quiet = false }: { quiet?: boolean }) {
  const music = useMusic()
  const { sounds, phrase, t, readOnly } = music
  if (readOnly) return null
  return (
    <MenuButton
      placement="auto"
      menuTestId="music-add-track-menu"
      trigger={({ toggle }) => (
        <Button variant="ghost" size="xs" onClick={toggle} aria-label={t('track.add')} title={t('track.add')} iconOnly={quiet} data-testid="music-add-track">
          <PlusIcon size={14} aria-hidden="true" />
          {quiet ? null : t('track.add')}
        </Button>
      )}
    >
      {sounds.instruments.map((sound) => (
        <MenuItem key={sound.kind} label={phrase(sound.name)} onSelect={() => void addTrack(music, sound.kind)} testId={`music-add-${sound.kind}`} />
      ))}
      <MenuSeparator />
      <MenuItem label={t('recording.import')} onSelect={() => void importSound(music)} testId="music-add-audio" />
      <MenuItem label={t('track.submix')} onSelect={() => void addTrack(music, null)} testId="music-add-submix" />
    </MenuButton>
  )
}
