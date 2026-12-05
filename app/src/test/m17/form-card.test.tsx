// A new verb's form card (added after testing, 2026-12-03, Top 25 #8 of the test report): the
// card shows above the verb's first exercise of the lesson, "Pouvoir – to be able to: je peux, tu
// peux, nous pouvons.", and not above its later exercises or any other.

import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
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

import Lesson from '../../screens/Lesson/Lesson'

const POUVOIR = 'fr.a1.u04.s03#l:pouvoir'

function pick(id: string, itemId: string, prompt: string) {
  return {
    id,
    item_id: itemId,
    facet: 'receptive',
    origin: 'template',
    type: 'pick_meaning',
    prompt_target: prompt,
    options: ['to be able to', 'bread', 'water', 'coffee'],
    answer_index: 0,
  }
}

const STARTED = {
  session_id: 's-f',
  kind: 'lesson',
  skill_id: 'fr.a1.u04.s03',
  origin: 'template',
  exercises: [pick('e1', 'fr.a1.u04.s03#l:pain', 'le pain'), pick('e2', POUVOIR, 'pouvoir'), pick('e3', POUVOIR, 'pouvoir')],
  attributions: [],
  notice: null,
  form_cards: [{ item_id: POUVOIR, lemma: 'pouvoir', meaning: 'to be able to', forms: ['je peux', 'tu peux', 'nous pouvons'] }],
}

beforeEach(() => {
  fake.answers.clear()
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('exercise_submit', () => ({ verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 3 }))
})

afterEach(cleanup)

async function answerAndContinue(option: string) {
  fireEvent.click(await screen.findByRole('radio', { name: option }))
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
}

describe('A new verb', () => {
  it('shows its forms above its first exercise only', async () => {
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    await screen.findByText('Exercise 1 of 3')
    expect(screen.queryByRole('complementary', { name: 'A new verb' })).toBeNull()
    await answerAndContinue('bread')
    await screen.findByText('Exercise 2 of 3')
    const card = screen.getByRole('complementary', { name: 'A new verb' })
    expect(within(card).getByText('Pouvoir – to be able to: je peux, tu peux, nous pouvons.')).toBeInTheDocument()
    await answerAndContinue('to be able to')
    await screen.findByText('Exercise 3 of 3')
    expect(screen.queryByRole('complementary', { name: 'A new verb' })).toBeNull()
  })
})
