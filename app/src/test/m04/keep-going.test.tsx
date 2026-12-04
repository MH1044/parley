// "Quit this lesson?" and Keep going (docs/modules/04-app-shell-and-offline-course.md, lesson
// player): closing the dialog, with Keep going or Esc, gives the focus back to the answer box, so
// typing carries on (added after testing, 2026-12-03).

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    const answer = fake.answers.get(command)
    if (!answer) {
      return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    }
    return answer({})
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Lesson from '../../screens/Lesson/Lesson'

const TO_FR = {
  id: 'e1',
  item_id: 'fr.a1.u03.s02#e:2',
  facet: 'productive',
  origin: 'template',
  type: 'translate_to_target',
  prompt_en: 'I drink water.',
  target: "Je bois de l'eau.",
  accepted: ["Je bois de l'eau."],
}

const STARTED = {
  session_id: 's-04',
  kind: 'lesson',
  skill_id: 'fr.a1.u03.s02',
  origin: 'template',
  exercises: [TO_FR],
  attributions: [],
  notice: null,
}

beforeEach(() => {
  fake.answers.clear()
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
})

afterEach(cleanup)

describe('Keep going', () => {
  for (const close of ['Keep going', 'Escape']) {
    it(`gives the focus back to the answer box (${close})`, async () => {
      render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
      const box = await screen.findByRole('textbox', { name: 'Your answer' })
      box.focus()
      fireEvent.keyDown(window, { key: 'Escape' })
      const keepGoing = await screen.findByRole('button', { name: 'Keep going' })
      expect(keepGoing).toHaveFocus()
      if (close === 'Keep going') fireEvent.click(keepGoing)
      else fireEvent.keyDown(window, { key: 'Escape' })
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
      await waitFor(() => expect(box).toHaveFocus())
    })
  }
})
