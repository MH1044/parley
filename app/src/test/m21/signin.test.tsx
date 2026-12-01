// Module 21 UI acceptance tests 16 to 18 (docs/modules/21-publik-sign-in.md, UI and Messages): the
// first-launch screen Sign in with publik, its way past (Use Parley without signing in), and the
// sign-in with its checks every 3 seconds, the 10-minute limit and the failures. The app is
// rendered whole; the Tauri bridge answers from a table of the spec's result shapes (`Launch` with
// `sign_in`, `SignInStep`), every element is found by the roles and visible text the spec gives,
// and the checks run on fake timers.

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
const LEAD =
  "Sign in with your publik account to use publik API for Parley's AI features whenever you want them. Parley works without an account, also offline."
const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'
const SKIP = 'Use Parley without signing in'
const WAITING = 'Waiting for you to sign in in your browser.'
const TIMEOUT = 'No sign-in after 10 minutes. Press Sign in with publik to try again.'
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
  reply('publik_sign_in_skip', () => null)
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

beforeEach(() => {
  answerDefaults()
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  cleanup()
})

// ---- acceptance test 16: the first-launch screen ----------------------------------------------

describe('First-launch screen (acceptance test 16)', () => {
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
    const skip = button(SKIP, main)
    expect(signIn).toHaveClass('primary')
    expect(skip).not.toHaveClass('primary')
    expectInOrder([heading, lead, disclosure, counting, signIn, skip])

    expect(screen.queryByRole('heading', { name: WELCOME })).toBeNull()
    expectNoDialog()
    expect(signInAndConsentCalls(), 'nothing is sent until a button is pressed').toEqual([])
  })

  it('sign_in true with a course started still shows the screen first', async () => {
    reply('app_start', () => FIRST_LAUNCH_ONBOARDED)
    const main = await openScreen()
    expect(button(SIGN_IN, main)).toBeInTheDocument()
    expect(hasText('4 day streak')).toBe(false)
    expect(callsOf('path_get')).toHaveLength(0)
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
  ])('sign_in %s opens onboarding as before', async (_label, launch) => {
    reply('app_start', () => launch)
    render(<App />)
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    noSignInScreen()
    expect(signInAndConsentCalls()).toEqual([])
  })

  it.each([
    ['false', { onboarded: true, active_course: 'es', notice: null, sign_in: false }],
    ['missing', { onboarded: true, active_course: 'es', notice: null }],
  ])('sign_in %s with a course started opens the path as before', async (_label, launch) => {
    reply('app_start', () => launch)
    render(<App />)
    await expectText('4 day streak')
    noSignInScreen()
    expect(signInAndConsentCalls()).toEqual([])
  })
})

// ---- acceptance test 17: Use Parley without signing in -----------------------------------------

describe('Use Parley without signing in (acceptance test 17, invariant I12)', () => {
  it('calls publik_sign_in_skip and nothing else, then opens onboarding, with no consent dialog', async () => {
    const main = await openScreen()
    expectNoDialog()
    const before = fake.calls.length
    fireEvent.click(button(SKIP, main))
    await screen.findByRole('heading', { name: WELCOME, level: 1 })
    expect(commandsSince(before)).toEqual(['publik_sign_in_skip'])
    expect(callsOf('publik_sign_in_skip')).toEqual([{}])
    noSignInScreen()
    expectNoDialog()

    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    await screen.findByRole('heading', { name: 'Choose a language', level: 1 })
    expectNoDialog()
    expect(signInAndConsentCalls()).toEqual(['publik_sign_in_skip'])
  })

  it('with a course started it opens the path, with no consent dialog', async () => {
    reply('app_start', () => FIRST_LAUNCH_ONBOARDED)
    const main = await openScreen()
    const before = fake.calls.length
    fireEvent.click(button(SKIP, main))
    await expectText('4 day streak')
    expect(commandsSince(before)[0]).toBe('publik_sign_in_skip')
    expect(signInAndConsentCalls(before)).toEqual(['publik_sign_in_skip'])
    noSignInScreen()
    expectNoDialog()
  })
})

// ---- acceptance test 18: Sign in with publik ---------------------------------------------------

