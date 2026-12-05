import type { WeekDay } from '../api/commands'
import { t, type StringKey } from '../strings'

interface Props {
  streak: number
  freezes?: number
  /** This week, Monday to Sunday: a row of dots under the streak (on the path). */
  week?: WeekDay[]
}

/** How a day of the week row is told: practised, kept by a freeze, missed, or to come. */
function dayState(day: WeekDay): 'active' | 'frozen' | 'missed' | 'future' {
  if (day.active) return 'active'
  if (day.frozen) return 'frozen'
  return day.future ? 'future' : 'missed'
}

/**
 * The streak in days ("🔥 3 days", the test report's wording; the flame is hidden from screen
 * readers, which hear "Streak: 3 days"), the freezes banked when there are any, and on the path
 * this week's row of dots, each day named for screen readers.
 */
export default function StreakBadge({ streak, freezes = 0, week }: Props) {
  return (
    <div className="streak-badge">
      <span className="streak-days">
        <span className="visually-hidden">{t('streak.label')} </span>
        <span aria-hidden="true">🔥</span>{' '}
        {streak === 1 ? t('streak.days_one') : t('streak.days', { n: streak })}
      </span>
      {freezes > 0 && <span className="streak-freezes">{t('streak.freezes', { n: freezes })}</span>}
      {week && week.length === 7 && (
        <ol className="week" aria-label={t('week.label')}>
          {week.map((day, index) => {
            const state = dayState(day)
            return (
              <li
                key={day.local_date}
                className={`week-day ${state}`}
                aria-label={t(`week.${state}` as StringKey, { day: t(`week.day${index}` as StringKey) })}
              >
                <span aria-hidden="true">{t(`week.letter${index}` as StringKey)}</span>
              </li>
            )
          })}
        </ol>
      )}
    </div>
  )
}
