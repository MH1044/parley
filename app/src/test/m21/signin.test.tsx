// Module 21 UI acceptance tests 16 to 18 (docs/modules/21-publik-sign-in.md, UI and Messages;
// ADR-0018): the gate Sign in with publik at every launch until signed in, with no way past it, and
// the sign-in that shows publik's page inside the app (one command, which answers when that window
// has closed) and its failures. The app is rendered whole; the Tauri bridge answers from a table
// of the spec's result shapes (`Launch` with `sign_in`, `SignInStep`), and every element is found
// by the roles and visible text the spec gives.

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
const LEAD = 'This app uses your publik account. Click Sign in with publik and sign in here. No browser opens.'
const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'
const SKIP = 'Use Parley without signing in'
const WAITING = 'You are not signed in yet. Click Sign in with publik to try again.'
const UNREACHABLE = 'publik is not reachable. Check your connection.'
const NO_TOKEN = 'This build has no publik API app token.'
const RETRY = 'Retry'
/** `DISCLOSURE` of the publik API reference module, word for word. */
const DISCLOSURE =
  "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time."
const WELCOME = 'Welcome to Parley'

// ---- the spec's result shapes -------------------------------------------------------------------

const WAITING_STEP = { state: 'waiting', message: null }
const SIGNED_IN_STEP = { state: 'signed_in', message: null }
const UNREACHABLE_STEP = { state: 'unreachable', message: UNREACHABLE }
const failedStep = (message: string | null) => ({ state: 'failed', message })

const FIRST_LAUNCH = { onboarded: false, active_course: null, notice: null, sign_in: true }
const FIRST_LAUNCH_ONBOARDED = { onboarded: true, active_course: 'es', notice: null, sign_in: true }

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
  publik: { sign_in_offered: false, count_use: true },
  update_check: true,
}

const COURSES = [
  { lang: 'es', name: 'Spanish', started: false, active: false, placement_done: false, cefr_estimate: null, skills: 8 },
  { lang: 'fr', name: 'French', started: false, active: false, placement_done: false, cefr_estimate: null, skills: 8 },
  { lang: 'de', name: 'German', started: false, active: false, placement_done: false, cefr_estimate: null, skills: 8 },
]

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

/** The names of the commands called since `fake.calls` had `from` entries. */
function commandsSince(from: number): string[] {
  return fake.calls.slice(from).map((call) => call.command)
}

/** The sign-in and consent commands called so far. */
function signInAndConsentCalls(from = 0): string[] {
  return commandsSince(from).filter((name) => name.startsWith('publik_') || name.startsWith('ai_consent'))
}

