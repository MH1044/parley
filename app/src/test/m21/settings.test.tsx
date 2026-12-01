// Module 21 UI acceptance test 19 (docs/modules/21-publik-sign-in.md, Scope 6, UI and Messages):
// the publik account block at the top of Settings > AI, the sign-in as a dialog there (no way past
// it, Not now), the switch Count my use for publik written through settings_set, and the counting
// line on module 06's first-run card. The app is rendered whole; the Tauri bridge answers from a
// table of the spec's result shapes (AiStatus with `signed_in`, SignInStep), and every element is
// found by the roles and visible text the spec gives. The checks run on fake timers.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

type Args = Record<string, unknown>

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
  /** The handlers `listen` registered, by event name, until they unlisten. */
  listeners: new Map<string, ((event: { event: string; id: number; payload: unknown }) => void)[]>(),
}))

// Every command answers from `fake.answers`; arguments are recorded as the web view sends them.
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

// Every handler is kept, so a test can deliver an event the core would emit.
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (event: string, handler: (event: { event: string; id: number; payload: unknown }) => void) => {
    fake.listeners.set(event, [...(fake.listeners.get(event) ?? []), handler])
    return () => {
      fake.listeners.set(
        event,
        (fake.listeners.get(event) ?? []).filter((kept) => kept !== handler),
      )
    }
  }),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import App from '../../App'

// ---- the spec's texts (Messages) ----------------------------------------------------------------

const SIGN_IN = 'Sign in with publik'
const SKIP = 'Use Parley without signing in'
const NOT_NOW = 'Not now'
const NOT_SIGNED_IN = 'Not signed in.'
const SIGNED_IN = 'Signed in with publik.'
const COUNT_USE = 'Count my use for publik'
const COUNT_HELP =
  'Tells publik when you open Parley and every 30 minutes while you use it. No computer name is sent.'
const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'
const WAITING = 'Waiting for you to sign in in your browser.'
/** `DISCLOSURE` of the publik API reference module, word for word. */
const DISCLOSURE =
  "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time."
const FRESH_LINE = '$0.00 · link this computer for $0.05 of free use'
const COST = 'A typical use costs about $0.01 on publik-balanced and $0.001 on publik-fast.'

// ---- the spec's result shapes -------------------------------------------------------------------

const WAITING_STEP = { state: 'waiting', message: null }
const SIGNED_IN_STEP = { state: 'signed_in', message: null }

const STATUS_UNSET = {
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
  signed_in: false,
}

/** Signed in, with no AI provider chosen: consent is still needed (invariant I12). */
const STATUS_SIGNED_IN = { ...STATUS_UNSET, claim_state: 'claimed', signed_in: true }

/** Right after Continue with publik API on a fresh install: the first-run card. */
const STATUS_ANONYMOUS = {
  ...STATUS_UNSET,
  provider: 'publik',
  needs_consent: false,
  claim_state: 'anonymous',
  balance_micros: 0,
  balance_line: FRESH_LINE,
  cost_sentence: COST,
  claim_url: 'https://publikhq.com/claim/5f0c8a52',
  add_credit_url: 'https://publikhq.com/wallet/add-credit',
  top_up_url: 'https://publikhq.com/claim/5f0c8a52?from=wallet',
}

const SETTINGS = {
  schema: 'parley.settings/1',
  active_course: 'es',
  daily_goal_xp: 20,
  accent_leniency: 'lenient',
  answer_input: 'typing',
  desired_retention: 0.9,
  new_items_per_lesson: 5,
  lesson_length: 12,
  audio: {
    voice_source: 'os',
    os_voice: { es: null, fr: null, de: null },
    natural_voice: { es: null, fr: null, de: null },
    slow_speed: 0.75,
    autoplay: true,
  },
  speaking: { enabled: true, transcriber: 'provider', pass_threshold: 0.8, keep_recordings: false },
  ai: {
    provider: 'unset',
    fresh_lessons: true,
    prepare_next_lesson: true,
    stories: true,
    share_device_name: false,
    own_key: { base_url: null, chat_model: null, transcribe_model: null, speech_model: null, speech_voice: null },
    local: { base_url: 'http://localhost:11434/v1', chat_model: null },
  },
  publik: { sign_in_offered: true, count_use: true },
  update_check: true,
}

