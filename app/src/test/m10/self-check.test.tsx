// A speaking exercise checked by ear (added after testing, 2026-12-03, Top 25 #13 of the test
// report): with no AI set up, a take offers "Or check it yourself" with Play the voice, I said it
// right (speak_self_check, no transcription) and Try again; with AI set up, it does not.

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

const HOLD = 'Hold to talk, or hold Space'

const SPEAK = {
  id: 'e1',
  item_id: 'fr.a1.u01.s01#e:1',
  facet: 'productive',
  origin: 'template',
  type: 'speak',
  text: 'Bonjour, Marie.',
  prompt_en: 'Hello, Marie.',
}

const STARTED = {
  session_id: 's-k',
  kind: 'lesson',
  skill_id: 'fr.a1.u01.s01',
  origin: 'template',
  exercises: [SPEAK],
  attributions: [],
  notice: null,
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

function answerDefaults(aiReady: boolean) {
  fake.answers.set('settings_get', () => ({
    answer_input: 'typing',
    audio: { autoplay: false },
    speaking: { enabled: true, pass_threshold: 0.8 },
  }))
  fake.answers.set('ai_status', () =>
    aiReady ? { provider: 'publik', needs_consent: false } : { provider: 'unset', needs_consent: true },
  )
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('tts_play', () => ({ source: 'os', cached: false, notice: null, ai_error: null }))
  fake.answers.set('speaking_status', () => ({ microphone: true, speak_off_until: null }))
  fake.answers.set('mic_start', () => null)
  fake.answers.set('mic_stop', () => ({ id: 'rec-1', duration_ms: 1_500 }))
  fake.answers.set('recording_play', () => null)
  fake.answers.set('speak_self_check', () => ({
    verdict: 'correct',
    tags: [],
    message: 'You checked it by ear.',
    corrected: null,
    words: [],
    rating: 3,
  }))
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

async function recordTake() {
  fireEvent.pointerDown(await screen.findByRole('button', { name: HOLD }))
  await waitFor(() => expect(calls('mic_start')).toHaveLength(1))
  await waitFor(() => expect(screen.getByRole('button', { name: HOLD }).textContent).toContain('Recording…'))
  fireEvent.pointerUp(screen.getByRole('button', { name: HOLD }))
  await screen.findByText('Your take: 1.5 s')
}

describe('Checking a take by ear', () => {
  it('offers the voice, I said it right and Try again when no AI is set up', async () => {
    answerDefaults(false)
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    await recordTake()
    const group = await screen.findByRole('group', { name: 'Check it yourself' })
    expect(within(group).getByRole('button', { name: 'Play the voice' })).toBeInTheDocument()
    expect(within(group).getByRole('button', { name: 'Try again' })).toBeInTheDocument()
    fireEvent.click(within(group).getByRole('button', { name: 'I said it right' }))
    await waitFor(() =>
      expect(calls('speak_self_check').map((c) => c.args)).toEqual([{ session_id: 's-k', exercise_id: 'e1' }]),
    )
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).getByText('Correct')).toBeInTheDocument()
    expect(within(result).getByText('You checked it by ear.')).toBeInTheDocument()
    expect(calls('speak_check')).toHaveLength(0)
  })

  it('Try again lets go of the take', async () => {
    answerDefaults(false)
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    await recordTake()
    const group = await screen.findByRole('group', { name: 'Check it yourself' })
    fireEvent.click(within(group).getByRole('button', { name: 'Try again' }))
    await waitFor(() => expect(screen.queryByText('Your take: 1.5 s')).toBeNull())
    expect(screen.queryByRole('group', { name: 'Check it yourself' })).toBeNull()
  })

  it('is not offered when AI is set up', async () => {
    answerDefaults(true)
    render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
    await recordTake()
    await waitFor(() => expect(calls('ai_status').length).toBeGreaterThan(0))
    expect(screen.queryByRole('group', { name: 'Check it yourself' })).toBeNull()
  })
})