describe('Sign in with publik (acceptance test 18)', () => {
  it('calls publik_sign_in_start, shows the waiting note under the buttons and checks every 3 seconds', async () => {
    const opened = vi.spyOn(window, 'open').mockImplementation(() => null)
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    expect(callsOf('publik_sign_in_start')).toEqual([{}])
    expect(hasText(WAITING, main)).toBe(true)
    // Both buttons stay, and the note is under them.
    const signIn = button(SIGN_IN, main)
    const skip = button(SKIP, main)
    expectInOrder([signIn, skip, exactly(WAITING, main)])
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)

    await elapse(2_900)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
    await elapse(200)
    expect(callsOf('publik_sign_in_check')).toEqual([{}])
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(3)
    expect(hasText(WAITING, main)).toBe(true)

    // The page opens from Rust: the web view opens no URL of its own.
    expect(opened).not.toHaveBeenCalled()
    expect(callsOf('ai_open_link')).toHaveLength(0)
    expect(callsOf('publik_sign_in_skip')).toHaveLength(0)
    expectNoDialog()
  })

  it('signed_in stops the checks and opens onboarding', async () => {
    replyInTurn('publik_sign_in_check', [WAITING_STEP, SIGNED_IN_STEP])
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    expect(screen.getByRole('heading', { name: WELCOME, level: 1 })).toBeInTheDocument()
    noSignInScreen()
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check'), 'no check after signed_in').toHaveLength(2)
    expectNoDialog()
    expect(signInAndConsentCalls().filter((name) => name.startsWith('ai_consent'))).toEqual([])
  })

  it('a start that answers signed_in opens the path of a started course, with no check', async () => {
    reply('app_start', () => FIRST_LAUNCH_ONBOARDED)
    reply('publik_sign_in_start', () => SIGNED_IN_STEP)
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(9_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
    vi.useRealTimers()
    await expectText('4 day streak')
    noSignInScreen()
    expectNoDialog()
  })

  it('200 waiting checks stop with the timeout note, and Sign in with publik starts again', async () => {
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(603_000)
    expect(callsOf('publik_sign_in_check'), 'at most 200 checks').toHaveLength(200)
    expect(hasText(TIMEOUT)).toBe(true)
    await elapse(60_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(200)
    expect(callsOf('publik_sign_in_start')).toHaveLength(1)

    await press(button(SIGN_IN))
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(201)
  })

  it('unreachable shows its message with Retry and Use Parley without signing in; Retry starts again', async () => {
    replyInTurn('publik_sign_in_start', [UNREACHABLE_STEP, WAITING_STEP])
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    expect(hasText(UNREACHABLE)).toBe(true)
    expect(button(RETRY)).toBeInTheDocument()
    expect(button(SKIP)).toBeInTheDocument()
    await elapse(15_000)
    expect(callsOf('publik_sign_in_start'), 'nothing is retried by itself').toHaveLength(1)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)

    await press(button(RETRY))
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
    expect(hasText(WAITING)).toBe(true)
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
  })

  it('a check that finds publik unreachable stops the checks and offers Retry', async () => {
    replyInTurn('publik_sign_in_check', [WAITING_STEP, UNREACHABLE_STEP])
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(6_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    expect(hasText(UNREACHABLE)).toBe(true)
    expect(button(RETRY)).toBeInTheDocument()
    expect(button(SKIP)).toBeInTheDocument()
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check'), 'a failed check stops the checks').toHaveLength(2)
    expect(callsOf('publik_sign_in_start')).toHaveLength(1)

    await press(button(RETRY))
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
  })

  it.each([
    ["publik's error.message", 'The model provider failed.'],
    ['the code when publik gave no message', 'publik answered 500. Try again later.'],
  ])('a failed start shows %s, and no check follows', async (_label, message) => {
    reply('publik_sign_in_start', () => failedStep(message))
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    expect(hasText(message)).toBe(true)
    expect(button(SKIP)).toBeInTheDocument()
    await elapse(15_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
    expect(callsOf('publik_sign_in_start')).toHaveLength(1)
  })

  it('a failed check shows its message and stops the checks', async () => {
    const message = 'publik answered 500. Try again later.'
    replyInTurn('publik_sign_in_check', [WAITING_STEP, failedStep(message)])
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(6_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    expect(hasText(message)).toBe(true)
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    expect(callsOf('publik_sign_in_start')).toHaveLength(1)
  })

  it('a build without an app token shows its message with Use Parley without signing in only', async () => {
    reply('publik_sign_in_start', () => failedStep(NO_TOKEN))
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    expect(hasText(NO_TOKEN)).toBe(true)
    expect(button(SKIP)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: RETRY })).toBeNull()
    await elapse(15_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(0)
  })

  it('Sign in with publik again while waiting opens the page again and restarts the checks on one timer', async () => {
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    await elapse(1_500)
    // 4.6 s after the first press: the checks start again from here.
    await press(button(SIGN_IN, main))
    expect(callsOf('publik_sign_in_start')).toHaveLength(2)
    expect(hasText(WAITING, main)).toBe(true)
    await elapse(1_600)
    expect(callsOf('publik_sign_in_check'), 'the earlier timer is gone').toHaveLength(1)
    await elapse(1_500)
    expect(callsOf('publik_sign_in_check')).toHaveLength(2)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check'), 'one timer: one check every 3 s').toHaveLength(3)
    await elapse(3_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(4)
  })

  it('leaving the screen with Use Parley without signing in stops the checks', async () => {
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    await press(button(SKIP, main))
    expect(callsOf('publik_sign_in_skip')).toEqual([{}])
    expect(screen.getByRole('heading', { name: WELCOME, level: 1 })).toBeInTheDocument()
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check'), 'no check once the screen is left').toHaveLength(1)
  })

  it('the timer is cleared when the screen goes away', async () => {
    const main = await openScreen()
    vi.useFakeTimers()
    await press(button(SIGN_IN, main))
    await elapse(3_100)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
    cleanup()
    await elapse(30_000)
    expect(callsOf('publik_sign_in_check')).toHaveLength(1)
  })
})
