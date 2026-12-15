// Module 17 UI acceptance tests 6 and 13 (docs/modules/17-variety-and-recall.md, Scope 4): Fill
// the gap shows what the whole sentence means, not the missing word, with Show the first letter on
// request; a fresh lesson's gap, which has no sentence English, offers the word's meaning as its
// first hint and the first letter as its second. Either marks the answer as helped by a hint.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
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

const GAP = {
  id: 'e1',
  item_id: 'fr.a1.u03.s01#l:viande',
  facet: 'productive',
  origin: 'template',
  type: 'fill_gap',
  sentence: 'Je mange de la ___.',
  answer: 'viande',
  full_sentence: 'Je mange de la viande.',
  hint_en: 'meat',
}

const RIGHT = { verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 2 }

function started(exercise: object) {
  return {
    session_id: 's-g',
    kind: 'lesson',
    skill_id: 'fr.a1.u03.s01',
    origin: 'template',
    exercises: [exercise],
    attributions: [],
    notice: null,
  }
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('exercise_submit', () => RIGHT)
})

afterEach(cleanup)

async function answer(text: string) {
  const box = await screen.findByRole('textbox')
  fireEvent.change(box, { target: { value: text } })
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(calls('exercise_submit')).toHaveLength(1))
}

describe('Fill the gap with the sentence in English', () => {
  const ex = { ...GAP, sentence_en: 'I eat meat.' }

  it('shows the whole sentence in English and not the word alone', async () => {
    render(<Lesson started={started(ex) as never} lang="fr" onExit={() => {}} />)
    expect(await screen.findByText('In English: I eat meat.')).toBeInTheDocument()
    expect(screen.queryByText('meat')).toBeNull()
    expect(screen.queryByRole('button', { name: 'Show a hint' })).toBeNull()
  })

  it('Show the first letter shows it, disables the button and marks a hint', async () => {
    render(<Lesson started={started(ex) as never} lang="fr" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Show the first letter' }))
    expect(screen.getByText('Starts with v')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Show the first letter' })).toBeDisabled()
    await answer('viande')
    expect(calls('exercise_submit')[0].args.used_hint).toBe(true)
  })

  it('an answer without the letter carries no hint', async () => {
    render(<Lesson started={started(ex) as never} lang="fr" onExit={() => {}} />)
    await answer('viande')
    expect(calls('exercise_submit')[0].args.used_hint).toBe(false)
  })
})

describe('Fill the gap of a fresh lesson, with no sentence English', () => {
  it('offers the word first, then the first letter, and marks a hint', async () => {
    render(<Lesson started={started(GAP) as never} lang="fr" onExit={() => {}} />)
    await screen.findByText('Je mange de la ___.')
    expect(screen.queryByText(/In English/)).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Show a hint' }))
    expect(screen.getByText('meat')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Show the first letter' }))
    expect(screen.getByText('Starts with v')).toBeInTheDocument()
    await answer('viande')
    expect(calls('exercise_submit')[0].args.used_hint).toBe(true)
  })

  it('the meaning alone also marks a hint', async () => {
    render(<Lesson started={started(GAP) as never} lang="fr" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Show a hint' }))
    await answer('viande')
    expect(calls('exercise_submit')[0].args.used_hint).toBe(true)
  })
})