const PATH = {
  lang: 'es',
  units: [
    {
      id: 'es.a1.u01',
      n: 1,
      title: 'Hello',
      cefr: 'A1',
      skills: [
        {
          id: 'es.a1.u01.s01',
          title: 'Greetings',
          can_do: 'I can say hello and goodbye and ask how someone is.',
          cefr: 'A1',
          state: 'available',
          mastery: 0,
          tested_out: false,
        },
      ],
    },
  ],
  next_skill_id: 'es.a1.u01.s01',
  due: 3,
  streak: 4,
  freezes: 1,
  today_xp: 12,
  goal_xp: 20,
}

// ---- the fake bridge ------------------------------------------------------------------------------

function reply(command: string, answer: (args: Args) => unknown) {
  fake.answers.set(command, answer)
}

/** Answers `command` with each of `answers` in turn; the last one repeats. */
function replyInTurn(command: string, answers: unknown[]) {
  let n = 0
  reply(command, () => answers[Math.min(n++, answers.length - 1)])
}

function callsOf(command: string): Args[] {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

/** The status every AI command answers with; a test changes it to follow its story. */
let aiStatus: Record<string, unknown> = STATUS_UNSET
/** The settings `settings_get` answers with; `settings_set` merges its patch into them. */
let settings: Record<string, unknown> = SETTINGS

/** A settings patch merged one level deep, as the core applies it. */
function merged(base: Record<string, unknown>, patch: Record<string, unknown>): Record<string, unknown> {
  const next: Record<string, unknown> = { ...base }
  for (const [key, value] of Object.entries(patch)) {
    const kept = base[key]
    next[key] =
      value && typeof value === 'object' && kept && typeof kept === 'object'
        ? { ...(kept as Record<string, unknown>), ...(value as Record<string, unknown>) }
        : value
  }
  return next
}

/** Delivers `payload` to every handler registered for `event`, as the core's emit would. */
function emitEvent(event: string, payload: unknown) {
  act(() => {
    for (const handler of fake.listeners.get(event) ?? []) {
      handler({ event, id: 1, payload })
    }
  })
}

function answerDefaults() {
  fake.answers.clear()
  fake.calls.length = 0
  fake.listeners.clear()
  aiStatus = STATUS_UNSET
  settings = SETTINGS
  reply('app_start', () => ({ onboarded: true, active_course: 'es', notice: null, sign_in: false }))
  reply('app_info', () => ({ version: '9.9.9', data_dir: 'parley-data-folder' }))
  reply('settings_get', () => settings)
  reply('settings_set', (args) => {
    settings = merged(settings, args.patch as Record<string, unknown>)
    return settings
  })
  reply('path_get', () => PATH)
  reply('stats_get', () => ({ lang: 'es', empty: true, streak: 0, freezes: 0, days: [] }))
  reply('ai_status', () => aiStatus)
  reply('ai_lesson_checks', () => ({ message: null }))
  reply('ai_consent_decline', () => aiStatus)
  reply('ai_open_link', () => null)
  reply('publik_sign_in_start', () => WAITING_STEP)
  reply('publik_sign_in_check', () => WAITING_STEP)
  reply('publik_sign_in_skip', () => null)
}

// ---- finding things -------------------------------------------------------------------------------

const squash = (text: string | null | undefined) => (text ?? '').replace(/\s+/g, ' ').trim()

/** The innermost elements whose text contains `text`, even when it is split over child elements. */
function textOf(text: string) {
  return (_content: string, element: Element | null): boolean =>
    element !== null &&
    squash(element.textContent).includes(text) &&
    !Array.from(element.children).some((child) => squash(child.textContent).includes(text))
}

/** The element inside `container` whose whole text is exactly `text`, if any (no waiting). */
function exactly(text: string, container: HTMLElement = document.body): HTMLElement | undefined {
  return within(container)
    .queryAllByText(textOf(text))
    .find((element) => squash(element.textContent) === text)
}

function hasText(text: string, container: HTMLElement = document.body): boolean {
  return within(container).queryAllByText(textOf(text)).length > 0
}

async function expectExactText(text: string, container: HTMLElement = document.body) {
  await waitFor(() => expect(exactly(text, container), `an element saying exactly: ${text}`).toBeDefined())
}

/** `later` comes after `earlier` in the page. */
function expectAfter(earlier: Element | undefined, later: Element | undefined) {
  expect(earlier).toBeDefined()
  expect(later).toBeDefined()
  expect(
    (earlier as Element).compareDocumentPosition(later as Element) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
}

/** The buttons and links inside `container` named `name`. */
function controlsNamed(container: HTMLElement, name: string): HTMLElement[] {
  return [
    ...within(container).queryAllByRole('button', { name }),
    ...within(container).queryAllByRole('link', { name }),
  ]
}

/** A click, then the answers it waits for; on fake timers. */
async function press(element: HTMLElement) {
  await act(async () => {
    fireEvent.click(element)
    await vi.advanceTimersByTimeAsync(0)
  })
}

/** `ms` of fake time, in steps of at most 3 s, each step settled before the next. */
async function elapse(ms: number) {
  let left = ms
  while (left > 0) {
    const step = Math.min(left, 3_000)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(step)
    })
    left -= step
  }
}

