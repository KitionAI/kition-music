import type { KeyboardEvent } from 'react'

/** Keys that act on the selected clips; pressed in the mixer or beside it they are not meant for those. */
const ON_CLIPS = /^(Delete|Backspace|Arrow)/

export function keepsKeys(event: KeyboardEvent<HTMLElement>): void {
  if (ON_CLIPS.test(event.key) && !event.metaKey && !event.ctrlKey) event.stopPropagation()
}
