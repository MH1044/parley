// Module 16, quiet without a voice (docs/modules/16-quiet-without-voice-or-ai.md, acceptance tests
// 2 to 4): with no voice for the course language there is no Play or Slow, no no-voice text and no
// autoplay or prefetch; with a voice, a failed autoplay shows nothing while a pressed Play shows
// its message; the path's note says listening is off, opens Settings > Audio and can be put away
// for the language.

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
import Path from '../../screens/Path/Path'

const NO_VOICE = 'No French voice is installed. On Windows, open Settings > Time & language > Speech and add a voice.'
const NOTE = 'No French voice yet, so listening exercises are off.'

const PICK = {
  id: 'e1',
  item_id: 'fr.a1.u01.s01#l:bonjour',
  facet: 'receptive',
  origin: 'template',
  type: 'pick_meaning',
  prompt_target: 'bonjour',
  options: ['goodbye', 'hello', 'night', 'thank you'],
  answer_index: 1,
}

function started(voice: boolean) {
  return {
    session_id: 's-v',
    kind: 'lesson',
    skill_id: 'fr.a1.u01.s01',
    origin: 'template',
    exercises: [PICK],
    attributions: [],
    notice: null,
    voice,
  }
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

function lessonAnswers() {
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: true } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('tts_play', () => ({ source: 'os', cached: false, notice: null, ai_error: null }))
  fake.answers.set('exercise_submit', () => ({
    verdict: 'correct',
    tags: [],
    message: null,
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

describe('No voice for the course language (acceptance test 2)', () => {
  it('shows no Play or Slow, no no-voice text, and plays and prefetches nothing', async () => {
    lessonAnswers()
    render(<Lesson started={started(false) as never} lang="fr" onExit={() => {}} />)
    await screen.findByRole('radio', { name: 'hello' })
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
    expect(screen.queryByRole('button', { name: 'Play the sentence' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Play it slowly' })).toBeNull()
    fireEvent.click(screen.getByRole('radio', { name: 'hello' }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    const result = await screen.findByRole('region', { name: 'Result' })
    expect(within(result).queryByRole('button', { name: 'Play the sentence' })).toBeNull()
    expect(screen.queryByText(/voice/i)).toBeNull()
    expect(calls('tts_play')).toHaveLength(0)
    expect(calls('tts_prefetch')).toHaveLength(0)
  })
})

describe('A voice that fails (acceptance test 3)', () => {
  it('shows nothing when autoplay fails, and the message when Play is pressed', async () => {
    lessonAnswers()
    fake.answers.set('tts_play', () => Promise.reject({ code: 'no_voice', message: NO_VOICE, action: null }))
    render(<Lesson started={started(true) as never} lang="fr" onExit={() => {}} />)
    await waitFor(() => expect(calls('tts_play')).toHaveLength(1))
    await waitFor(() => expect(screen.getByRole('button', { name: 'Play the sentence' })).toBeInTheDocument())
    expect(screen.queryByText(NO_VOICE)).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Play the sentence' }))
    expect(await screen.findByText(NO_VOICE)).toBeInTheDocument()
    expect(calls('tts_play')).toHaveLength(2)
  })
})

function path(voice: boolean) {
  return {
    lang: 'fr',
    units: [
      {
        id: 'u1',
        n: 1,
        title: 'Hello',
        cefr: 'A1',
        skills: [
          { id: 's1', title: 'Greetings', can_do: 'I can say hello.', cefr: 'A1', state: 'available', mastery: 0, tested_out: false },
        ],
        story: null,
      },
    ],
    next_skill_id: 's1',
    due: 0,
    streak: 0,
    freezes: 0,
    today_xp: 0,
    goal_xp: 20,
    voice,
  }
}

function pathAnswers(voice: boolean, noteFr = true) {
  fake.answers.set('path_get', () => path(voice))
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true }, audio: { voice_note: { es: true, fr: noteFr, de: true } } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('settings_set', () => ({}))
}

describe('The voice note on the path (acceptance test 4)', () => {
  it('says listening is off, opens Settings > Audio, and goes for good on Don’t show again', async () => {
    pathAnswers(false)
    const onSettings = vi.fn()
    render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={onSettings} />)
    const note = await screen.findByRole('region', { name: 'Listening' })
    expect(within(note).getByText(NOTE)).toBeInTheDocument()
    fireEvent.click(within(note).getByRole('button', { name: 'How to add a voice' }))
    expect(onSettings).toHaveBeenCalledWith('audio')
    fireEvent.click(within(note).getByRole('button', { name: "Don't show again" }))
    await waitFor(() =>
      expect(calls('settings_set').map((c) => c.args)).toEqual([{ patch: { audio: { voice_note: { fr: false } } } }]),
    )
    expect(screen.queryByRole('region', { name: 'Listening' })).toBeNull()
  })

  it('never shows with a voice, or once put away for the language', async () => {
    pathAnswers(true)
    const first = render(
      <Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />,
    )
    await screen.findByRole('region', { name: 'Next' })
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
    expect(screen.queryByRole('region', { name: 'Listening' })).toBeNull()
    first.unmount()
    fake.calls.length = 0
    pathAnswers(false, false)
    render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    await screen.findByRole('region', { name: 'Next' })
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
    expect(screen.queryByText(NOTE)).toBeNull()
  })
})
