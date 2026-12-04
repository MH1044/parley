// Quit part way (added after testing, 2026-12-03): Quit calls lesson_quit, and the path is told
// what the checked answers earned ("Lesson paused: +3 XP for 3 correct answers."); a review says
// "Quit this review?" and "Review paused".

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

const PICK = {
  id: 'e1',
  item_id: 'fr.a1.u03.s02#l:pain',
  facet: 'receptive',
  origin: 'template',
  type: 'pick_meaning',
  prompt_target: 'le pain',
  options: ['bread', 'milk', 'water', 'coffee'],
  answer_index: 0,
}

function started(kind: string) {
  return { session_id: 's-q', kind, skill_id: 'fr.a1.u03.s02', origin: 'template', exercises: [PICK], attributions: [], notice: null }
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
})

afterEach(cleanup)

describe('Quit part way', () => {
  it('tells the path what the checked answers earned', async () => {
    fake.answers.set('lesson_quit', () => ({ xp: 3, correct: 3, daily_xp: 3 }))
    const onExit = vi.fn()
    render(<Lesson started={started('lesson') as never} lang="fr" onExit={onExit} />)
    await screen.findByRole('radio', { name: 'bread' })
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(await screen.findByRole('heading', { name: 'Quit this lesson?' })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Quit' }))
    await waitFor(() => expect(onExit).toHaveBeenCalledWith('Lesson paused: +3 XP for 3 correct answers.'))
    expect(fake.calls.filter((c) => c.command === 'lesson_quit').map((c) => c.args)).toEqual([{ session_id: 's-q' }])
  })

  it('says nothing when nothing was earned, and calls a review a review', async () => {
    fake.answers.set('lesson_quit', () => ({ xp: 0, correct: 0, daily_xp: 0 }))
    const onExit = vi.fn()
    render(<Lesson started={started('review') as never} lang="fr" onExit={onExit} />)
    await screen.findByRole('radio', { name: 'bread' })
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(await screen.findByRole('heading', { name: 'Quit this review?' })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Quit' }))
    await waitFor(() => expect(onExit).toHaveBeenCalledWith(undefined))
  })
})
