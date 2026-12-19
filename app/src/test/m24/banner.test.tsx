// Module 24 UI acceptance test (docs/modules/24-recurring-characters.md): a unit's banner, the line
// that says where the course's recurring people are, sits under the unit's heading and is the
// unit's accessible description, so a screen reader announces it with the unit. The path is
// rendered alone; the Tauri bridge answers from a table of the spec's result shapes.

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const answer = fake.answers.get(command)
    if (!answer) {
      return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    }
    return answer(args ?? {})
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Path from '../../screens/Path/Path'

const BANNER = "Lucía's bakery-café is in the centre of Seville. Today a visitor asks her the way, and Pablo tries to help."

function skill(id: string, title: string) {
  return { id, title, can_do: 'I can do it.', cefr: 'A1', state: 'practised', mastery: 0.5, tested_out: false }
}

function pathView() {
  return {
    lang: 'es',
    units: [
      {
        id: 'es.a1.u03',
        n: 3,
        title: 'Food and drink',
        cefr: 'A1',
        skills: [skill('es.a1.u03.s01', 'Hungry')],
        banner: BANNER,
      },
      {
        id: 'es.a1.u04',
        n: 4,
        title: 'Around town',
        cefr: 'A1',
        skills: [skill('es.a1.u04.s01', 'Where is it?')],
      },
    ],
    next_skill_id: null,
    due: 0,
    streak: 0,
    freezes: 0,
    today_xp: 0,
    goal_xp: 20,
  }
}

beforeEach(() => {
  fake.answers.clear()
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('path_get', () => pathView())
})

afterEach(() => cleanup())

function renderPath() {
  return render(
    <Path lang="es" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />,
  )
}

describe('the unit banner (module 24)', () => {
  it('sits under the unit heading as the unit region\'s description', async () => {
    renderPath()
    const banner = await screen.findByText(BANNER)
    const unit = screen.getByRole('region', { name: 'Unit 3: Food and drink · A1' })
    expect(unit).toContainElement(banner)
    expect(unit).toHaveAccessibleDescription(BANNER)
    const heading = screen.getByRole('heading', { name: 'Unit 3: Food and drink · A1' })
    expect(heading.nextElementSibling).toBe(banner)
  })

  it('a unit without a banner has a name and no description', async () => {
    renderPath()
    await screen.findByText(BANNER)
    const unit = screen.getByRole('region', { name: 'Unit 4: Around town · A1' })
    expect(unit).not.toHaveAttribute('aria-describedby')
    expect(unit).toHaveAccessibleDescription('')
  })
})
