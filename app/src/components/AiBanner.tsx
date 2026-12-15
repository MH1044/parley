import { useState, type ReactNode } from 'react'
import {
  aiReconnectPublik,
  errorMessage,
  publikGetPlan,
  type AiStatus,
  type AppError,
} from '../api/commands'
import { t } from '../strings'

interface Props {
  error: AppError
  /** Kept for callers that still pass the status's claim state; the 402 action is always Get a plan. */
  claimState?: string | null
  /** Try again after `busy` and `ai_invalid`. */
  onRetry?: () => void
  /** Reconnect succeeded: the new status. */
  onStatus?: (status: AiStatus) => void
  /** More ways out the caller offers, inside the same alert (module 10: Use the local model). */
  children?: ReactNode
}

/**
 * The one thing an AI error says, and its one way out (docs/PUBLIK-INTEGRATION.md §9; ADR-0018): a
 * 402 shows its message, with the app's reason for needing credit above it when publik gave one,
 * and exactly one action, **Get a plan**, which shows publik's plan page inside the app (the
 * browser opens only when publik gives no inside page); a disconnected publik API offers
 * Reconnect; busy and unusable answers offer Try again; anything else shows its message.
 */
export default function AiBanner({ error, onRetry, onStatus, children }: Props) {
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)

  async function act(action: () => Promise<unknown>) {
    setBusy(true)
    setFailure(null)
    try {
      await action()
    } catch (reason) {
      setFailure(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  const reconnect = () =>
    act(async () => {
      const status = await aiReconnectPublik()
      if (status) onStatus?.(status)
    })

  let body
  switch (error.code) {
    case 'needs_credit': {
      const action = error.action ?? {}
      const insideUrl = typeof action.inside_url === 'string' ? action.inside_url : null
      const why = typeof action.why === 'string' && action.why.trim() ? action.why : null
      const features = Array.isArray(action.features)
        ? action.features.filter((f): f is string => typeof f === 'string' && f.trim() !== '')
        : []
      body = (
        <>
          {why && (
            <>
              <p>
                <strong>{t('ai.banner.why_title')}</strong>
              </p>
              <p>{why}</p>
            </>
          )}
          {features.length > 0 && (
            <>
              <p>{t('ai.banner.features_title')}</p>
              <ul>
                {features.map((feature) => (
                  <li key={feature}>{feature}</li>
                ))}
              </ul>
            </>
          )}
          <p>{error.message}</p>
          <button
            type="button"
            className="link"
            disabled={busy}
            onClick={() =>
              void act(async () => {
                const status = await publikGetPlan(insideUrl)
                if (status) onStatus?.(status)
              })
            }
          >
            {t('ai.link.get_plan')}
          </button>
          <p>{t('ai.banner.or_settings')}</p>
        </>
      )
      break
    }
    case 'disconnected':
      body = (
        <>
          <p>{error.message}</p>
          <button type="button" disabled={busy} onClick={() => void reconnect()}>
            {t('ai.banner.reconnect')}
          </button>
        </>
      )
      break
    case 'busy':
    case 'ai_invalid':
      body = (
        <>
          <p>{error.message}</p>
          {onRetry && (
            <button type="button" disabled={busy} onClick={onRetry}>
              {t('ai.banner.try_again')}
            </button>
          )}
        </>
      )
      break
    default:
      body = <p>{error.message}</p>
  }

  return (
    <div role="alert" className="ai-banner">
      {body}
      {children}
      {failure && <p className="error">{failure}</p>}
    </div>
  )
}
