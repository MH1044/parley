import { useEffect, useId, useRef, useState } from 'react'
import {
  errorMessage,
  publikSignInCheck,
  publikSignInSkip,
  publikSignInStart,
  type SignInStep,
} from '../../api/commands'
import { useEscape } from '../../navigation'
import { t } from '../../strings'

/** The wait between two sign-in checks. */
const CHECK_EVERY_MS = 3_000

/** The most checks one press of Sign in with publik makes: 10 minutes, one every 3 seconds. */
const MAX_CHECKS = 200

/** The note under the buttons. */
type Note =
  | { kind: 'none' }
  | { kind: 'waiting' }
  | { kind: 'timeout' }
  | { kind: 'unreachable'; message: string }
  | { kind: 'failed'; message: string | null }

interface BodyProps {
  /** Signed in, or (on the first-launch screen) Use Parley without signing in was pressed. */
  onDone: () => void
  /**
   * The Settings dialog: Not now closes it, and there is no Use Parley without signing in.
   * Without it the body is the first-launch screen's.
   */
  onNotNow?: () => void
}

/**
 * Sign in with publik (docs/modules/21-publik-sign-in.md): the lead, publik's disclosure verbatim,
 * the counting line and the two buttons. Nothing is sent until a button is pressed. Sign in with
 * publik asks the core to set this computer up and open publik's sign-in page in the browser (the
 * web view opens no URL), then checks every 3 seconds, at most 200 times, with one timer that stops
 * at the first answer that is not "waiting", when the button is pressed again (the checks start
 * over) and when the screen or dialog is left. A failed check is never retried by itself.
 */
function SignInBody({ onDone, onNotNow }: BodyProps) {
  const [note, setNote] = useState<Note>({ kind: 'none' })
  const [starting, setStarting] = useState(false)
  const [leaving, setLeaving] = useState(false)
  // The one timer of the checks.
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  // Bumped by every press, by every stop and when the body is left: an answer that arrives for an
  // earlier run is dropped.
  const run = useRef(0)
  // The latest onDone, for answers that arrive after a later render.
  const done = useRef(onDone)
  useEffect(() => {
    done.current = onDone
  })

  // Leaving the screen, or closing the dialog, stops the checks.
  useEffect(
    () => () => {
      run.current += 1
      if (timer.current !== null) clearTimeout(timer.current)
      timer.current = null
    },
    [],
  )

  function stop() {
    run.current += 1
    if (timer.current !== null) clearTimeout(timer.current)
    timer.current = null
  }

  /** What one answer of run `mine` does, after `checks` checks. */
  function follow(step: SignInStep | null | undefined, mine: number, checks: number) {
    if (mine !== run.current) return
    switch (step?.state) {
      case 'signed_in':
        stop()
        done.current()
        return
      case 'waiting':
        if (checks >= MAX_CHECKS) {
          stop()
          setNote({ kind: 'timeout' })
          return
        }
        setNote({ kind: 'waiting' })
        timer.current = setTimeout(() => void check(mine, checks + 1), CHECK_EVERY_MS)
        return
      case 'unreachable':
        stop()
        setNote({ kind: 'unreachable', message: step.message ?? '' })
        return
      default:
        stop()
        setNote({ kind: 'failed', message: step?.message ?? null })
    }
  }

  /** Check number `n` of run `mine`: one publik_sign_in_check. */
  async function check(mine: number, n: number) {
    timer.current = null
    if (mine !== run.current) return
    try {
      follow(await publikSignInCheck(), mine, n)
    } catch (reason) {
      if (mine !== run.current) return
      stop()
      setNote({ kind: 'failed', message: errorMessage(reason) })
    }
  }

  async function signIn() {
    stop()
    const mine = run.current
    setStarting(true)
    // While waiting, the waiting note stays until the new answer.
    if (note.kind !== 'waiting') setNote({ kind: 'none' })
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
    follow(step, mine, 0)
  }

  async function skip() {
    stop()
    setLeaving(true)
    try {
      await publikSignInSkip()
    } catch {
      // Not remembered this time, so the screen comes back at the next launch; Parley opens anyway.
    }
    done.current()
  }

  function notNow() {
    stop()
    onNotNow?.()
  }

  // Esc closes the dialog as Not now does; on the first-launch screen it does nothing.
  useEscape(onNotNow ? notNow : null)

  const noToken = note.kind === 'failed' && note.message === t('sign_in.no_token')
  const failure = note.kind === 'unreachable' || note.kind === 'failed' ? note.message : null

  return (
    <>
      <p>{t('sign_in.lead')}</p>
      <p className="note">{t('ai.setup.disclosure')}</p>
      <p>{t('sign_in.counting')}</p>
      <div className="actions equal">
        {!noToken && (
          <button
            type="button"
            className="primary"
            autoFocus={!onNotNow}
            disabled={starting}
            onClick={() => void signIn()}
          >
            {note.kind === 'unreachable' ? t('sign_in.retry') : t('sign_in.title')}
          </button>
        )}
        {!onNotNow && (
          <button type="button" disabled={leaving} onClick={() => void skip()}>
            {t('sign_in.skip')}
          </button>
        )}
      </div>
      {note.kind === 'waiting' && (
        <p role="status" className="note">
          {t('sign_in.waiting')}
        </p>
      )}
      {note.kind === 'timeout' && (
        <p role="status" className="note">
          {t('sign_in.timeout')}
        </p>
      )}
      {failure && (
        <p role="alert" className="error">
          {failure}
        </p>
      )}
      {onNotNow && (
        <button type="button" className="link" onClick={notNow}>
          {t('sign_in.not_now')}
        </button>
      )}
    </>
  )
}

interface Props {
  /** Signed in, or Use Parley without signing in: open onboarding, or the path. */
  onDone: () => void
}

/**
 * The first screen of the first launch (module 21; ADR-0016), before onboarding or the path:
 * shown until the learner signs in or goes on without signing in. It is not a consent screen: it
 * chooses no AI provider and sends nothing until a button is pressed (invariant I12). Esc does
 * nothing here.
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
  /** Not now (or Esc): the dialog closes and any checks stop. */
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
