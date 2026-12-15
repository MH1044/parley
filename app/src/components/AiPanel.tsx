import { useId } from 'react'
import { useEscape } from '../navigation'
import { t, type StringKey } from '../strings'

/** The AI features whose controls open the short panel first (module 16, Scope 5). */
export type AiFeature =
  | 'check'
  | 'story'
  | 'voice'
  | 'speaking'
  | 'conversation'
  | 'photo'
  | 'media'

/** Each feature's line, with its cost from the feature map (PUBLIK-INTEGRATION §5). */
const LINES: Record<AiFeature, StringKey> = {
  check: 'ai.panel.check',
  story: 'ai.panel.story',
  voice: 'ai.panel.voice',
  speaking: 'ai.panel.speaking',
  conversation: 'ai.panel.conversation',
  photo: 'ai.panel.photo',
  media: 'ai.panel.media',
}

interface Props {
  feature: AiFeature
  /** Set it up or Details: the full Set up AI features dialog takes the panel's place. */
  onSetUp: () => void
  /** Not now or Esc: the action is cancelled and nothing is sent. */
  onNotNow: () => void
}

/**
 * The short panel an AI feature's control opens while AI is not set up (module 16): the feature's
 * one line with its cost in dollars, Set it up, Not now and Details. It calls no command, chooses
 * no provider and accepts nothing: Set it up and Details lead to the full consent dialog, which
 * still comes before the first request (invariant I12).
 */
export default function AiPanel({ feature, onSetUp, onNotNow }: Props) {
  const titleId = useId()
  useEscape(onNotNow)
  return (
    <div className="dialog-backdrop">
      <div role="dialog" aria-modal="true" aria-labelledby={titleId} className="dialog ai-panel">
        <h2 id={titleId}>{t('ai.panel.title')}</h2>
        <p>{t(LINES[feature])}</p>
        <div className="actions">
          <button type="button" className="primary" autoFocus onClick={onSetUp}>
            {t('ai.panel.set_up')}
          </button>
          <button type="button" onClick={onNotNow}>
            {t('ai.panel.not_now')}
          </button>
        </div>
        <button type="button" className="link" onClick={onSetUp}>
          {t('ai.panel.details')}
        </button>
      </div>
    </div>
  )
}
