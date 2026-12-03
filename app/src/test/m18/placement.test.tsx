// Module 18 UI acceptance tests 10 and 11 (docs/modules/18-placement-rework.md): "Question 4 of
// 15" with a progress bar; a fill the gap question with its sentence's English and a match the
// pairs question; the result with the score and the choice of start, which calls
// placement_choose; a Unit 1 start offers Go to my path alone. The screen is rendered alone; the
// Tauri bridge answers from a table of the spec's result shapes.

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

import Placement from '../../screens/Onboarding/Placement'

const SESSION = 'p-0000000000000018'

function question(n: number, exercise: object, sentence_en: string | null = null) {
  return { session_id: SESSION, n, total: 15, skill_id: 'fr.a1.u03.s01', exercise, sentence_en }
}

const TO_EN = { id: 'p4', item_id: 'fr.a1.u03.s01#l:pain', facet: 'receptive', origin: 'template', type: 'translate_to_en', prompt_target: 'le pain', accepted: ['bread', 'the bread'] }
const GAP = {
  id: 'p2',
  item_id: 'fr.a1.u03.s01#l:viande',
  facet: 'productive',
  origin: 'template',
  type: 'fill_gap',
  sentence: 'Je mange de la ___.',
  answer: 'viande',
  full_sentence: 'Je mange de la viande.',
  hint_en: 'meat',
}
const PAIRS = {
  id: 'p8',
  item_id: 'fr.a1.u03.s01#l:pain',
  facet: 'receptive',
  origin: 'template',
  type: 'match_pairs',
  pairs: [
    ['le pain', 'bread'],
    ['la viande', 'meat'],
    ['le lait', 'milk'],
    ['le café', 'coffee'],
  ],
  english_order: [2, 0, 3, 1],
}

function outcome(startUnit: number) {
  return {
    estimate: 20,
    label: 'around A1',
    tested_out: startUnit > 1 ? 8 : 0,
    right: 7,
    asked: 15,
    start_skill_id: 'fr.a1.u03.s01',
    start_unit: startUnit,
    start_unit_title: startUnit > 1 ? 'Food and drink' : 'Hello',
  }
}

