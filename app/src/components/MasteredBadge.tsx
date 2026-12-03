import { t } from '../strings'

/**
 * The badge of a mastered skill (module 15): an icon with the text "Mastered", so the state is
 * never told by colour or shape alone.
 */
export default function MasteredBadge() {
  return (
    <span className="badge mastered">
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <path d="M8 1.5l1.9 4 4.4.5-3.3 3 .9 4.4L8 11.2l-3.9 2.2.9-4.4-3.3-3 4.4-.5z" />
      </svg>
      <span>{t('badge.mastered')}</span>
    </span>
  )
}
