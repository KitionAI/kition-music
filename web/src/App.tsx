import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import {
  EditorFrame,
  KitEditorProvider,
  catalogTabs,
  commandMenuTabs,
  createKitStrings,
  fileTab,
  isMac,
  useKitEditorState,
  useKitSession,
  type HostConnection,
  type KitEngine,
  type KitCanvasHandle,
  type Phrases,
} from '@kition/base/editor'
import { Lower } from './Lower'
import { Transport } from './Transport'
import { Arrangement } from './arrange/Arrangement'
import { describe, engineManifest } from './engine'
import { exportOptions } from './exports'
import { SHORTCUTS, ownKey, viewMenu, type OwnCommand } from './menus'
import { MusicProvider, type Music } from './music'
import { useTyping } from './player/typing'
import { useInstruments } from './player/instruments'
import { usePlayed, usePlayer } from './player/usePlayer'
import { bringFiles, filesOf, holdsFiles } from './recordings/files'
import { MidiImport, type ImportMidi } from './recordings/MidiImport'
import { agentSounds } from './recordings/agent'
import { useRecordings } from './recordings/useRecordings'
import { useSounds } from './sound/sounds'
import { clock, madeTracks } from './song/model'
import { snapped } from './song/time'
import { useNotes } from './song/notes'
import { CATALOGS } from './strings'
import { copySelected, deleteSelected, duplicateSelected, nudge, paste, selectAll, selected, splitAtPlayhead } from './view/actions'
import { createSent } from './view/sent'
import { createStore, useStore } from './view/store'
import { FIRST_VIEW, follow, type View } from './view/view'

/** The menus after File, in the bar's order. */
const MENU_ORDER = ['Edit', 'View']
/** Commands on what is selected: run from a menu or a key, they take the selection. */
const ON_THE_SELECTION: Readonly<Record<string, (music: Music) => Promise<void>>> = { 'edit.delete': deleteSelected, 'edit.duplicate': duplicateSelected }

/**
 * A song: its sections and tracks with their clips over the editors of what is selected, with the
 * frame every kit has. What plays is made in the page (`player`), from the same score an export uses.
 */