function answerDefaults() {
  fake.answers.clear()
  fake.calls.length = 0
  fake.listeners.clear()
  reply('app_start', () => FIRST_LAUNCH)
  reply('app_info', () => ({ version: '9.9.9', data_dir: 'parley-data-folder' }))
  reply('settings_get', () => SETTINGS)
  reply('settings_set', (args) => ({ ...SETTINGS, ...(args.patch as Record<string, unknown>) }))
  reply('course_list', () => COURSES)
  reply('path_get', () => PATH)
  reply('stats_get', () => ({ lang: 'es', empty: true, streak: 0, freezes: 0, days: [] }))
  reply('ai_status', () => STATUS_UNSET)
  reply('ai_consent_decline', () => STATUS_UNSET)
  reply('publik_sign_in_start', () => WAITING_STEP)
  reply('publik_sign_in_check', () => WAITING_STEP)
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

async function expectText(text: string, container: HTMLElement = document.body) {
  await waitFor(() => expect(hasText(text, container), `the text: ${text}`).toBe(true))
}

/** Each element comes after the one before it in the page. */
function expectInOrder(elements: (Element | undefined)[]) {
  for (let i = 1; i < elements.length; i++) {
    const before = elements[i - 1]
    const after = elements[i]
    expect(before, `element ${i - 1}`).toBeDefined()
    expect(after, `element ${i}`).toBeDefined()
    expect(
      (before as Element).compareDocumentPosition(after as Element) & Node.DOCUMENT_POSITION_FOLLOWING,
      `element ${i} comes after element ${i - 1}`,
    ).toBeTruthy()
  }
}

/** The first-launch screen: the `<main>` named Sign in with publik. */
function signInScreen(): Promise<HTMLElement> {
  return screen.findByRole('main', { name: SIGN_IN })
}

function noSignInScreen() {
  expect(screen.queryByRole('main', { name: SIGN_IN })).toBeNull()
}

function expectNoDialog() {
  expect(screen.queryByRole('dialog')).toBeNull()
}

function button(name: string, container: HTMLElement = document.body): HTMLElement {
  return within(container).getByRole('button', { name })
}

async function openScreen(): Promise<HTMLElement> {
  render(<App />)
  return signInScreen()
}

beforeEach(() => {
  answerDefaults()
})

afterEach(() => {
  vi.restoreAllMocks()
  cleanup()
})

// ---- acceptance test 16: the gate ----------------------------------------------------------------

describe('The gate (acceptance test 16)', () => {
  it('sign_in true shows Sign in with publik with the exact Messages, before onboarding', async () => {
    const main = await openScreen()
    const heading = within(main).getByRole('heading', { name: SIGN_IN })
    await waitFor(() => expect(exactly(LEAD, main), LEAD).toBeDefined())
    const lead = exactly(LEAD, main)
    const disclosure = exactly(DISCLOSURE, main)
    const counting = exactly(COUNTING, main)
    expect(disclosure, 'DISCLOSURE, verbatim').toBeDefined()
    expect(counting, 'the counting line').toBeDefined()
    const signIn = button(SIGN_IN, main)
    expect(signIn).toHaveClass('primary')
    expectInOrder([heading, lead, disclosure, counting, signIn])

    expect(screen.queryByRole('heading', { name: WELCOME })).toBeNull()
    expectNoDialog()
    expect(signInAndConsentCalls(), 'nothing is sent until the button is pressed').toEqual([])
  })

  it('has no way past it: no Use Parley without signing in, on the first launch or with a course started', async () => {
    for (const launch of [FIRST_LAUNCH, FIRST_LAUNCH_ONBOARDED]) {
      reply('app_start', () => launch)
      const main = await openScreen()
      expect(within(main).queryByRole('button', { name: SKIP })).toBeNull()
      expect(hasText(SKIP)).toBe(false)
      expect(within(main).getAllByRole('button').map((b) => b.textContent)).toEqual([SIGN_IN])
      expect(callsOf('path_get')).toHaveLength(0)
      expect(hasText('4 days')).toBe(false)
      cleanup()
    }
    expect(fake.calls.map((call) => call.command)).not.toContain('publik_sign_in_skip')
  })

  it('is shown at every launch until signed in: a second launch of an unsigned install shows it again', async () => {
    await openScreen()
    cleanup()
    const main = await openScreen()
    expect(button(SIGN_IN, main)).toBeInTheDocument()
    expect(callsOf('app_start')).toHaveLength(2)
    expect(signInAndConsentCalls()).toEqual([])
  })

  it('Esc does nothing on the screen', async () => {
    const main = await openScreen()
    const before = fake.calls.length
    fireEvent.keyDown(window, { key: 'Escape' })
    fireEvent.keyDown(button(SIGN_IN, main), { key: 'Escape' })
    expect(screen.getByRole('main', { name: SIGN_IN })).toBe(main)
    expect(commandsSince(before)).toEqual([])
    expect(screen.queryByRole('heading', { name: WELCOME })).toBeNull()
  })

  it.each([
    ['false', { onboarded: false, active_course: null, notice: null, sign_in: false }],
    ['missing', { onboarded: false, active_course: null, notice: null }],
  ])('sign_in %s (a signed-in install) opens onboarding with no network call', async (_label, launch) => {
    reply('app_start', () => launch)
    render(<App />)
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    noSignInScreen()
    expect(signInAndConsentCalls()).toEqual([])
  })

  it.each([
    ['false', { onboarded: true, active_course: 'es', notice: null, sign_in: false }],
    ['missing', { onboarded: true, active_course: 'es', notice: null }],
  ])('sign_in %s with a course started opens the path with no network call', async (_label, launch) => {
    reply('app_start', () => launch)
    render(<App />)
    await expectText('4 days')
    noSignInScreen()
    expect(signInAndConsentCalls()).toEqual([])
  })
})

// ---- acceptance test 18: Sign in with publik, inside the app --------------------------------------

describe('Sign in with publik (acceptance test 18)', () => {
  it('calls publik_sign_in_start once and nothing else: the page is shown inside the app by the core', async () => {
    const opened = vi.spyOn(window, 'open').mockImplementation(() => null)
    let finish: (step: unknown) => void = () => {}
    reply('publik_sign_in_start', () => new Promise((resolve) => (finish = resolve)))
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(callsOf('publik_sign_in_start')).toEqual([{}]))
    // While the window is open the button waits; no check and no link is asked for.
    expect(button(SIGN_IN, main)).toBeDisabled()
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
    expect(callsOf('ai_open_link')).toHaveLength(0)
    expect(opened).not.toHaveBeenCalled()

    await act(async () => finish(SIGNED_IN_STEP))
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    noSignInScreen()
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
    expectNoDialog()
    expect(signInAndConsentCalls()).toEqual(['publik_sign_in_start'])
  })

  it('signed_in with a course started opens the path', async () => {
    reply('app_start', () => FIRST_LAUNCH_ONBOARDED)
    reply('publik_sign_in_start', () => SIGNED_IN_STEP)
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await expectText('4 days')
    noSignInScreen()
    expectNoDialog()
  })

  it('a window closed before signing in keeps the gate, says so, and Sign in with publik tries again', async () => {
    replyInTurn('publik_sign_in_start', [WAITING_STEP, SIGNED_IN_STEP])
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(hasText(WAITING)).toBe(true))
    expect(button(SIGN_IN, main)).toBeEnabled()
    expect(within(main).queryByRole('button', { name: SKIP })).toBeNull()
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)

    fireEvent.click(button(SIGN_IN, main))
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
  })

  it('unreachable shows publik is not reachable with Retry only, tries nothing by itself, and Retry starts again', async () => {
    replyInTurn('publik_sign_in_start', [UNREACHABLE_STEP, SIGNED_IN_STEP])
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(hasText(UNREACHABLE)).toBe(true))
    expect(screen.getByRole('alert')).toHaveTextContent(UNREACHABLE)
    expect(within(main).getAllByRole('button').map((b) => b.textContent)).toEqual([RETRY])
    expect(within(main).queryByRole('button', { name: SIGN_IN })).toBeNull()
    expect(within(main).queryByRole('button', { name: SKIP })).toBeNull()
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(callsOf('publik_sign_in_start'), 'nothing is retried by itself').toHaveLength(1)

    fireEvent.click(button(RETRY, main))
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
  })

  it.each([
    ["publik's error.message", 'The model provider failed.'],
    ['the code when publik gave no message', 'publik answered 500. Try again later.'],
    ['the missing sign-in page', 'publik did not give a sign-in page. Try again later.'],
  ])('a failed start shows %s with Retry and no way past', async (_label, message) => {
    reply('publik_sign_in_start', () => failedStep(message))
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(hasText(message)).toBe(true))
    expect(button(RETRY, main)).toBeInTheDocument()
    expect(within(main).queryByRole('button', { name: SKIP })).toBeNull()
    expect(callsOf('publik_sign_in_start')).toHaveLength(1)
  })

  it('a build without an app token shows its message with Retry, and still no way past', async () => {
    reply('publik_sign_in_start', () => failedStep(NO_TOKEN))
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(hasText(NO_TOKEN)).toBe(true))
    expect(within(main).getAllByRole('button').map((b) => b.textContent)).toEqual([RETRY])
  })

  it('a command that rejects shows its message and keeps the gate', async () => {
    reply('publik_sign_in_start', () =>
      Promise.reject({ code: 'provider_error', message: 'Parley could not finish that AI request.', action: null }),
    )
    const main = await openScreen()
    fireEvent.click(button(SIGN_IN, main))
    await waitFor(() => expect(hasText('Parley could not finish that AI request.')).toBe(true))
    expect(within(main).queryByRole('button', { name: SKIP })).toBeNull()
  })
})
