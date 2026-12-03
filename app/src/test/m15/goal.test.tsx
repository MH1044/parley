// Module 15 UI acceptance tests 9 and 10 (docs/modules/15-lesson-flow.md, Scope 5 and 7): the
// path's goal ring stops full at the goal, and the session that crosses the goal says so once at
// its end, with the days in a row from 2. The components are rendered alone and found by role and
// visible text.

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'
import type { LessonSummary } from '../../api/commands'
import GoalRing from '../../components/GoalRing'
import Summary from '../../screens/Lesson/Summary'

afterEach(cleanup)

function summary(overrides: Partial<LessonSummary>): LessonSummary {
  return {
    xp: 27,
    correct: 12,
    checked: 12,
    unchecked: 0,
    total: 12,
    streak: 1,
    freezes: 0,
    record_week: false,
    message: null,
    daily_xp: 27,
    goal_xp: 20,
    goal_reached_now: false,
    ...overrides,
  }
}

describe('the goal ring (acceptance test 9)', () => {
  it('reads "12 of 20 XP today" at 12', () => {
    render(<GoalRing xp={12} goal={20} />)
    const ring = screen.getByRole('progressbar', { name: "Today's goal" })
    expect(ring).toHaveAttribute('aria-valuenow', '12')
    expect(ring).toHaveAttribute('aria-valuemax', '20')
    expect(screen.getByText('12 of 20 XP today')).toBeInTheDocument()
  })

  for (const xp of [20, 125]) {
    it(`stops at "20 of 20 · goal reached" at ${xp}`, () => {
      render(<GoalRing xp={xp} goal={20} />)
      const ring = screen.getByRole('progressbar', { name: "Today's goal" })
      expect(ring).toHaveAttribute('aria-valuenow', '20')
      expect(screen.getByText('20 of 20 · goal reached')).toBeInTheDocument()
      expect(screen.queryByText(/XP today/)).toBeNull()
    })
  }
})

describe('the goal moment at the lesson end (acceptance test 10)', () => {
  it('says the goal is reached and the days in a row', () => {
    render(<Summary summary={summary({ goal_reached_now: true, streak: 3 })} onContinue={() => {}} />)
    expect(screen.getByText(/Goal reached: 20 of 20 XP\./)).toBeInTheDocument()
    expect(screen.getByText(/3 days in a row\./)).toBeInTheDocument()
  })

  it('leaves out the days in a row on a first day', () => {
    render(<Summary summary={summary({ goal_reached_now: true, streak: 1 })} onContinue={() => {}} />)
    expect(screen.getByText(/Goal reached: 20 of 20 XP\./)).toBeInTheDocument()
    expect(screen.queryByText(/days in a row/)).toBeNull()
  })

  it('says nothing on a session that did not cross the goal', () => {
    render(<Summary summary={summary({ goal_reached_now: false, daily_xp: 300 })} onContinue={() => {}} />)
    expect(screen.queryByText(/Goal reached/)).toBeNull()
  })
})
