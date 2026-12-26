/** Fields in a menu, where a press keeps it open. */
import type { ReactNode } from 'react'

/** What a field and its caret answer to; the menu would go to another row with them. */
const OWN = /^(Arrow(Up|Down|Left|Right)|Home|End)$/

export function MenuFields({ testId, children }: { testId?: string; children: ReactNode }) {
  return (
    <div
      className="music-menu-fields"
      data-keep-open
      data-testid={testId}
      onKeyDown={(event) => {
        if (OWN.test(event.key)) event.stopPropagation()
      }}
    >
      {children}
    </div>
  )
}
