import { useEffect, useId, useState } from 'react'
import { t } from '../strings'

interface Props {
  /** The screen is one that is left only through its own controls (a lesson or a story). */
  active: boolean
  /** Leave was chosen: the answers so far are already saved. */
  onLeave: () => void
}

/**
 * Catches the system back button (the web view's history step, which Android sends on Back) while
 * a lesson is open, and asks before leaving: "Leave this lesson? Your answers so far are saved."
 * A sentinel history entry is kept on top, so the page itself is never left.
 */
export function BackGuard({ active, onLeave }: Props) {
  const [asking, setAsking] = useState(false)
  const titleId = useId()

  useEffect(() => {
    if (!active) return
    const sentinel = { parleyGuard: true }
    const push = () => {
      try {
        window.history.pushState(sentinel, '')
      } catch {
        // A web view without history still has its own controls.
      }
    }
    push()
    function onPop() {
      setAsking(true)
      push()
    }
    window.addEventListener('popstate', onPop)
    return () => {
      window.removeEventListener('popstate', onPop)
      try {
        if ((window.history.state as { parleyGuard?: boolean } | null)?.parleyGuard) {
          window.history.go(-1)
        }
      } catch {
        // Nothing to undo.
      }
    }
  }, [active])

  if (!asking) return null
  return (
    <div className="dialog-backdrop">
      <div role="dialog" aria-modal="true" aria-labelledby={titleId} className="dialog">
        <h2 id={titleId}>{t('leave.title')}</h2>
        <div className="actions">
          <button type="button" onClick={onLeave}>
            {t('leave.leave')}
          </button>
          <button type="button" className="primary" autoFocus onClick={() => setAsking(false)}>
            {t('leave.stay')}
          </button>
        </div>
      </div>
    </div>
  )
}
