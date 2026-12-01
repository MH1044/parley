// Settings > AI's publik account block on its own (docs/modules/21-publik-sign-in.md, scope 6 and
// Messages): Not signed in with Sign in with publik as a dialog, or Signed in with publik with the
// switch Count my use for publik written through settings_set.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

type Args = Record<string, unknown>

const bridge = vi.hoisted(() => ({
  calls: [] as { command: string; args: Record<string, unknown> }[],
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    bridge.calls.push({ command, args: args ?? {} })
    const answer = bridge.answers.get(command)
    if (!answer) return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    return answer(args ?? {})
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}))

import AiSection from './AiSection'

const STATUS = {
  provider: 'unset',
  needs_consent: true,
  connected: true,
  claim_state: null,
  balance_micros: null,
  balance_line: null,
  cost_sentence: null,
  claim_url: null,
  add_credit_url: null,
  top_up_url: null,
  needs_credit: false,
  last_charge_micros: null,
  last_request_id: null,
  starter_remaining_micros: null,
  week_used_micros: null,
  week_budget_micros: null,
  week_resets_at: null,
  own_key_stored: false,
  local_model: null,
}

/** Settings as a file written before module 21: no publik section. */
const SETTINGS = {
  schema: 'parley.settings/1',
  active_course: 'es',
  ai: {
    provider: 'unset',
    fresh_lessons: true,
    prepare_next_lesson: true,
    stories: true,
    share_device_name: false,
    own_key: { base_url: null, chat_model: null, transcribe_model: null, speech_model: null, speech_voice: null },
    local: { base_url: 'http://localhost:11434/v1', chat_model: null },
  },
}

const COUNT_HELP =
  'Tells publik when you open Parley and every 30 minutes while you use it. No computer name is sent.'

let status: Args = STATUS

function reply(command: string, answer: (args: Args) => unknown) {
  bridge.answers.set(command, answer)
}

function callsOf(command: string): Args[] {
  return bridge.calls.filter((call) => call.command === command).map((call) => call.args)
}

beforeEach(() => {
  bridge.calls.length = 0
  bridge.answers.clear()
  status = STATUS
  reply('ai_status', () => status)
  reply('settings_get', () => SETTINGS)
  reply('settings_set', (args) => ({ ...SETTINGS, ...(args.patch as Args) }))
  reply('ai_lesson_checks', () => ({ lessons: 0, valid: 0, planned: 0, message: null }))
  reply('publik_sign_in_start', () => ({ state: 'waiting', message: null }))
})

afterEach(() => {
  cleanup()
})

describe('Settings > AI, publik account', () => {
  it('not signed in: Not signed in. and Sign in with publik, which opens the sign-in dialog without the skip button', async () => {
    render(<AiSection />)
    expect(await screen.findByText('Not signed in.')).toBeInTheDocument()
    expect(screen.queryByText('Signed in with publik.')).toBeNull()
    expect(screen.queryByRole('switch', { name: 'Count my use for publik' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Sign in with publik' }))
    const dialog = await screen.findByRole('dialog', { name: 'Sign in with publik' })
    expect(within(dialog).queryByRole('button', { name: 'Use Parley without signing in' })).toBeNull()
    expect(callsOf('publik_sign_in_start')).toHaveLength(0)
    fireEvent.click(within(dialog).getByRole('button', { name: 'Sign in with publik' }))
    await waitFor(() => expect(callsOf('publik_sign_in_start')).toHaveLength(1))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  })

  it('the block comes first, and the page has one Sign in with publik while publik API is anonymous', async () => {
    status = {
      ...STATUS,
      provider: 'publik',
      needs_consent: false,
      claim_state: 'anonymous',
      balance_micros: 0,
      balance_line: '$0.00 · link this computer for $0.05 of free use',
      claim_url: 'https://publikhq.com/claim/5f0c8a52',
    }
    render(<AiSection />)
    const notSignedIn = await screen.findByText('Not signed in.')
    const publik = await screen.findByRole('heading', { name: 'publik API' })
    expect(notSignedIn.compareDocumentPosition(publik) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(screen.getAllByRole('button', { name: 'Sign in with publik' })).toHaveLength(1)
  })

  it('signed in: Signed in with publik. and Count my use for publik, on by default, written through settings_set', async () => {
    status = { ...STATUS, provider: 'local', needs_consent: false, signed_in: true }
    render(<AiSection />)
    expect(await screen.findByText('Signed in with publik.')).toBeInTheDocument()
    expect(screen.queryByText('Not signed in.')).toBeNull()
    const count = (await screen.findByRole('switch', { name: 'Count my use for publik' })) as HTMLInputElement
    expect(count.checked).toBe(true)
    expect(count).toHaveAccessibleDescription(COUNT_HELP)
    fireEvent.click(count)
    await waitFor(() => expect(callsOf('settings_set')).toEqual([{ patch: { publik: { count_use: false } } }]))
    expect(count.checked).toBe(false)
    fireEvent.click(count)
    await waitFor(() => expect(callsOf('settings_set')).toHaveLength(2))
    expect(callsOf('settings_set')[1]).toEqual({ patch: { publik: { count_use: true } } })
  })

  it('shows the saved switch, and puts it back when it cannot be saved', async () => {
    status = { ...STATUS, signed_in: true }
    reply('settings_get', () => ({ ...SETTINGS, publik: { sign_in_offered: true, count_use: false } }))
    reply('settings_set', () =>
      Promise.reject({ code: 'storage', message: 'Parley could not save your settings.', action: null }),
    )
    render(<AiSection />)
    const count = (await screen.findByRole('switch', { name: 'Count my use for publik' })) as HTMLInputElement
    expect(count.checked).toBe(false)
    fireEvent.click(count)
    await waitFor(() => expect(callsOf('settings_set')).toHaveLength(1))
    await waitFor(() => expect(count.checked).toBe(false))
    expect(await screen.findByText('Parley could not save your settings.')).toBeInTheDocument()
  })

  it('signing in from the dialog closes it and shows the new status', async () => {
    reply('publik_sign_in_start', () => {
      status = { ...STATUS, signed_in: true }
      return { state: 'signed_in', message: null }
    })
    render(<AiSection />)
    fireEvent.click(await screen.findByRole('button', { name: 'Sign in with publik' }))
    const dialog = await screen.findByRole('dialog', { name: 'Sign in with publik' })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Sign in with publik' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(await screen.findByText('Signed in with publik.')).toBeInTheDocument()
    expect(callsOf('ai_status')).toContainEqual({ refresh: false })
  })
})
