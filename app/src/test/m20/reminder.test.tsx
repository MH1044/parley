// Module 20, Settings > Learning (docs/modules/20-warmth.md, UI): Remind me each day at, a time
// field and the line saying Parley reminds only while it is open or minimised; the switch and the
// time are saved with settings_set; nothing in the reminder's wording mentions the streak.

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

import Learning from '../../screens/Settings/Learning'
import strings from '../../strings/en.json'

const SETTINGS = {
  daily_goal_xp: 20,
  accent_leniency: 'lenient',
  answer_input: 'typing',
  lesson_length: 12,
  new_items_per_lesson: 5,
  desired_retention: 0.9,
  reminder: { enabled: false, time: '19:00' },
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => SETTINGS)
  fake.answers.set('settings_set', (args) => ({
    ...SETTINGS,
    reminder: { ...SETTINGS.reminder, ...((args.patch as { reminder?: object }).reminder ?? {}) },
  }))
})

afterEach(cleanup)

describe('The daily reminder in Settings > Learning', () => {
  it('turns on, takes a time, and says it reminds only while Parley is open', async () => {
    render(<Learning />)
    const toggle = await screen.findByRole('switch', { name: 'Remind me each day at' })
    expect(toggle).not.toBeChecked()
    expect(screen.getByLabelText('Reminder time')).toBeDisabled()
    expect(screen.getByText('Parley reminds you only while it is open or minimised.')).toBeInTheDocument()
    fireEvent.click(toggle)
    await waitFor(() => expect(calls('settings_set').map((c) => c.args)).toEqual([{ patch: { reminder: { enabled: true } } }]))
    const time = screen.getByLabelText('Reminder time')
    await waitFor(() => expect(time).toBeEnabled())
    fireEvent.change(time, { target: { value: '07:30' } })
    await waitFor(() =>
      expect(calls('settings_set').map((c) => c.args)[1]).toEqual({ patch: { reminder: { time: '07:30' } } }),
    )
  })

  it('never mentions the streak (acceptance test 11)', () => {
    const reminderStrings = Object.entries(strings).filter(([key]) => key.startsWith('settings.reminder'))
    expect(reminderStrings.length).toBeGreaterThan(0)
    for (const [, text] of reminderStrings) expect(text.toLowerCase()).not.toContain('streak')
  })
})
