/** The notes of the chosen pattern on a piano roll. */
import { Nothing } from './Nothing'
import { NotesTools } from './NotesTools'
import { Roll } from './Roll'
import { useShown } from './shown'

export function PianoRoll() {
  const shown = useShown()
  if (!shown) return <Nothing />
  return (
    <div className="music-notes">
      <NotesTools shown={shown} pencil />
      <Roll shown={shown} />
    </div>
  )
}
