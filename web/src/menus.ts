/**
 * The editor's own menu rows and keys: playing, and the frame's zoom. File, Edit and the rest come
 * from the engine's commands (`commandMenuTabs`), which name their menus themselves.
 */
import type { MenuRow } from '@kition/base/editor'

const VIEW = ['View']

export type OwnCommand = 'transport.play' | 'transport.start' | 'transport.loop' | 'transport.metronome' | 'transport.keyboard' | 'view.follow' | 'clip.splitAtPlayhead'

/** What the editor does itself, by the string that names each. */
const OWN: readonly { name: OwnCommand; label: string; shortcut: string; key: string }[] = [
  { name: 'transport.play', label: 'menu.play', shortcut: 'Space', key: ' ' },
  { name: 'transport.start', label: 'transport.start', shortcut: 'Home', key: 'home' },
  { name: 'transport.loop', label: 'transport.loop', shortcut: 'L', key: 'l' },
  { name: 'transport.metronome', label: 'transport.metronome', shortcut: 'C', key: 'c' },
  { name: 'transport.keyboard', label: 'transport.keyboard', shortcut: 'K', key: 'k' },
  { name: 'view.follow', label: 'view.follow', shortcut: 'F', key: 'f' },
  { name: 'clip.splitAtPlayhead', label: 'clip.splitAtPlayhead', shortcut: 'S', key: 's' },
]

/** The commands of the frame's zoom. */
const ZOOM = [
  { name: 'view.zoomIn', label: 'zoomIn', shortcut: 'Cmd+=' },
  { name: 'view.zoomOut', label: 'zoomOut', shortcut: 'Cmd+-' },
  { name: 'view.zoomToFit', label: 'zoomToFit', shortcut: 'Cmd+0' },
] as const

export function viewMenu(t: (key: string) => string): readonly MenuRow[] {
  const row = ({ name, label, shortcut }: { name: string; label: string; shortcut: string }): MenuRow => ({ path: VIEW, label: t(label), command: `kit:${name}`, shortcut })
  return [...OWN.map(row), { path: VIEW, label: '', command: '---' }, ...ZOOM.map(row)]
}

/** What a key without Cmd or Ctrl does. */
export const ownKey = (key: string): OwnCommand | null => OWN.find((one) => one.key === key.toLowerCase())?.name ?? null

/** The keys the editor handles itself, for the list of shortcuts. */
export const SHORTCUTS: readonly { group: string; label: string; keys: readonly string[] }[] = [
  ...OWN.map(({ label, shortcut }) => ({ group: 'keys.playing', label, keys: [shortcut] })),
  { group: 'keys.editing', label: 'keys.nudge', keys: ['Left', 'Right'] },
  { group: 'keys.editing', label: 'keys.transpose', keys: ['Up', 'Down'] },
  { group: 'keys.editing', label: 'keys.octave', keys: ['Shift+Up', 'Shift+Down'] },
  { group: 'keys.editing', label: 'keys.next', keys: ['Alt+Left', 'Alt+Right'] },
  { group: 'keys.editing', label: 'keys.louder', keys: ['Alt+Shift+Up', 'Alt+Shift+Down'] },
  { group: 'keys.editing', label: 'keys.selectAll', keys: ['Cmd+A'] },
  { group: 'keys.editing', label: 'keys.copy', keys: ['Cmd+C'] },
  { group: 'keys.editing', label: 'keys.cut', keys: ['Cmd+X'] },
  { group: 'keys.editing', label: 'keys.paste', keys: ['Cmd+V'] },
]
