// A lesson that takes more than a second to start says "Getting your lesson…" (added after
// testing, 2026-12-03), so the greyed buttons are never a silent wait; a quick one says nothing.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  lessonDelay: 0,
}))

const PATH = {
  lang: 'fr',
  units: [],
  next_skill_id: 'fr.a1.u01.s01',
  next: { skill_id: 'fr.a1.u01.s01', skill_title: 'Greetings', unit_n: 1, lesson_n: 2, lessons_about: 4, first_lesson: false, minutes: 2 },
  due: 0,
  streak: 0,
  freezes: 0,
  today_xp: 0,
  goal_xp: 20,
}

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === 'path_get') return PATH
    if (command === 'settings_get') return { ai: { fresh_lessons: true } }
    if (command === 'ai_status') return { provider: 'unset', needs_consent: true }
    if (command === 'lesson_start') {
      return new Promise((resolve) =>
        setTimeout(() => resolve({ session_id: 's', kind: 'lesson', exercises: [{ id: 'e1' }] }), fake.lessonDelay),
      )
    }
    return Promise.reject({ code: 'not_found', message: command, action: null })
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Path from '../../screens/Path/Path'

afterEach(cleanup)

describe('a slow lesson start', () => {
  it('says "Getting your lesson…" after a second', async () => {
    fake.lessonDelay = 1_600
    const onStart = vi.fn()
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    expect(screen.queryByText('Getting your lesson…')).toBeNull()
    expect(await screen.findByText('Getting your lesson…', {}, { timeout: 1_500 })).toBeInTheDocument()
    await waitFor(() => expect(onStart).toHaveBeenCalled(), { timeout: 2_000 })
  })

  it('says nothing when the lesson starts at once', async () => {
    fake.lessonDelay = 0
    const onStart = vi.fn()
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    await waitFor(() => expect(onStart).toHaveBeenCalled())
    expect(screen.queryByText('Getting your lesson…')).toBeNull()
  })
})
