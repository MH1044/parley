import { reducedMotion } from '../motion'
import { t } from '../strings'

interface Props {
  /** Today's XP, however far past the goal. */
  xp: number
  goal: number
}

/** The ring's radius and circumference, in the SVG's own units. */
const RADIUS = 16
const CIRCUMFERENCE = 2 * Math.PI * RADIUS

/**
 * Today's goal (module 15): a ring that fills with today's XP and stops full at the goal, with
 * "12 of 20 XP today", then "20 of 20 · goal reached" however far past the goal the day goes. XP
 * beyond the goal still counts in the day, the stats and the weekly record; the ring only stops.
 * It fills to its value when it appears and pulses once when full (module 20), unless the system
 * asks for reduced motion.
 */
export default function GoalRing({ xp, goal }: Props) {
  const reached = goal > 0 && xp >= goal
  const shown = Math.min(xp, goal)
  const share = goal > 0 ? shown / goal : 0
  return (
    <div
      className={`goal-ring${reached ? ' reached' : ''}${reducedMotion() ? '' : ' animate'}`}
      role="progressbar"
      aria-label={t('goal.name')}
      aria-valuemin={0}
      aria-valuemax={goal}
      aria-valuenow={shown}
    >
      <svg viewBox="0 0 40 40" width="40" height="40" aria-hidden="true">
        <circle className="goal-ring-track" cx="20" cy="20" r={RADIUS} />
        <circle
          className="goal-ring-fill"
          cx="20"
          cy="20"
          r={RADIUS}
          strokeDasharray={CIRCUMFERENCE}
          strokeDashoffset={CIRCUMFERENCE * (1 - share)}
          transform="rotate(-90 20 20)"
        />
      </svg>
      <span className="goal-ring-text">
        {reached ? t('goal.reached', { goal }) : t('path.today', { xp, goal })}
      </span>
    </div>
  )
}
