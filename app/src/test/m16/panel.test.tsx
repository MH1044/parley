// Module 16, the short AI panel and the AI marks (docs/modules/16-quiet-without-voice-or-ai.md,
// acceptance tests 6, 7, 12 and 13): while AI is not set up, Check with AI carries the "AI" mark
// and opens the dialog named Uses AI with the feature's line in dollars and no command called; Not
// now cancels; Set it up and Details open the full setup dialog, whose Continue then checks the
// answer once; nothing opens by itself afterwards; with a provider chosen there is no mark.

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

const CHECK_LINE = 'Checking an answer uses AI: about $0.0002 with publik API, free with a local model.'

function translation(n: number) {
  return {
    id: `e${n}`,
    item_id: `fr.a1.u01.s01#e:${n}`,
    facet: 'receptive',
    origin: 'template',
    type: 'translate_to_en',
    prompt_target: `Phrase ${n}.`,
    accepted: [`Sentence ${n}.`],
  }
}

const STARTED = {
  session_id: 's-p',
  kind: 'lesson',
  skill_id: 'fr.a1.u01.s01',
  origin: 'template',
  exercises: [translation(1), translation(2), translation(3), translation(4)],
  attributions: [],
  notice: null,
  voice: false,
}

const UNCHECKED = {
  verdict: 'unchecked',
  tags: [],
  message: null,
  corrected: 'Sentence 1.',
  words: [],
  rating: null,
}

const STATUS_UNSET = { provider: 'unset', needs_consent: true, claim_state: null }
const STATUS_PUBLIK = { provider: 'publik', needs_consent: false, claim_state: 'claimed', balance_line: null }

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

let status: Record<string, unknown> = STATUS_UNSET

function answers() {
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false } }))
  fake.answers.set('ai_status', () => status)
  fake.answers.set('exercise_submit', () => UNCHECKED)
  fake.answers.set('exercise_check', () => ({ ...UNCHECKED, verdict: 'correct', rating: 3 }))
  fake.answers.set('ai_consent_accept', () => {
    status = STATUS_PUBLIK
    return status
  })
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  status = STATUS_UNSET
})

afterEach(cleanup)

/** Answers the exercise on screen and waits for its Not checked sheet. */
async function answerUnchecked(n: number) {
  const box = await screen.findByRole('textbox')
  fireEvent.change(box, { target: { value: `My answer ${n}.` } })
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  return screen.findByRole('region', { name: 'Result' })
}

describe('The short AI panel (acceptance tests 6 and 7)', () => {
  it('opens before any command, and Not now leaves the answer unchecked', async () => {
    answers()
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    const result = await answerUnchecked(1)
    fireEvent.click(await within(result).findByRole('button', { name: 'Check with AI, uses AI' }))
    const panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(within(panel).getByText(CHECK_LINE)).toBeInTheDocument()
    expect(within(panel).getByRole('button', { name: 'Set it up' })).toHaveFocus()
    expect(within(panel).getByRole('button', { name: 'Details' })).toBeInTheDocument()
    fireEvent.click(within(panel).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(calls('exercise_check')).toHaveLength(0)
    expect(within(result).getByRole('button', { name: 'I was right' })).toBeInTheDocument()
  })

  it('Details opens the full setup dialog, whose Continue checks the answer once', async () => {
    answers()
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    const result = await answerUnchecked(1)
    fireEvent.click(await within(result).findByRole('button', { name: 'Check with AI, uses AI' }))
    const panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    fireEvent.click(within(panel).getByRole('button', { name: 'Details' }))
    const dialog = await screen.findByRole('dialog', { name: 'Set up AI features' })
    expect(screen.queryByRole('dialog', { name: 'Uses AI' })).toBeNull()
    expect(within(dialog).getByText('Everything else in Parley works without AI.')).toBeInTheDocument()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Continue with publik API' }))
    await waitFor(() => expect(calls('ai_consent_accept')).toHaveLength(1))
    await waitFor(() => {
      const card = screen.queryByRole('dialog')
      const go = card ? within(card).queryByRole('button', { name: 'Continue' }) : null
      expect(calls('exercise_check').length >= 1 || go !== null).toBe(true)
    })
    if (calls('exercise_check').length < 1) {
      fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Continue' }))
    }
    await waitFor(() => expect(calls('exercise_check')).toHaveLength(1))
    expect(calls('exercise_check')[0].args).toEqual({ session_id: 's-p', exercise_id: 'e1' })
  })
})

describe('AI marks and nothing by itself (acceptance tests 12 and 13)', () => {
  it('after Not now, later unchecked answers open nothing by themselves and nothing is saved', async () => {
    answers()
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    const result = await answerUnchecked(1)
    fireEvent.click(await within(result).findByRole('button', { name: 'Check with AI, uses AI' }))
    fireEvent.click(within(await screen.findByRole('dialog', { name: 'Uses AI' })).getByRole('button', { name: 'Not now' }))
    for (const n of [2, 3, 4]) {
      fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
      const sheet = await answerUnchecked(n)
      // The mark is the same as before Not now.
      expect(within(sheet).getByRole('button', { name: 'Check with AI, uses AI' })).toBeInTheDocument()
      expect(within(sheet).getByText('AI')).toBeInTheDocument()
      expect(screen.queryByRole('dialog')).toBeNull()
    }
    expect(calls('settings_set')).toHaveLength(0)
    expect(calls('exercise_check')).toHaveLength(0)
  })

  it('carries no mark once a provider is chosen', async () => {
    answers()
    status = STATUS_PUBLIK
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    await waitFor(() => expect(calls('ai_status').length).toBeGreaterThan(0))
    const result = await answerUnchecked(1)
    const button = await within(result).findByRole('button', { name: 'Check with AI' })
    expect(within(button).queryByText('AI')).toBeNull()
    fireEvent.click(button)
    await waitFor(() => expect(calls('exercise_check')).toHaveLength(1))
    expect(screen.queryByRole('dialog', { name: 'Uses AI' })).toBeNull()
  })
})
