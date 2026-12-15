import type { ReactNode } from 'react'
import { t } from '../strings'

/**
 * The navigation of the narrow layout, fixed to the bottom edge, with touch targets of at least
 * 48 dp (the `.bottom-nav` rules in index.css). It holds the same buttons as the side navigation.
 */
export function BottomNav({ children }: { children: ReactNode }) {
  return (
    <nav className="bottom-nav" aria-label={t('nav.bottom')}>
      {children}
    </nav>
  )
}

/** The navigation of the wide layout, beside the content. */
export function SideNav({ children }: { children: ReactNode }) {
  return (
    <nav className="actions" aria-label={t('nav.side')}>
      {children}
    </nav>
  )
}
