// I was right asks "Accept this answer from now on?" (added after testing, 2026-12-03, Top 25
// #11 of the test report): Yes, from now on calls exercise_i_was_right, which remembers the
// answer; Just this time calls exercise_right_this_once, which counts it as right now only.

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

const TRANSLATE_EN = {
  id: 'e1',
  item_id: 'fr.a1.u01.s01#e:3',
  facet: 'receptive',
  origin: 'template',
  type: 'translate_to_en',
  prompt_target: 'Ça va bien, merci.',
  accepted: ['I am fine, thank you.'],
}

const STARTED = {
  session_id: 's-a',
  kind: 'lesson',
  skill_id: 'fr.a1.u01.s01',
  origin: 'template',
  exercises: [TRANSLATE_EN],
  attributions: [],
  notice: null,
}

const UNCHECKED = { verdict: 'unchecked', tags: [], message: null, corrected: null, words: [], rating: null }
const RIGHT = { verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 3 }

const calls = (command: string) => fake.calls.filter((c) => c.command === command).map((c) => c.args)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('exercise_submit', () => UNCHECKED)
  fake.answers.set('exercise_i_was_right', () => RIGHT)
  fake.answers.set('exercise_right_this_once', () => RIGHT)
})

afterEach(cleanup)

async function notChecked() {
  render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
  fireEvent.change(await screen.findByRole('textbox'), { target: { value: 'Pretty good, thanks.' } })
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  const result = await screen.findByRole('region', { name: 'Result' })
  fireEvent.click(within(result).getByRole('button', { name: 'I was right' }))
  return result
}

describe('I was right', () => {
  it('asks whether to accept the answer from now on, and Yes remembers it', async () => {
    const result = await notChecked()
    expect(within(result).getByText('Accept this answer from now on?')).toBeInTheDocument()
    expect(within(result).queryByRole('button', { name: 'I was right' })).toBeNull()
    expect(calls('exercise_i_was_right')).toEqual([])
    const yes = within(result).getByRole('button', { name: 'Yes, from now on' })
    expect(yes).toHaveFocus()
    fireEvent.click(yes)
    await waitFor(() => expect(calls('exercise_i_was_right')).toEqual([{ session_id: 's-a', exercise_id: 'e1' }]))
    expect(calls('exercise_right_this_once')).toEqual([])
    await within(result).findByText('Correct')
  })

  it('Just this time counts it as right without remembering it', async () => {
    const result = await notChecked()
    fireEvent.click(within(result).getByRole('button', { name: 'Just this time' }))
    await waitFor(() =>
      expect(calls('exercise_right_this_once')).toEqual([{ session_id: 's-a', exercise_id: 'e1' }]),
    )
    expect(calls('exercise_i_was_right')).toEqual([])
  })
})
