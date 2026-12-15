// Module 13 UI acceptance tests 8 and 9 (docs/modules/13-android.md): the narrow layout shows the
// bottom navigation and not the side navigation, and the reverse when wide; the system back button
// during a lesson asks before leaving.

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === 'path_get')
      return { lang: 'fr', units: [], next_skill_id: null, due: 3, streak: 0, freezes: 0, today_xp: 0, goal_xp: 20 }
    if (command === 'settings_get') return { answer_input: 'word_bank', audio: { autoplay: false } }
    if (command === 'ai_status') return { provider: 'unset', needs_consent: true }
    if (command === 'tts_prefetch') return null
    if (command === 'lesson_quit') return { xp: 0, correct: 0 }
    return Promise.reject({ code: 'not_found', message: command, action: null })
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Lesson from '../screens/Lesson/Lesson'
import Path from '../screens/Path/Path'

const WIDTH = window.innerWidth

function setWidth(width: number) {
  Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: width })
  window.dispatchEvent(new Event('resize'))
}

beforeEach(() => setWidth(WIDTH))
afterEach(() => {
  cleanup()
  setWidth(WIDTH)
})

const path = () => (
  <Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />
)

describe('the navigation follows the width (acceptance test 8)', () => {
  it('shows the bottom navigation and no side navigation at 390 px', async () => {
    setWidth(390)
    render(path())
    expect(await screen.findByRole('navigation', { name: 'Bottom navigation' })).toBeInTheDocument()
    expect(screen.queryByRole('navigation', { name: 'Side navigation' })).toBeNull()
    expect(screen.getByRole('button', { name: 'Review (3)' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Settings' })).toBeInTheDocument()
  })

  it('shows the side navigation and no bottom navigation at 1024 px', async () => {
    setWidth(1024)
    render(path())
    expect(await screen.findByRole('navigation', { name: 'Side navigation' })).toBeInTheDocument()
    expect(screen.queryByRole('navigation', { name: 'Bottom navigation' })).toBeNull()
  })

  it('follows a window that is resized', async () => {
    setWidth(1024)
    render(path())
    await screen.findByRole('navigation', { name: 'Side navigation' })
    act(() => setWidth(500))
    expect(await screen.findByRole('navigation', { name: 'Bottom navigation' })).toBeInTheDocument()
    act(() => setWidth(600))
    expect(await screen.findByRole('navigation', { name: 'Side navigation' })).toBeInTheDocument()
  })
})

const exercise = (id: string) => ({
  id,
  item_id: 'fr.a1.u01.s01#e:1',
  facet: 'receptive',
  origin: 'template',
  type: 'translate_to_en',
  prompt_target: 'Bonjour.',
  accepted: ['Hello.'],
})

const started = {
  session_id: 's-1',
  kind: 'lesson',
  skill_id: 'fr.a1.u01.s01',
  origin: 'template',
  exercises: [exercise('e1'), exercise('e2')],
  attributions: [],
  notice: null,
}

describe('the system back button during a lesson (acceptance test 9)', () => {
  it('asks "Leave this lesson? Your answers so far are saved." with Leave and Stay', async () => {
    const onExit = vi.fn()
    render(<Lesson started={started as never} lang="fr" onExit={onExit} />)
    await screen.findByRole('progressbar')
    expect(screen.queryByRole('dialog')).toBeNull()

    act(() => {
      window.dispatchEvent(new PopStateEvent('popstate'))
    })
    const dialog = await screen.findByRole('dialog')
    expect(dialog).toHaveTextContent('Leave this lesson? Your answers so far are saved.')
    expect(screen.getByRole('button', { name: 'Leave' })).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Stay' }))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(onExit).not.toHaveBeenCalled()

    act(() => {
      window.dispatchEvent(new PopStateEvent('popstate'))
    })
    await screen.findByRole('dialog')
    fireEvent.click(screen.getByRole('button', { name: 'Leave' }))
    await vi.waitFor(() => expect(onExit).toHaveBeenCalledTimes(1))
  })
})
