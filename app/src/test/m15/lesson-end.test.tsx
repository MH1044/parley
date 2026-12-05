// The lesson end (module 15, Scope 4 and 6): the words the lesson taught and the ones to watch,
// Practise these now (practice_start with the words to watch), Next lesson (focused, so Enter
// starts it) and Back to my path (Esc); a perfect lesson says so; a practice ends with "Practice
// complete".

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    fake.calls.push({ command, args: args ?? {} })
    const answer = fake.answers.get(command)
    if (!answer) return Promise.reject({ code: 'not_found', message: command, action: null })
    return answer(args ?? {})
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Lesson from '../../screens/Lesson/Lesson'

const PICK = {
  id: 'e1',
  item_id: 'fr.a1.u03.s02#l:pain',
  facet: 'receptive',
  origin: 'template',
  type: 'pick_meaning',
  prompt_target: 'le pain',
  options: ['bread', 'milk', 'water', 'coffee'],
  answer_index: 0,
}

const BASE = {
  xp: 12,
  correct: 1,
  checked: 1,
  unchecked: 0,
  total: 1,
  streak: 1,
  freezes: 0,
  record_week: false,
  message: null,
  daily_xp: 12,
  goal_xp: 20,
  goal_reached_now: false,
  skill: null,
  unit_complete: null,
  learned: [
    { item_id: 'fr.a1.u03.s02#l:pain', target: 'le pain', meaning: 'bread' },
    { item_id: 'fr.a1.u03.s02#l:lait', target: 'le lait', meaning: 'milk' },
  ],
  to_watch: [],
  practice_minutes: null,
}

const WATCH = {
  ...BASE,
  correct: 0,
  learned: [],
  to_watch: [{ item_id: 'fr.a1.u03.s02#l:pain', target: 'le pain', meaning: 'bread' }],
  practice_minutes: 1,
}

const PRACTICE = {
  session_id: 's-p',
  kind: 'review',
  skill_id: null,
  origin: 'template',
  exercises: [PICK],
  attributions: [],
  notice: null,
}

function started(kind = 'lesson') {
  return { session_id: 's-1', kind, skill_id: 'fr.a1.u03.s02', origin: 'template', exercises: [PICK], attributions: [], notice: null }
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('exercise_submit', () => ({ verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 3 }))
})

afterEach(cleanup)

async function finish() {
  fireEvent.click(await screen.findByRole('radio', { name: 'bread' }))
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
  await screen.findByRole('button', { name: 'Back to my path' })
}

describe('The lesson end', () => {
  it('lists the words learned, says a perfect lesson is perfect, and focuses Next lesson', async () => {
    fake.answers.set('lesson_finish', () => BASE)
    const onNextLesson = vi.fn()
    render(<Lesson started={started() as never} lang="fr" onExit={() => {}} onNextLesson={onNextLesson} onPractice={() => {}} />)
    await finish()
    expect(screen.getByRole('heading', { name: 'Lesson complete' })).toBeInTheDocument()
    expect(screen.getByText('1 of 1 correct – perfect!')).toBeInTheDocument()
    const learned = screen.getByRole('region', { name: 'Words you learned' })
    expect(within(learned).getByText('le pain: bread')).toBeInTheDocument()
    expect(within(learned).getByText('le lait: milk')).toBeInTheDocument()
    expect(screen.queryByRole('region', { name: 'Words to watch' })).toBeNull()
    const next = screen.getByRole('button', { name: 'Next lesson' })
    expect(next).toHaveFocus()
    fireEvent.click(next)
    expect(onNextLesson).toHaveBeenCalledTimes(1)
    expect(screen.getByRole('button', { name: 'Back to my path' })).toBeInTheDocument()
  })

  it('offers Practise these now for the words to watch, which starts a practice', async () => {
    fake.answers.set('lesson_finish', () => WATCH)
    fake.answers.set('practice_start', () => PRACTICE)
    const onPractice = vi.fn()
    render(<Lesson started={started() as never} lang="fr" onExit={() => {}} onNextLesson={() => {}} onPractice={onPractice} />)
    await finish()
    expect(screen.getByText('0 of 1 correct')).toBeInTheDocument()
    const watch = screen.getByRole('region', { name: 'Words to watch' })
    expect(within(watch).getByText('le pain: bread')).toBeInTheDocument()
    expect(screen.queryByRole('region', { name: 'Words you learned' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Practise these now (about 1 min)' }))
    await waitFor(() => expect(onPractice).toHaveBeenCalledWith(PRACTICE))
    expect(calls('practice_start').map((c) => c.args)).toEqual([{ item_ids: ['fr.a1.u03.s02#l:pain'] }])
  })

  it('Esc goes back to the path', async () => {
    fake.answers.set('lesson_finish', () => BASE)
    const onExit = vi.fn()
    render(<Lesson started={started() as never} lang="fr" onExit={onExit} onNextLesson={() => {}} />)
    await finish()
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(onExit).toHaveBeenCalledTimes(1)
  })

  it('names a review and a practice by their kind', async () => {
    fake.answers.set('lesson_finish', () => BASE)
    render(<Lesson started={started('review') as never} lang="fr" onExit={() => {}} onNextLesson={() => {}} />)
    await finish()
    expect(screen.getByRole('heading', { name: 'Review complete' })).toBeInTheDocument()
    cleanup()
    render(<Lesson started={started('review') as never} practice lang="fr" onExit={() => {}} onNextLesson={() => {}} />)
    await finish()
    expect(screen.getByRole('heading', { name: 'Practice complete' })).toBeInTheDocument()
  })
})
