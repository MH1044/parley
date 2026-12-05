// The path (module 15, Scope 9; Top 25 #6 of the test report): a Next card above Continue,
// "Next: {skill} · lesson {n} of about {m}"; unit headings with their level; the skill Continue
// leads to marked "You are here" and scrolled into view; a mastered skill with the Mastered badge;
// a unit whose every skill is locked collapsed until opened.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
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

function skill(id: string, title: string, state: string) {
  return { id, title, can_do: '', cefr: 'A1', state, mastery: 0, tested_out: false }
}

const PATH = {
  lang: 'fr',
  units: [
    {
      id: 'fr.a1.u01',
      n: 1,
      title: 'Hello',
      cefr: 'A1',
      skills: [skill('fr.a1.u01.s01', 'Greetings', 'mastered'), skill('fr.a1.u01.s02', 'Clothes', 'learning')],
      story: null,
    },
    {
      id: 'fr.a2.u01',
      n: 2,
      title: 'Yesterday',
      cefr: 'A2',
      skills: [skill('fr.a2.u01.s01', 'What I did', 'locked'), skill('fr.a2.u01.s02', 'Went and came', 'locked')],
      story: null,
    },
  ],
  next_skill_id: 'fr.a1.u01.s02',
  next: {
    skill_id: 'fr.a1.u01.s02',
    skill_title: 'Clothes',
    unit_n: 1,
    lesson_n: 2,
    lessons_about: 4,
    first_lesson: false,
    minutes: 2,
  },
  due: 0,
  streak: 3,
  freezes: 0,
  today_xp: 5,
  goal_xp: 20,
}

const scrolled = vi.fn()

beforeEach(() => {
  fake.answers.clear()
  scrolled.mockClear()
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('path_get', () => PATH)
  Element.prototype.scrollIntoView = scrolled
})

afterEach(cleanup)

function renderPath() {
  render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
}

describe('The path', () => {
  it('shows the Next card above Continue', async () => {
    renderPath()
    const card = await screen.findByRole('region', { name: 'Next' })
    expect(within(card).getByText('Next: Clothes · lesson 2 of about 4')).toBeInTheDocument()
    expect(within(card).getByRole('button', { name: 'Continue' })).toBeInTheDocument()
  })

  it('labels each unit with its level', async () => {
    renderPath()
    expect(await screen.findByRole('heading', { level: 2, name: 'Unit 1: Hello · A1' })).toBeInTheDocument()
    expect(screen.getByRole('heading', { level: 2, name: 'Unit 2: Yesterday · A2' })).toBeInTheDocument()
  })

  it('marks the current skill and scrolls it into view once', async () => {
    renderPath()
    const here = await screen.findByText('You are here')
    expect(here.closest('li')).toHaveTextContent('Clothes')
    // The scroll is an effect after the render that shows the mark; a slow machine runs it later.
    await waitFor(() => expect(scrolled).toHaveBeenCalledTimes(1))
    expect(scrolled.mock.contexts[0]).toBe(here.closest('li'))
  })

  it('shows the Mastered badge in place of the state word', async () => {
    renderPath()
    const greetings = (await screen.findByRole('button', { name: 'Greetings' })).closest('li') as HTMLElement
    expect(within(greetings).getByText('Mastered')).toBeInTheDocument()
  })

  it('collapses a unit whose every skill is locked, until it is opened', async () => {
    renderPath()
    await screen.findByText('2 locked skills')
    expect(screen.queryByRole('button', { name: 'What I did' })).toBeNull()
    const show = screen.getByRole('button', { name: 'Show the skills' })
    expect(show).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(show)
    expect(screen.getByRole('button', { name: 'What I did' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Hide the skills' })).toHaveAttribute('aria-expanded', 'true')
  })
})
