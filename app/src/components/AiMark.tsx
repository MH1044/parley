import { t } from '../strings'

/**
 * The small "AI" after an AI-only control's label while AI is not set up (module 16, Scope 7):
 * text, not colour alone. The control itself carries the accessible name `aiLabel(label)`
 * (./aiLabel), so the mark is hidden from assistive technology.
 */
export default function AiMark() {
  return (
    <span className="ai-mark" aria-hidden="true">
      {t('ai.mark')}
    </span>
  )
}
