// Continue does not skip a finished unit's story (docs/modules/19-offline-stories-and-characters.md,
// Design notes): with `story_next` on the path, Continue opens the written story before the next
// lesson; a lesson that completes a unit with a written story offers Read the story as its main
// button. The screens are rendered alone; the Tauri bridge answers from a table of result shapes.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { LessonSummary } from '../../api/commands'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const given = args ?? {}
    fake.calls.push({ command, args: given })
    const answer = fake.answers.get(command)
    if (!answer) {
      return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    }
    return answer(given)
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Path from '../../screens/Path/Path'
import Summary from '../../screens/Lesson/Summary'

const STORY = { session_id: 's-1', kind: 'story', skill_id: 'fr.a1.u04', origin: 'template', exercises: [], attributions: [], notice: null }

function callsOf(command: string) {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('Continue and a finished unit\'s story', () => {
  it('opens the written story before the next lesson', async () => {
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => ({
      lang: 'fr',
      units: [],
      next_skill_id: 'fr.a1.u05.s01',
      next: { skill_id: 'fr.a1.u05.s01', skill_title: 'Clothes', unit_n: 5, lesson_n: 1, lessons_about: 4, first_lesson: true, minutes: 2 },
      story_next: { skill_id: 'fr.a1.u04.s04', unit_n: 4, unit_title: 'Around town' },
      due: 0,
      streak: 1,
      freezes: 0,
      today_xp: 0,
      goal_xp: 20,
    }))
    fake.answers.set('lesson_start', () => STORY)
    const onStart = vi.fn()
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    await waitFor(() => expect(onStart).toHaveBeenCalledWith(STORY))
    expect(callsOf('lesson_start')).toEqual([{ skill_id: 'fr.a1.u04.s04', mode: 'written_story' }])
    expect(callsOf('skill_get')).toEqual([])
  })
})

describe('the unit-complete moment', () => {
  const summary: LessonSummary = {
    xp: 27,
    correct: 12,
    checked: 12,
    unchecked: 0,
    total: 12,
    streak: 2,
    freezes: 0,
    record_week: false,
    message: null,
    daily_xp: 54,
    goal_xp: 20,
    goal_reached_now: false,
    unit_complete: { n: 4, title: 'Around town', story_skill_id: 'fr.a1.u04.s04', written_story: true },
  }

  it('offers Read the story as the main button', () => {
    const onReadStory = vi.fn()
    render(<Summary summary={summary} onContinue={() => {}} onReadStory={onReadStory} />)
    const read = screen.getByRole('button', { name: 'Read the story' })
    expect(read).toHaveFocus()
    fireEvent.click(read)
    expect(onReadStory).toHaveBeenCalledWith('fr.a1.u04.s04')
    expect(screen.getByRole('button', { name: 'Continue' })).toBeInTheDocument()
  })

  it('offers nothing to read for a unit without a written story', () => {
    render(
      <Summary
        summary={{ ...summary, unit_complete: { ...summary.unit_complete!, written_story: false } }}
        onContinue={() => {}}
        onReadStory={() => {}}
      />,
    )
    expect(screen.queryByRole('button', { name: 'Read the story' })).toBeNull()
    expect(screen.getByRole('button', { name: 'Continue' })).toHaveFocus()
  })
})
