import { useEffect, useId, useRef, useState } from 'react'
import { errorMessage, publikSignInStart, type SignInStep } from '../../api/commands'
import { useEscape } from '../../navigation'
import { t } from '../../strings'

/** The note under the button. */
type Note =
  | { kind: 'none' }
  | { kind: 'waiting' }
  | { kind: 'unreachable'; message: string }
  | { kind: 'failed'; message: string | null }

interface BodyProps {
  /** Signed in. */
  onDone: () => void
  /**
   * The Settings dialog: Not now closes it. Without it the body is the gate's, which has no way
   * past it (ADR-0018).
   */
  onNotNow?: () => void
}

/**
 * Sign in with publik (docs/modules/21-publik-sign-in.md; ADR-0018): the lead, publik's disclosure
 * verbatim, the counting line and the button. Nothing is sent until the button is pressed. Pressing
 * it asks the core to set this computer up and to show publik's sign-in page inside the app, in a
 * window of its own (the web view opens no URL and no browser opens). The answer comes when that
 * window has closed: signed in opens the app; anything else shows its note and the button again.
 * When publik cannot be reached the note says so and the button reads Retry.
 */
function SignInBody({ onDone, onNotNow }: BodyProps) {
  const [note, setNote] = useState<Note>({ kind: 'none' })
  const [starting, setStarting] = useState(false)
  // Bumped when the body is left: an answer that arrives later is dropped.
  const run = useRef(0)
  // The latest onDone, for an answer that arrives after a later render.
  const done = useRef(onDone)
  useEffect(() => {
    done.current = onDone
  })
  useEffect(
    () => () => {
      run.current += 1
    },
    [],
  )

  /** What one answer of run `mine` does. */
  function follow(step: SignInStep | null | undefined, mine: number) {
    if (mine !== run.current) return
    switch (step?.state) {
      case 'signed_in':
        done.current()
        return
      case 'waiting':
        setNote({ kind: 'waiting' })
        return
      case 'unreachable':
        setNote({ kind: 'unreachable', message: step.message ?? '' })
        return
      default:
        setNote({ kind: 'failed', message: step?.message ?? null })
    }
  }

  async function signIn() {
    const mine = run.current
    setStarting(true)
    setNote({ kind: 'none' })
    let step: SignInStep
    try {
      step = await publikSignInStart()
    } catch (reason) {
      if (mine !== run.current) return
      setStarting(false)
      setNote({ kind: 'failed', message: errorMessage(reason) })
      return
    }
    if (mine !== run.current) return
    setStarting(false)
    follow(step, mine)
  }

  // Esc closes the dialog as Not now does; on the gate it does nothing.
  useEscape(onNotNow ?? null)

  const retry = note.kind === 'unreachable' || (note.kind === 'failed' && note.message !== null)
  const failure = note.kind === 'unreachable' || note.kind === 'failed' ? note.message : null

  return (
    <>
      <p>{t('sign_in.lead')}</p>
      <p className="note">{t('ai.setup.disclosure')}</p>
      <p>{t('sign_in.counting')}</p>
      <div className="actions equal">
        <button
          type="button"
          className="primary"
          autoFocus={!onNotNow}
          disabled={starting}
          onClick={() => void signIn()}
        >
          {retry ? t('sign_in.retry') : t('sign_in.title')}
        </button>
      </div>
      {note.kind === 'waiting' && (
        <p role="status" className="note">
          {t('sign_in.waiting')}
        </p>
      )}
      {failure && (
        <p role="alert" className="error">
          {failure}
        </p>
      )}
      {onNotNow && (
        <button type="button" className="link" onClick={onNotNow}>
          {t('sign_in.not_now')}
        </button>
      )}
    </>
  )
}

interface Props {
  /** Signed in: open onboarding, or the path. */
  onDone: () => void
}

/**
 * The gate (module 21; ADR-0018), the first screen of every launch until the install is signed in,
 * before onboarding or the path, with no way past it. It is not a consent screen: it chooses no AI
 * provider and sends nothing until the button is pressed (invariant I12). Esc does nothing here.
 */
export default function SignIn({ onDone }: Props) {
  const headingId = useId()
  return (
    <main className="onboarding sign-in" aria-labelledby={headingId}>
      <h1 id={headingId}>{t('sign_in.title')}</h1>
      <SignInBody onDone={onDone} />
    </main>
  )
}

interface DialogProps {
  /** Signed in: the dialog closes. */
  onDone: () => void
  /** Not now (or Esc): the dialog closes. */
  onClose: () => void
}

/** Sign in with publik from Settings > AI: the same sign-in as a dialog, with Not now. */
export function SignInDialog({ onDone, onClose }: DialogProps) {
  const titleId = useId()
  return (
    <div className="dialog-backdrop">
      <div role="dialog" aria-modal="true" aria-labelledby={titleId} className="dialog ai-setup">
        <h2 id={titleId}>{t('sign_in.title')}</h2>
        <SignInBody onDone={onDone} onNotNow={onClose} />
      </div>
    </div>
  )
}
