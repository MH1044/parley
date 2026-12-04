// Kind empty answers (added after testing, 2026-12-03): Check or Enter on an empty box shows the
// answer's first letter ("Starts with G") and sends nothing; the answer then counts as helped by
// a hint. **I don't know** marks the exercise wrong, shows the answer and brings the card back
// soon (exercise_dont_know); a speaking exercise keeps Can't speak now instead.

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
import { firstLetter } from '../../screens/Lesson/draft'

const TRANSLATE_EN = {
  id: 'e1',
  item_id: 'es.a1.u01.s01#e:2',
  facet: 'receptive',
  origin: 'template',
  type: 'translate_to_en',
  prompt_target: 'Buenos días.',
  accepted: ['Good morning.'],
}

const SPEAK = {
  id: 'e2',
  item_id: 'es.a1.u01.s01#e:3',
  facet: 'productive',
  origin: 'template',
  type: 'speak',
  text: 'Buenos días.',
  prompt_en: 'Good morning.',
}

const WRONG = {
  verdict: 'wrong',
  tags: [],
  message: null,
  corrected: 'Good morning.',
  words: [],
  rating: 1,
}

function started(exercises: object[]) {
  return {
    session_id: 's-d',
    kind: 'lesson',
    skill_id: 'es.a1.u01.s01',
    origin: 'template',
    exercises,
    attributions: [],
    notice: null,
  }
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({
    answer_input: 'typing',
    audio: { autoplay: false },
    speaking: { enabled: true },
  }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('speaking_status', () => ({ microphone: true, speak_off_until: null }))
})

afterEach(cleanup)

describe('An empty answer', () => {
  it('Enter on an empty box shows the first letter, and the answer then carries the hint', async () => {
    fake.answers.set('exercise_submit', () => ({ ...WRONG, verdict: 'correct', corrected: null, rating: 2 }))
    render(<Lesson started={started([TRANSLATE_EN]) as never} lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox')
    fireEvent.keyDown(box, { key: 'Enter' })
    expect(
      await screen.findByText("Starts with G. Answer what you remember, or choose I don't know."),
    ).toBeInTheDocument()
    expect(calls('exercise_submit')).toHaveLength(0)
    fireEvent.change(box, { target: { value: 'Good morning' } })
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(calls('exercise_submit')).toHaveLength(1))
    expect(calls('exercise_submit')[0].args.used_hint).toBe(true)
  })

  it('an answer typed without the letter carries no hint', async () => {
    fake.answers.set('exercise_submit', () => ({ ...WRONG, verdict: 'correct', corrected: null, rating: 3 }))
    render(<Lesson started={started([TRANSLATE_EN]) as never} lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox')
    fireEvent.change(box, { target: { value: 'Good morning' } })
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(calls('exercise_submit')).toHaveLength(1))
    expect(calls('exercise_submit')[0].args.used_hint).toBe(false)
  })

  it("I don't know shows the answer and sends exercise_dont_know", async () => {
    fake.answers.set('exercise_dont_know', () => WRONG)
    render(<Lesson started={started([TRANSLATE_EN]) as never} lang="es" onExit={() => {}} />)
    await screen.findByRole('textbox')
    fireEvent.click(screen.getByRole('button', { name: "I don't know" }))
    const sheet = await screen.findByRole('region', { name: 'Result' })
    expect(within(sheet).getByText(/Good morning\./)).toBeInTheDocument()
    expect(calls('exercise_dont_know').map((c) => c.args.exercise_id)).toEqual(['e1'])
    expect(calls('exercise_dont_know')[0].args.session_id).toBe('s-d')
    expect(calls('exercise_submit')).toHaveLength(0)
    expect(screen.queryByRole('button', { name: "I don't know" })).toBeNull()
    expect(screen.getByRole('button', { name: 'Continue' })).toBeInTheDocument()
  })

  it("a speaking exercise has no I don't know", async () => {
    render(<Lesson started={started([SPEAK]) as never} lang="es" onExit={() => {}} />)
    expect(await screen.findByText('Exercise 1 of 1')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: "I don't know" })).toBeNull()
  })
})

describe('firstLetter', () => {
  it('skips an opening ¿ and takes the gap word of a fill-the-gap', () => {
    expect(firstLetter({ ...TRANSLATE_EN, type: 'listen_type', text: '¿Dónde está?', accepted: [] } as never)).toBe('D')
    expect(
      firstLetter({
        ...TRANSLATE_EN,
        type: 'fill_gap',
        sentence: 'Je mange de la ___.',
        answer: 'viande',
        full_sentence: 'Je mange de la viande.',
        hint_en: 'meat',
      } as never),
    ).toBe('v')
    expect(firstLetter({ ...SPEAK } as never)).toBeNull()
  })
})
