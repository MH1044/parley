// The streak on the path and at the lesson end (Top 25 #17 of the test report): "🔥 3 days" (the
// flame hidden from screen readers, which hear "Streak: 3 days"), this week's row of dots, each day
// named, and "Freeze earned – a missed day won't break your streak." when a lesson earned one.

import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'

import StreakBadge from '../../components/StreakBadge'
import Summary from '../../screens/Lesson/Summary'

afterEach(cleanup)

const WEEK = [
  { local_date: '2026-11-30', active: true, frozen: false, future: false },
  { local_date: '2026-12-01', active: false, frozen: true, future: false },
  { local_date: '2026-12-02', active: true, frozen: false, future: false },
  { local_date: '2026-12-03', active: false, frozen: false, future: false },
  { local_date: '2026-12-04', active: false, frozen: false, future: true },
  { local_date: '2026-12-05', active: false, frozen: false, future: true },
  { local_date: '2026-12-06', active: false, frozen: false, future: true },
]

describe('The streak', () => {
  it('reads "🔥 3 days", and "1 day" for one', () => {
    const { container } = render(<StreakBadge streak={3} />)
    expect(container.querySelector('.streak-days')?.textContent).toBe('Streak: 🔥 3 days')
    cleanup()
    const one = render(<StreakBadge streak={1} />)
    expect(one.container.querySelector('.streak-days')?.textContent).toBe('Streak: 🔥 1 day')
  })

  it("shows this week's days, each named", () => {
    render(<StreakBadge streak={3} week={WEEK} />)
    const week = screen.getByRole('list', { name: 'This week' })
    const days = within(week).getAllByRole('listitem')
    expect(days).toHaveLength(7)
    expect(days.map((day) => day.getAttribute('aria-label'))).toEqual([
      'Monday: practised',
      'Tuesday: kept by a freeze',
      'Wednesday: practised',
      'Thursday: not practised',
      'Friday: to come',
      'Saturday: to come',
      'Sunday: to come',
    ])
  })

  it('says when a lesson earned a freeze', () => {
    const summary = {
      xp: 17,
      correct: 2,
      checked: 2,
      unchecked: 0,
      total: 2,
      streak: 7,
      freezes: 1,
      record_week: false,
      message: null,
      daily_xp: 17,
      goal_xp: 20,
      freeze_earned: true,
    }
    render(<Summary summary={summary as never} onContinue={() => {}} />)
    expect(screen.getByText("Freeze earned – a missed day won't break your streak.")).toBeInTheDocument()
  })

  it('shows the perfect bonus of a lesson with no wrong answer', () => {
    const summary = {
      xp: 27,
      correct: 12,
      checked: 12,
      unchecked: 0,
      total: 12,
      streak: 2,
      freezes: 0,
      record_week: false,
      message: null,
      daily_xp: 27,
      goal_xp: 20,
      perfect_bonus: 5,
    }
    render(<Summary summary={summary as never} onContinue={() => {}} />)
    expect(screen.getByText('+5 perfect bonus')).toBeInTheDocument()
    cleanup()
    render(<Summary summary={{ ...summary, perfect_bonus: 0 } as never} onContinue={() => {}} />)
    expect(screen.queryByText('+5 perfect bonus')).toBeNull()
  })
})