export function App({ host, phrase }: { host: HostConnection; phrase: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const engine = useMemo(engineManifest, [])
  const opened = useRef<KitEngine | null>(null)
  const agentAttachments = useMemo(() => agentSounds(host, () => opened.current), [host])
  const session = useKitSession(host, engine, describe, { agentAttachments })
  opened.current = session.doc
  const editor = useKitEditorState(session, host, t, 'music', phrase)
  const canvas = useRef<KitCanvasHandle>(null)
  const [zoom, setZoom] = useState(1)
  const view = useMemo(() => createStore<View>(FIRST_VIEW), [])

  const { commands, byId } = editor
  const { doc, info, state: song } = session
  const change = session.change.revision
  const sent = useMemo(() => createSent(() => doc?.info.revision ?? 0), [doc])
  const notes = useNotes(doc, change, song?.patterns ?? [], sent)
  const sounds = useSounds(doc)
  const player = usePlayer()
  const recordings = useRecordings(host, doc, change, song, player, t)
  const instruments = useInstruments(doc, change, player, t)
  const time = usePlayed(player, doc, change, song, recordings.got + instruments)
  useEffect(() => {
    if (song) follow(view, song)
  }, [song, view])

  // Before the picture is seen: what has arrived in this song is no more on its way.
  useLayoutEffect(() => {
    if (info) sent.drawn('song', info.revision)
  }, [info, sent])

  // Its questions are asked inside the frame, so that is where it is made (`MidiImport`).
  const midi = useRef<ImportMidi>(async () => undefined)
  const run = useRef(editor.run)
  run.current = editor.run
  const music = useMemo<Music | null>(
    () =>
      song && time
        ? {
            song,
            notes,
            time,
            player,
            view,
            sounds,
            recordings,
            // Into this song only, not into one that has taken its place.
            importMidi: async (file) => {
              if (latest.current?.sent === sent) await midi.current(file)
            },
            sent,
            run: async <R,>(command: string, params: Record<string, unknown>) => {
              const answer = await run.current(command, params)
              return answer === null ? null : (JSON.parse(answer) as R)
            },
            steps: async (steps) => {
              const answer = await run.current('edit.steps', { steps })
              return answer === null ? null : (JSON.parse(answer) as { results: Record<string, unknown>[] }).results
            },
            readOnly: host.readOnly === true,
            t,
            phrase,
          }
        : null,
    [host, notes, phrase, player, recordings, sent, song, sounds, t, time, view],
  )
  const latest = useRef(music)
  latest.current = music

  useTyping(player, view, useStore(view, (shown) => shown.typing))

  const own = useCallback(
    (command: OwnCommand) => {
      const now = latest.current
      if (!now) return
      const { loop, looping, clicking } = player.state.get()
      const { typing, follow: following } = view.get()
      if (command === 'transport.play') player.toggle()
      else if (command === 'transport.start') player.seek(looping && loop ? loop.start : 0)
      else if (command === 'transport.loop') player.setLoop(loop ?? { start: 0, end: now.song.end || 4 * now.time.barAt(0) }, !looping)
      else if (command === 'transport.metronome') player.setClicking(!clicking)
      else if (command === 'transport.keyboard') view.set({ typing: !typing })
      else if (command === 'view.follow') view.set({ follow: !following })
      else if (command === 'clip.splitAtPlayhead') void splitAtPlayhead(now)
    },
    [player, view],
  )

  const keyDown = (event: KeyboardEvent<HTMLDivElement>): boolean => {
    const now = latest.current
    if (!now) return false
    const main = isMac() ? event.metaKey : event.ctrlKey
    const key = event.key.toLowerCase()
    if (main && !event.altKey && !event.shiftKey) {
      if (key === 'c') return copySelected(now)
      if (key === 'x') {
        if (copySelected(now)) void deleteSelected(now)
        return true
      }
      if (key === 'v') void paste(now)
      else if (key === 'a') selectAll(now)
      else if (key === 'd') void duplicateSelected(now)
      else return false
      return true
    }
    if (main || event.metaKey || event.ctrlKey) return false
    if (key === 'delete' || key === 'backspace') {
      void deleteSelected(now)
      return true
    }
    if (key === 'escape' && selected(now).length) {
      view.set({ clips: [], notes: [], section: null })
      return true
    }
    if (key.startsWith('arrow') && selected(now).length) {
      const up = event.shiftKey ? 12 : 1
      void nudge(now, key === 'arrowleft' ? -1 : key === 'arrowright' ? 1 : 0, key === 'arrowup' ? up : key === 'arrowdown' ? -up : 0)
      return true
    }
    if (event.altKey || event.shiftKey || event.repeat) return false
    const command = ownKey(event.key)
    if (command) own(command)
    return command !== null
  }

  const looping = useStore(player.state, (state) => state.looping)
  const clicking = useStore(player.state, (state) => state.clicking)
  const typing = useStore(view, (shown) => shown.typing)
  const following = useStore(view, (shown) => shown.follow)
  const tabs = useMemo(() => {
    const on: Readonly<Record<string, boolean>> = { 'kit:transport.loop': looping, 'kit:transport.metronome': clicking, 'kit:transport.keyboard': typing, 'kit:view.follow': following }
    return [
      fileTab({ byId, host, t: editor.t }),
      ...commandMenuTabs(commands.filter((command) => command.menu[0] !== 'File'), {
        order: MENU_ORDER,
        phrase,
        onCommand: (command) => {
          const act = ON_THE_SELECTION[command]
          if (!act) void editor.run(command, {})
          else if (latest.current) void act(latest.current)
        },
      }),
      ...catalogTabs(viewMenu(t), {
        phrase,
        view: ['View'],
        checked: (command) => on[command],
        onKitCommand: (command) => {
          const name = command.slice('kit:'.length)
          if (name.startsWith('view.zoom')) void editor.run(name)
          else own(name as OwnCommand)
        },
      }),
    ]
  }, [byId, clicking, commands, editor, following, host, looping, own, phrase, t, typing])

  const exporting = useMemo(() => exportOptions(t), [t])
  const shortcuts = useMemo(() => SHORTCUTS.map(({ group, label, keys }) => ({ group: t(group), label: t(label), keys })), [t])
  const body = useRef<HTMLDivElement>(null)

  const tracks = song ? madeTracks(song) : 0
  return (
    <KitEditorProvider editor={editor}>
      <EditorFrame
        tabs={tabs}
        autosave
        exportOptions={exporting}
        canvas={canvas}
        zoom={zoom}
        onKeyDown={keyDown}
        shortcuts={shortcuts}
        status={
          song ? (
            <span className="music-facts" data-testid="music-facts">
              <span>{t('length', { time: clock(song.seconds), bars: song.bars })}</span>
              <span>{t(tracks === 1 ? 'tracks.one' : 'tracks.other', { count: tracks })}</span>
            </span>
          ) : null
        }
      >
        <div
          className="music-body"
          ref={body}
          // A file let go of beside the arrangement is imported too; the browser would open it in place of the editor.
          onDragOver={(event) => {
            if (!event.defaultPrevented && holdsFiles(event.dataTransfer)) event.preventDefault()
          }}
          onDrop={(event) => {
            if (event.defaultPrevented || !holdsFiles(event.dataTransfer)) return
            event.preventDefault()
            if (time) void bringFiles(() => latest.current, filesOf(event.dataTransfer), null, snapped(time, player.beat(), view.get().grid))
          }}
        >
          {music ? (
            <MusicProvider value={music}>
              <MidiImport into={midi} />
              <Transport />
              <Arrangement canvas={canvas} onZoom={setZoom} />
              <Lower within={body} />
            </MusicProvider>
          ) : null}
        </div>
      </EditorFrame>
    </KitEditorProvider>
  )
}
