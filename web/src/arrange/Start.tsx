/** What an empty song offers: a first track, with a place to write its notes. */
import { Button } from '@kition/base/editor'
import { useMusic } from '../music'
import { importSound } from '../recordings/edits'
import { addTrack } from './AddTrack'

export function Start() {
  const music = useMusic()
  const { sounds, phrase, t } = music
  return (
    <div className="music-empty" data-testid="music-empty" onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
      <p>{t('start')}</p>
      <div className="music-empty-sounds">
        {sounds.instruments.map((sound) => (
          <Button key={sound.kind} variant="secondary" size="sm" onClick={() => void addTrack(music, sound.kind, true)} data-testid={`music-empty-${sound.kind}`}>
            {phrase(sound.name)}
          </Button>
        ))}
        <Button variant="secondary" size="sm" onClick={() => void importSound(music, null, 0)} data-testid="music-empty-import">
          {t('recording.import')}
        </Button>
      </div>
    </div>
  )
}
