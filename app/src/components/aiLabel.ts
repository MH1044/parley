import { t } from '../strings'

/** A control marked as using AI gets this accessible name: "Check with AI, uses AI" (module 16). */
export function aiLabel(label: string): string {
  return t('ai.mark_label', { label })
}
