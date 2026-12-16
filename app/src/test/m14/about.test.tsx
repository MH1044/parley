// Module 14 UI acceptance tests (docs/modules/14-packaging-and-release.md, test 7 and the update
// notice): Settings > About lists the units still awaiting native-speaker review and none when all
// are reviewed, offers a newer version with a link to the releases page, and writes the switch for
// the update check through settings_set. The Tauri bridge answers from a table.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const given = args ?? {}
    fake.calls.push({ command, args: given })
    const answer = fake.answers.get(command)
    if (!answer) {
      return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    }
    return answer(given)
  }),
}))

import About from '../../screens/Settings/About'

let updateCheckOn = true

function answers(unreviewed: string[], available: string | null) {
  fake.answers.clear()
  fake.calls.length = 0
  updateCheckOn = true
  fake.answers.set('app_info', () => ({ version: '0.9.0', data_dir: 'data', unreviewed }))
  fake.answers.set('settings_get', () => ({ update_check: updateCheckOn }))
  fake.answers.set('settings_set', (args) => {
    updateCheckOn = (args.patch as { update_check: boolean }).update_check
    return { update_check: updateCheckOn }
  })
  fake.answers.set('update_check', () => ({ available: updateCheckOn ? available : null }))
  fake.answers.set('ai_open_link', () => null)
}

const callsOf = (command: string) => fake.calls.filter((call) => call.command === command)

beforeEach(() => {
  answers([], null)
})

afterEach(cleanup)

describe('Settings > About (module 14)', () => {
  it('lists the units a native speaker has not reviewed', async () => {
    answers(['es.a1.u01', 'fr.a2.u03'], null)
    render(<About />)
    expect(await screen.findByText('es.a1.u01')).toBeTruthy()
    expect(screen.getByText('fr.a2.u03')).toBeTruthy()
    expect(screen.getByText('Units awaiting native-speaker review')).toBeTruthy()
  })

  it('shows no list when every unit is reviewed', async () => {
    render(<About />)
    await screen.findByText('0.9.0')
    expect(screen.queryByText('Units awaiting native-speaker review')).toBeNull()
  })

  it('says Parley {version} is available, with a button to the releases page', async () => {
    answers([], '0.9.1')
    render(<About />)
    expect(await screen.findByText(/Parley 0\.9\.1 is available\./)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'Open the releases page' }))
    await waitFor(() => expect(callsOf('ai_open_link')).toEqual([{ command: 'ai_open_link', args: { kind: 'releases' } }]))
  })

  it('says nothing about versions when none is newer', async () => {
    render(<About />)
    await screen.findByText('0.9.0')
    expect(screen.queryByText(/is available/)).toBeNull()
  })

  it('the switch is written through settings_set and hides a notice', async () => {
    answers([], '0.9.1')
    render(<About />)
    const box = await screen.findByRole('checkbox', { name: /Check for a newer version/ })
    await screen.findByText(/is available/)
    fireEvent.click(box)
    await waitFor(() =>
      expect(callsOf('settings_set')).toEqual([{ command: 'settings_set', args: { patch: { update_check: false } } }]),
    )
    await waitFor(() => expect(screen.queryByText(/is available/)).toBeNull())
  })
})