async function openAiSettings() {
  render(<App />)
  fireEvent.click(await screen.findByRole('button', { name: 'Settings' }))
  await screen.findByRole('heading', { name: 'Settings' })
  fireEvent.click(await screen.findByRole('button', { name: 'AI' }))
  await waitFor(() => expect(callsOf('ai_status')).toContainEqual({ refresh: true }))
}

/** Opens the sign-in dialog from the account block, and starts the sign-in inside it. */
async function startInDialog(): Promise<HTMLElement> {
  await openAiSettings()
  await expectExactText(NOT_SIGNED_IN)
  fireEvent.click(screen.getByRole('button', { name: SIGN_IN }))
  const dialog = await screen.findByRole('dialog')
  vi.useFakeTimers()
  if (callsOf('publik_sign_in_start').length === 0) {
    await press(within(dialog).getByRole('button', { name: SIGN_IN }))
  } else {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0)
    })
  }
  expect(callsOf('publik_sign_in_start')).toEqual([{}])
  return dialog
}

beforeEach(() => {
  answerDefaults()
})

afterEach(() => {
  vi.useRealTimers()
  cleanup()
})

// ---- acceptance test 19: Settings > AI, publik account ------------------------------------------

describe('Settings > AI, publik account (acceptance test 19)', () => {
  it('signed_in false shows Not signed in. and Sign in with publik at the top', async () => {
    await openAiSettings()
    await expectExactText(NOT_SIGNED_IN)
    const signIn = screen.getByRole('button', { name: SIGN_IN })
    const publikHeading = screen.getByRole('heading', { name: 'publik API' })
    expectAfter(exactly(NOT_SIGNED_IN), publikHeading)
    expectAfter(signIn, publikHeading)
    expect(hasText(SIGNED_IN)).toBe(false)
    expect(screen.queryByRole('switch', { name: COUNT_USE })).toBeNull()
    expect(callsOf('publik_sign_in_start'), 'opening Settings sends nothing').toHaveLength(0)
  })

  it('a missing signed_in counts as false', async () => {
    const withoutField: Record<string, unknown> = { ...STATUS_UNSET }
    delete withoutField.signed_in
    aiStatus = withoutField
    await openAiSettings()
    await expectExactText(NOT_SIGNED_IN)
    expect(screen.getByRole('button', { name: SIGN_IN })).toBeInTheDocument()
  })

  it('Sign in with publik opens the sign-in as a dialog without the skip button; Not now closes it and stops the checks', async () => {
    await openAiSettings()
    await expectExactText(NOT_SIGNED_IN)
    fireEvent.click(screen.getByRole('button', { name: SIGN_IN }))
    const dialog = await screen.findByRole('dialog')
    await expectExactText(DISCLOSURE, dialog)
    await expectExactText(COUNTING, dialog)
    expect(within(dialog).getByRole('button', { name: SIGN_IN })).toBeInTheDocument()
    expect(within(dialog).queryByRole('button', { name: SKIP })).toBeNull()
    expect(controlsNamed(dialog, NOT_NOW)).toHaveLength(1)

    vi.useFakeTimers()
    if (callsOf('publik_sign_in_start').length === 0) {
      await press(within(dialog).getByRole('button', { name: SIGN_IN }))
    }
    expect(callsOf('publik_sign_in_start')).toEqual([{}])
    expect(hasText(WAITING, dialog)).toBe(true)
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)

    await press(controlsNamed(dialog, NOT_NOW)[0])
    expect(screen.queryByRole('dialog')).toBeNull()
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check'), 'Not now stops the checks').toHaveLength(2)
    expect(callsOf('publik_sign_in_skip')).toHaveLength(0)
    expect(callsOf('ai_consent_accept')).toHaveLength(0)
  })

  it('signed_in stops the checks; the status it emits shows Signed in with publik. and no consent dialog', async () => {
    replyInTurn('publik_sign_in_check', [WAITING_STEP, SIGNED_IN_STEP])
    await startInDialog()
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    aiStatus = STATUS_SIGNED_IN
    emitEvent('ai://status', STATUS_SIGNED_IN)
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check'), 'no check after signed_in').toHaveLength(2)
    vi.useRealTimers()
    await expectExactText(SIGNED_IN)
    expect(screen.queryByRole('dialog', { name: 'Set up AI features' })).toBeNull()
    expect(callsOf('ai_consent_accept')).toHaveLength(0)
    expect(
      callsOf('settings_set').filter((args) => JSON.stringify(args).includes('provider')),
      'signing in chooses no provider',
    ).toEqual([])
  })

  it('signed_in true shows Signed in with publik. and Count my use for publik, which writes publik.count_use', async () => {
    aiStatus = STATUS_SIGNED_IN
    await openAiSettings()
    await expectExactText(SIGNED_IN)
    expect(hasText(NOT_SIGNED_IN)).toBe(false)
    const toggle = await screen.findByRole('switch', { name: COUNT_USE })
    await waitFor(() => expect(toggle).toBeChecked())
    await expectExactText(COUNT_HELP)
    expectAfter(exactly(SIGNED_IN), screen.getByRole('heading', { name: 'publik API' }))

    fireEvent.click(toggle)
    await waitFor(() => expect(callsOf('settings_set')).toContainEqual({ patch: { publik: { count_use: false } } }))
    await waitFor(() => expect(toggle).not.toBeChecked())
    fireEvent.click(toggle)
    await waitFor(() => expect(callsOf('settings_set')).toContainEqual({ patch: { publik: { count_use: true } } }))
    await waitFor(() => expect(toggle).toBeChecked())
    expect(callsOf('settings_set')).toHaveLength(2)
  })

  it('the switch shows publik.count_use as the settings hold it', async () => {
    aiStatus = STATUS_SIGNED_IN
    settings = merged(SETTINGS, { publik: { count_use: false } })
    await openAiSettings()
    const toggle = await screen.findByRole('switch', { name: COUNT_USE })
    await waitFor(() => expect(toggle).not.toBeChecked())
  })

  it('the first-run card shows the counting line under Sign in with publik', async () => {
    reply('ai_consent_accept', () => {
      aiStatus = STATUS_ANONYMOUS
      return STATUS_ANONYMOUS
    })
    render(<App />)
    fireEvent.click(await screen.findByRole('button', { name: 'Set up AI' }))
    const dialog = await screen.findByRole('dialog', { name: 'Set up AI features' })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Continue with publik API' }))
    await waitFor(() => expect(callsOf('ai_consent_accept')).toHaveLength(1))
    const card = await screen.findByRole('dialog')
    await expectExactText(FRESH_LINE, card)
    await expectExactText(COST, card)
    const signIn = await within(card).findByRole('button', { name: SIGN_IN })
    await expectExactText(COUNTING, card)
    expectAfter(signIn, exactly(COUNTING, card))
    for (const name of ['Use my own key', 'Use a local model', 'Continue']) {
      expect(within(card).getByRole('button', { name })).toBeInTheDocument()
    }
  })
})
