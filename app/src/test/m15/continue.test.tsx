// Module 15 UI acceptance test 3 (docs/modules/15-lesson-flow.md, Scope 1): Continue on the path
// opens the skill's page before the skill's first lesson, with "Start lesson (about 2 min)", and
// starts later lessons at once. The path is rendered alone; the Tauri bridge answers from a table
// of the spec's result shapes, and every element is found by its role and visible text.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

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

const GREETINGS = 'es.a1.u01.s01'

function nextUp(firstLesson: boolean) {
  return {
    skill_id: GREETINGS,
    skill_title: 'Greetings',
    unit_n: 1,
    lesson_n: firstLesson ? 1 : 2,
    lessons_about: 4,
    first_lesson: firstLesson,
    minutes: 2,
  }
}

function pathView(firstLesson: boolean) {
  return {
    lang: 'es',
    units: [
      {
        id: 'es.a1.u01',
        n: 1,
        title: 'Hello',
        cefr: 'A1',
        skills: [
          {
            id: GREETINGS,
            title: 'Greetings',
            can_do: 'I can say hello and goodbye and ask how someone is.',
            cefr: 'A1',
            state: firstLesson ? 'available' : 'learning',
            mastery: 0,
            tested_out: false,
          },
        ],
        story: null,
      },
    ],
    next_skill_id: GREETINGS,
    next: nextUp(firstLesson),
    due: 0,
    streak: 0,
    freezes: 0,
    today_xp: 0,
    goal_xp: 20,
  }
}

const DETAIL = {
  id: GREETINGS,
  title: 'Greetings',
  can_do: 'I can say hello and goodbye and ask how someone is.',
  cefr: 'A1',
  grammar_note: 'Use tú with friends and usted with strangers.',
  unit_title: 'Hello',
  state: 'available',
  mastery: 0,
  words: [
    { target: 'hola', en: 'hello' },
    { target: 'adiós', en: 'goodbye' },
  ],
  opened_by: null,
  lesson_n: 1,
  lessons_about: 4,
  minutes: 2,
}

const STARTED = {
  session_id: 's1',
  kind: 'lesson',
  skill_id: GREETINGS,
  origin: 'template',
  exercises: [{ id: 'e1' }],
  attributions: [],
  notice: null,
  ai_error: null,
  story: null,
}

function callsOf(command: string) {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

function answerWith(firstLesson: boolean) {
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('path_get', () => pathView(firstLesson))
  fake.answers.set('skill_get', () => DETAIL)
  fake.answers.set('lesson_start', () => STARTED)
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('Continue and the skill page (acceptance test 3)', () => {
  it('opens the skill page before a first lesson, whose button starts it in learn mode', async () => {
    answerWith(true)
    const onStart = vi.fn()
    render(<Path lang="es" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    const start = await screen.findByRole('button', { name: 'Start lesson (about 2 min)' })
    expect(callsOf('skill_get')).toEqual([{ skill_id: GREETINGS }])
    expect(callsOf('lesson_start')).toEqual([])
    expect(screen.getByText('I can say hello and goodbye and ask how someone is.')).toBeInTheDocument()
    expect(screen.getByText('Use tú with friends and usted with strangers.')).toBeInTheDocument()
    expect(screen.getByText('hola')).toBeInTheDocument()
    expect(start).toHaveFocus()
    fireEvent.click(start)
    await waitFor(() => expect(onStart).toHaveBeenCalledWith(STARTED))
    expect(callsOf('lesson_start')).toEqual([{ skill_id: GREETINGS, mode: 'learn' }])
  })

  it('starts a later lesson at once', async () => {
    answerWith(false)
    const onStart = vi.fn()
    render(<Path lang="es" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    await waitFor(() => expect(onStart).toHaveBeenCalledWith(STARTED))
    expect(callsOf('lesson_start')).toEqual([{ skill_id: GREETINGS, mode: 'learn' }])
    expect(callsOf('skill_get')).toEqual([])
  })
})

// Next lesson at a lesson end (module 15, Scope 4): the path takes its Continue step as soon as it
// has loaded, once, with the same rule (the skill page first for a first lesson).
describe('Next lesson at a lesson end (acceptance test 14)', () => {
  it('starts a later lesson as soon as the path is there', async () => {
    answerWith(false)
    const onStart = vi.fn()
    const onContinued = vi.fn()
    render(
      <Path
        lang="es"
        continueAtOnce
        onContinued={onContinued}
        onStart={onStart}
        onNothingToReview={() => {}}
        onStats={() => {}}
        onSettings={() => {}}
      />,
    )
    await waitFor(() => expect(onStart).toHaveBeenCalledWith(STARTED))
    expect(onContinued).toHaveBeenCalledTimes(1)
    expect(callsOf('lesson_start')).toEqual([{ skill_id: GREETINGS, mode: 'learn' }])
  })

  it('opens the skill page before a first lesson', async () => {
    answerWith(true)
    render(
      <Path
        lang="es"
        continueAtOnce
        onContinued={() => {}}
        onStart={() => {}}
        onNothingToReview={() => {}}
        onStats={() => {}}
        onSettings={() => {}}
      />,
    )
    expect(await screen.findByRole('button', { name: 'Start lesson (about 2 min)' })).toBeInTheDocument()
    expect(callsOf('lesson_start')).toEqual([])
  })
})
