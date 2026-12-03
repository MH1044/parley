// Module 16 UI acceptance tests 9 and 11 (docs/modules/16-quiet-without-voice-or-ai.md, Scope 6):
// without AI, Explain shows the course's own notes with no AI call and no dialog, and its last line
// opens the AI setup; with a provider whose explanation fails, the notes show under the error. The
// lesson is rendered alone; the Tauri bridge answers from a table of the spec's result shapes.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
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

import Lesson from '../../screens/Lesson/Lesson'

const SESSION = 's-0000000000000016'
const EXPLAIN = 'Explain'
const SET_UP = 'More detailed explanations: set up AI (optional)'
const EXPLAIN_OFFLINE = 'Explanations need a connection or a local model.'

const MEAT = {
  id: 'e1',
  item_id: 'es.a1.u03.s01#l:carne',
  facet: 'receptive',
  origin: 'template',
  type: 'pick_meaning',
  prompt_target: 'la carne',
  options: ['meat', 'bread', 'milk', 'water'],
  answer_index: 0,
}

const STARTED = {
  session_id: SESSION,
  kind: 'lesson',
  skill_id: 'es.a1.u03.s01',
  origin: 'template',
  exercises: [MEAT, { ...MEAT, id: 'e2' }],
  attributions: [],
  notice: null,
  ai_error: null,
  story: null,
}

const WRONG = {
  verdict: 'wrong',
  tags: [],
  message: null,
  corrected: 'meat',
  words: [],
  rating: 1,
}

const NOTES = {
  answer: 'meat',
  word: { target: 'la carne', en: 'meat' },
  skill_title: 'Food and drink',
  grammar_note: 'Nouns are masculine or feminine: el pan, la carne.',
}

const STATUS_UNSET = { provider: 'unset', needs_consent: true, claim_state: null }
const STATUS_LOCAL = { provider: 'local', needs_consent: false, claim_state: null }

function callsOf(command: string) {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

function answerWith(status: object) {
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => status)
  fake.answers.set('exercise_submit', () => WRONG)
  fake.answers.set('explain_notes', () => NOTES)
  fake.answers.set('tts_prefetch', () => null)
}

async function answerWrong(): Promise<HTMLElement> {
  render(<Lesson started={STARTED as never} lang="es" onExit={() => {}} />)
  fireEvent.click(await screen.findByRole('radio', { name: 'bread' }))
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  return await screen.findByRole('region', { name: 'Result' })
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('Explain without AI (acceptance test 9)', () => {
  it('shows the notes with no AI call and no dialog, and its last line opens the AI setup', async () => {
    answerWith(STATUS_UNSET)
    const result = await answerWrong()
    await waitFor(() => expect(callsOf('ai_status')).not.toHaveLength(0))
    fireEvent.click(within(result).getByRole('button', { name: EXPLAIN }))
    expect(await within(result).findByText('A correct answer: meat')).toBeInTheDocument()
    expect(within(result).getByText('la carne: meat')).toBeInTheDocument()
    expect(within(result).getByRole('heading', { name: 'From Food and drink' })).toBeInTheDocument()
    expect(within(result).getByText(NOTES.grammar_note)).toBeInTheDocument()
    expect(callsOf('explain_notes')).toEqual([{ session_id: SESSION, exercise_id: 'e1' }])
    expect(callsOf('explain_answer')).toEqual([])
    expect(screen.queryByRole('dialog')).toBeNull()
    fireEvent.click(within(result).getByRole('button', { name: SET_UP }))
    expect(await screen.findByRole('dialog', { name: 'Set up AI features' })).toBeInTheDocument()
  })
})

describe('Explain with a provider that fails (acceptance test 11)', () => {
  it('shows the error and the notes under it', async () => {
    answerWith(STATUS_LOCAL)
    fake.answers.set('explain_answer', () => Promise.reject({ code: 'offline', message: EXPLAIN_OFFLINE, action: null }))
    const result = await answerWrong()
    await waitFor(() => expect(callsOf('ai_status')).not.toHaveLength(0))
    fireEvent.click(within(result).getByRole('button', { name: EXPLAIN }))
    expect(await within(result).findByText(EXPLAIN_OFFLINE)).toBeInTheDocument()
    expect(within(result).getByText('A correct answer: meat')).toBeInTheDocument()
    expect(callsOf('explain_answer')).toEqual([{ session_id: SESSION, exercise_id: 'e1' }])
    expect(within(result).queryByRole('button', { name: SET_UP })).toBeNull()
  })
})
