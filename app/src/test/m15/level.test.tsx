// The level, honestly (Top 25 #19 of the test report): "Level: A1 · 34% of the way to A2" on the
// path, from the share of the current level's skills done (practised, mastered or tested out),
// and in Stats the can-do lines of the skills done under "What you can do".

import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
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

import Path from '../../screens/Path/Path'
import Stats from '../../screens/Stats/Stats'
import { levelOf } from '../../screens/Path/level'

function skill(id: string, state: string, canDo: string, testedOut = false) {
  return { id, title: id, can_do: canDo, cefr: 'A1', state, mastery: 0, tested_out: testedOut }
}

function path(a1: ReturnType<typeof skill>[], a2: ReturnType<typeof skill>[]) {
  return {
    lang: 'fr',
    units: [
      { id: 'u1', n: 1, title: 'Hello', cefr: 'A1', skills: a1.slice(0, 2), story: null },
      { id: 'u2', n: 2, title: 'Day to day', cefr: 'A1', skills: a1.slice(2), story: null },
      { id: 'u3', n: 3, title: 'Yesterday', cefr: 'A2', skills: a2, story: null },
    ],
    next_skill_id: null,
    due: 0,
    streak: 0,
    freezes: 0,
    today_xp: 0,
    goal_xp: 20,
  }
}

const A1 = [
  skill('s1', 'mastered', 'I can say hello.'),
  skill('s2', 'practised', 'I can say my name.'),
  skill('s3', 'learning', 'I can talk about my family.'),
  skill('s4', 'locked', 'I can order a coffee.'),
  skill('s5', 'locked', 'I can tell the time.'),
  skill('s6', 'available', 'I can say what I like.', true),
]
const A2 = [skill('t1', 'locked', 'I can say what I did.'), skill('t2', 'locked', 'I can say where I went.')]

beforeEach(() => {
  fake.answers.clear()
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
})

afterEach(cleanup)

describe('The level', () => {
  it('is the share of the current level done, rounded down', () => {
    // A1: 3 of 6 done (two practised or mastered, one tested out).
    expect(levelOf(path(A1, A2) as never)).toEqual({ level: 'A1', percent: 50, next: 'A2' })
    const allA1 = A1.map((s) => ({ ...s, state: 'practised' }))
    expect(levelOf(path(allA1, A2) as never)).toEqual({ level: 'A2', percent: 0, next: 'B1' })
    const everything = [...allA1, ...A2.map((s) => ({ ...s, state: 'mastered' }))]
    expect(levelOf(path(everything.slice(0, 6), everything.slice(6)) as never)).toEqual({
      level: 'A2',
      percent: 100,
      next: 'B1',
    })
  })

  it('shows on the path', async () => {
    fake.answers.set('path_get', () => path(A1, A2))
    render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    expect(await screen.findByText('Level: A1 · 50% of the way to A2')).toBeInTheDocument()
  })

  it('lists what the learner can do in Stats', async () => {
    fake.answers.set('path_get', () => path(A1, A2))
    fake.answers.set('stats_get', () => ({
      lang: 'fr',
      empty: false,
      streak: 2,
      freezes: 0,
      days: [],
      week_xp: 40,
      record_week_xp: 0,
      words_known: 12,
      vocab_items: 549,
      skills: [],
      cefr_estimate: null,
      recall_rate: null,
      reviews_30: 0,
    }))
    render(<Stats lang="fr" onBack={() => {}} />)
    const heading = await screen.findByRole('heading', { name: 'What you can do' })
    const list = within(heading.closest('section') as HTMLElement).getByRole('list')
    expect(within(list).getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'I can say hello.',
      'I can say my name.',
      'I can say what I like.',
    ])
  })
})
