// The path while it loads (PRODUCT §5, Path: "Loading: skeleton nodes"; added after testing,
// 2026-12-03): a calm placeholder and no buttons until path_get answers, so nothing reads
// "Review (0)" or ignores a press.

import { act, cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  resolvePath: null as ((value: unknown) => void) | null,
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === 'path_get') return new Promise((resolve) => (fake.resolvePath = resolve))
    if (command === 'settings_get') return { ai: { fresh_lessons: true } }
    if (command === 'ai_status') return { provider: 'unset', needs_consent: true }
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

describe('the path while it loads', () => {
  it('shows a placeholder and no buttons, then the path', async () => {
    render(<Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    expect(screen.getByRole('status')).toHaveTextContent('Opening your path…')
    expect(screen.queryByRole('button', { name: /Review/ })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Continue' })).toBeNull()
    await act(async () => {
      fake.resolvePath?.({ lang: 'fr', units: [], next_skill_id: 'fr.a1.u01.s01', due: 7, streak: 0, freezes: 0, today_xp: 0, goal_xp: 20 })
    })
    expect(await screen.findByRole('button', { name: 'Review (7)' })).toBeInTheDocument()
    expect(screen.queryByText('Opening your path…')).toBeNull()
  })
})
