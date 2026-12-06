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

describe('skill mastered and unit complete (acceptance test 11)', () => {
  const mastered = {
    id: 'fr.a1.u04.s03',
    title: 'Asking the way',
    can_now: 'You can now ask for directions and understand them.',
    state_before: 'practised' as const,
    state_after: 'mastered' as const,
    mastered_now: true,
  }

  it('marks a skill the lesson mastered, with its badge and can-do line', () => {
    render(<Summary summary={summary({ skill: mastered })} onContinue={() => {}} />)
    expect(screen.getByText('Skill mastered: Asking the way.')).toBeInTheDocument()
    expect(screen.getByText('You can now ask for directions and understand them.')).toBeInTheDocument()
    expect(screen.getByText('Mastered')).toBeInTheDocument()
  })

  it('says when one more lesson would master the skill (acceptance test 13)', () => {
    const learning = { ...mastered, state_after: 'practised' as const, mastered_now: false }
    const { unmount } = render(
      <Summary summary={summary({ skill: { ...learning, one_more_to_master: true } })} onContinue={() => {}} />,
    )
    expect(screen.getByText('1 more lesson to master Asking the way.')).toBeInTheDocument()
    unmount()
    render(<Summary summary={summary({ skill: { ...learning, one_more_to_master: false } })} onContinue={() => {}} />)
    expect(screen.queryByText(/more lesson to master/)).toBeNull()
  })

  it('says nothing for a skill that was already mastered', () => {
    render(
      <Summary
        summary={summary({ skill: { ...mastered, state_before: 'mastered', mastered_now: false } })}
        onContinue={() => {}}
      />,
    )
    expect(screen.queryByText(/Skill mastered/)).toBeNull()
    expect(screen.queryByText('Mastered')).toBeNull()
  })

  it('marks a completed unit', () => {
    render(
      <Summary
        summary={summary({ unit_complete: { n: 4, title: 'Around town', story_skill_id: 'fr.a1.u04.s04' } })}
        onContinue={() => {}}
      />,
    )
    expect(screen.getByRole('heading', { name: 'Unit 4 complete: Around town' })).toBeInTheDocument()
  })
})
