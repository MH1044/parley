// Module 15 UI acceptance tests 4 and 5 (docs/modules/15-lesson-flow.md, Scope 2 and 3): the
// lesson header names the skill and the place in it with a progress bar, and Notes opens the
// skill's page as a dialog over the lesson, which carries on when it closes.

import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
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

const exercise = (id: string, item: string) => ({
  id,
  item_id: item,
  facet: 'receptive',
  origin: 'template',
  type: 'translate_to_en',
  prompt_target: 'Buenos días.',
  accepted: ['Good morning.'],
})

function started(kind: 'lesson' | 'review', skillTitle?: string) {
  const exercises = Array.from({ length: 12 }, (_, i) => exercise(`e${i + 1}`, 'es.a1.u01.s01#e:2'))
  return {
    session_id: 's-n',
    kind,
    skill_id: kind === 'lesson' ? 'es.a1.u01.s01' : null,
    origin: 'template',
    exercises,
    attributions: [],
    notice: null,
    ...(skillTitle ? { skill_title: skillTitle } : {}),
  }
}

const DETAIL = {
  id: 'es.a1.u01.s01',
  title: 'Greetings',
  can_do: 'I can say hello and good night.',
  cefr: 'A1',
  grammar_note: 'Buenos is masculine plural.',
  unit_title: 'First words',
  state: 'learning',
  mastery: 0.2,
  words: [{ target: 'hola', en: 'hello' }],
  opened_by: null,
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('skill_get', () => DETAIL)
})

afterEach(cleanup)

describe('the lesson header (acceptance test 4)', () => {
  it('reads "Greetings · 1 of 12" with a progress bar named "Exercise 1 of 12"', async () => {
    render(<Lesson started={started('lesson', 'Greetings') as never} lang="es" onExit={() => {}} />)
    expect(await screen.findByText('Greetings · 1 of 12')).toBeInTheDocument()
    const bar = screen.getByRole('progressbar', { name: 'Exercise 1 of 12' })
    expect(bar).toHaveAttribute('aria-valuenow', '1')
    expect(bar).toHaveAttribute('aria-valuemax', '12')
  })

  it('reads "Review · 1 of 12" in a review session', async () => {
    render(<Lesson started={started('review') as never} lang="es" onExit={() => {}} />)
    expect(await screen.findByText('Review · 1 of 12')).toBeInTheDocument()
    expect(screen.getByRole('progressbar', { name: 'Exercise 1 of 12' })).toBeInTheDocument()
  })

  it('reads "Practice · 1 of 12" in a practice session', async () => {
    render(<Lesson started={started('review') as never} lang="es" onExit={() => {}} practice />)
    expect(await screen.findByText('Practice · 1 of 12')).toBeInTheDocument()
  })
})

describe('Notes (acceptance test 5)', () => {
  it('opens the skill page over the lesson, and Esc closes it with the answer box focused', async () => {
    render(<Lesson started={started('lesson', 'Greetings') as never} lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox')
    fireEvent.click(screen.getByRole('button', { name: 'Notes' }))
    const dialog = await screen.findByRole('dialog', { name: 'Greetings' })
    expect(within(dialog).getByText('I can say hello and good night.')).toBeInTheDocument()
    expect(within(dialog).getByText('Buenos is masculine plural.')).toBeInTheDocument()
    expect(fake.calls.filter((c) => c.command === 'skill_get').map((c) => c.args.skill_id)).toEqual([
      'es.a1.u01.s01',
    ])
    fireEvent.keyDown(window, { key: 'Escape' })
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(screen.getByText('Greetings · 1 of 12')).toBeInTheDocument()
    await vi.waitFor(() => expect(document.activeElement).toBe(screen.getByRole('textbox')))
    expect(box).toBeInTheDocument()
  })

  it('Close puts the focus in the answer box even when the Notes button had it', async () => {
    render(<Lesson started={started('lesson', 'Greetings') as never} lang="es" onExit={() => {}} />)
    const button = await screen.findByRole('button', { name: 'Notes' })
    button.focus()
    fireEvent.click(button)
    await screen.findByRole('dialog', { name: 'Greetings' })
    fireEvent.click(screen.getByRole('button', { name: 'Close' }))
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    await vi.waitFor(() => expect(document.activeElement).toBe(screen.getByRole('textbox')))
  })

  it('in a review it opens the page of the shown exercise\'s skill', async () => {
    render(<Lesson started={started('review') as never} lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Notes' }))
    await screen.findByRole('dialog', { name: 'Greetings' })
    expect(fake.calls.find((c) => c.command === 'skill_get')?.args.skill_id).toBe('es.a1.u01.s01')
    fireEvent.click(screen.getByRole('button', { name: 'Close' }))
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  })
})