function callsOf(command: string) {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('the placement test (acceptance tests 10 and 11)', () => {
  it('says "Question 4 of 15" with a progress bar', () => {
    render(<Placement first={question(4, TO_EN) as never} lang="fr" language="French" onDone={() => {}} />)
    expect(screen.getByText('Question 4 of 15')).toBeInTheDocument()
    const bar = screen.getByRole('progressbar', { name: 'Placement progress' })
    expect(bar).toHaveAttribute('aria-valuenow', '4')
    expect(bar).toHaveAttribute('aria-valuemax', '15')
    expect(screen.getByRole('textbox', { name: 'Your answer' })).toHaveFocus()
  })

  it('shows a gap with its sentence\'s English and sends the typed word', async () => {
    fake.answers.set('placement_answer', () => ({ next: null, result: outcome(3) }))
    render(<Placement first={question(2, GAP, 'I eat meat.') as never} lang="fr" language="French" onDone={() => {}} />)
    expect(screen.getByText('Je mange de la ___.')).toBeInTheDocument()
    expect(screen.getByText('In English: I eat meat.')).toBeInTheDocument()
    fireEvent.change(screen.getByRole('textbox', { name: 'Your answer' }), { target: { value: 'viande' } })
    fireEvent.click(screen.getByRole('button', { name: 'Next' }))
    await waitFor(() => expect(callsOf('placement_answer')).toEqual([{ session_id: SESSION, answer: { text: 'viande' } }]))
  })

  it('matches the pairs with the keys and sends them', async () => {
    fake.answers.set('placement_answer', () => ({ next: null, result: outcome(3) }))
    render(<Placement first={question(8, PAIRS) as never} lang="fr" language="French" onDone={() => {}} />)
    expect(screen.getByRole('button', { name: 'Next' })).toBeDisabled()
    // Meanings rows top to bottom: milk (A), bread (B), coffee (C), meat (D).
    for (const [word, letter] of [['1', 'b'], ['2', 'd'], ['3', 'a'], ['4', 'c']]) {
      fireEvent.keyDown(window, { key: word })
      fireEvent.keyDown(window, { key: letter })
    }
    const next = screen.getByRole('button', { name: 'Next' })
    expect(next).toBeEnabled()
    fireEvent.click(next)
    await waitFor(() =>
      expect(callsOf('placement_answer')).toEqual([
        { session_id: SESSION, answer: { pairs: [[0, 0], [1, 1], [2, 2], [3, 3]] } },
      ]),
    )
  })

  it('gives the score and lets the learner start at the unit or at Unit 1', async () => {
    fake.answers.set('placement_answer', () => ({ next: null, result: outcome(3) }))
    fake.answers.set('placement_choose', () => ({ lang: 'fr', placement_done: true }))
    const onDone = vi.fn()
    render(<Placement first={question(15, TO_EN) as never} lang="fr" language="French" onDone={onDone} />)
    fireEvent.click(screen.getByRole('button', { name: "I don't know" }))
    expect(
      await screen.findByText("You got 7 of 15. You're around A1. You'll start at Unit 3: Food and drink."),
    ).toBeInTheDocument()
    const startHere = screen.getByRole('button', { name: 'Start at Unit 3' })
    expect(startHere).toHaveFocus()
    fireEvent.click(screen.getByRole('button', { name: 'Start at Unit 1' }))
    await waitFor(() => expect(onDone).toHaveBeenCalled())
    expect(callsOf('placement_choose')).toEqual([{ session_id: SESSION, from_unit_one: true }])
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('offers Go to my path alone when the start is Unit 1', async () => {
    fake.answers.set('placement_answer', () => ({ next: null, result: outcome(1) }))
    fake.answers.set('placement_choose', () => ({ lang: 'fr', placement_done: true }))
    const onDone = vi.fn()
    render(<Placement first={question(15, TO_EN) as never} lang="fr" language="French" onDone={onDone} />)
    fireEvent.click(screen.getByRole('button', { name: "I don't know" }))
    const go = await screen.findByRole('button', { name: 'Go to my path' })
    expect(screen.queryByRole('button', { name: 'Start at Unit 1' })).toBeNull()
    fireEvent.click(go)
    await waitFor(() => expect(onDone).toHaveBeenCalled())
    expect(callsOf('placement_choose')).toEqual([{ session_id: SESSION, from_unit_one: false }])
  })
})

describe('a tested-out skill on the path (Scope 7)', () => {
  it('says Tested out, not Mastered', async () => {
    const { default: Path } = await import('../../screens/Path/Path')
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => ({
      lang: 'fr',
      units: [
        {
          id: 'fr.a1.u01',
          n: 1,
          title: 'Hello',
          cefr: 'A1',
          skills: [
            { id: 'fr.a1.u01.s01', title: 'Greetings', can_do: 'I can say hello.', cefr: 'A1', state: 'mastered', mastery: 0.9, tested_out: true },
            { id: 'fr.a1.u01.s02', title: 'Names', can_do: 'I can say my name.', cefr: 'A1', state: 'mastered', mastery: 0.9, tested_out: false },
          ],
          story: null,
        },
      ],
      next_skill_id: null,
      due: 0,
      streak: 0,
      freezes: 0,
      today_xp: 0,
      goal_xp: 20,
    }))
    render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    const greetings = (await screen.findByRole('button', { name: 'Greetings' })).closest('li') as HTMLElement
    expect(greetings).toHaveTextContent('Tested out')
    expect(greetings).not.toHaveTextContent('Mastered')
    const names = screen.getByRole('button', { name: 'Names' }).closest('li') as HTMLElement
    expect(names).toHaveTextContent('Mastered')
  })
})
