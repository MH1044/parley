// Sign in with publik on its own (docs/modules/21-publik-sign-in.md, UI and Messages): the
// first-launch screen and the Settings dialog body. The bridge answers from a table and the checks
// run on fake timers, so the 3-second spacing, the 200-check limit and every stop are exact.

import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SignInStep } from '../../api/commands'

const bridge = vi.hoisted(() => ({
  calls: [] as string[],
  answers: new Map<string, () => unknown>(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    bridge.calls.push(command)
    const answer = bridge.answers.get(command)
    if (!answer) return Promise.reject({ code: 'not_found', message: `No answer for ${command}.`, action: null })
    return answer()
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}))

import SignIn, { SignInDialog } from './SignIn'

// The spec's Messages, and publik's DISCLOSURE word for word.
const TITLE = 'Sign in with publik'
const SKIP = 'Use Parley without signing in'
const LEAD =
  "Sign in with your publik account to use publik API for Parley's AI features whenever you want them. Parley works without an account, also offline."
const DISCLOSURE =
  "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time."
const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'
const WAITING = 'Waiting for you to sign in in your browser.'
const TIMEOUT = 'No sign-in after 10 minutes. Press Sign in with publik to try again.'
const UNREACHABLE = 'publik is not reachable. Check your connection.'
const NO_TOKEN = 'This build has no publik API app token.'

const step = (state: SignInStep['state'], message: string | null = null): SignInStep => ({ state, message })

function answer(command: string, value: unknown) {
  bridge.answers.set(command, () => value)
}

function count(command: string): number {
  return bridge.calls.filter((called) => called === command).length
}

/** Lets the time pass, with every answer that arrives meanwhile handled. */
async function wait(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

async function press(name: string, container: HTMLElement = document.body) {
  fireEvent.click(within(container).getByRole('button', { name }))
  await wait(0)
}

beforeEach(() => {
  vi.useFakeTimers()
  bridge.calls.length = 0
  bridge.answers.clear()
  answer('publik_sign_in_skip', null)
  answer('publik_sign_in_start', step('waiting'))
  answer('publik_sign_in_check', step('waiting'))
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('The first-launch screen', () => {
  it('is a main region named Sign in with publik with the Messages and sends nothing by itself', async () => {
    render(<SignIn onDone={vi.fn()} />)
    const main = screen.getByRole('main', { name: TITLE })
    expect(within(main).getByRole('heading', { level: 1, name: TITLE })).toBeInTheDocument()
    expect(within(main).getByText(LEAD)).toBeInTheDocument()
    expect(within(main).getByText(DISCLOSURE)).toHaveClass('note')
    expect(within(main).getByText(COUNTING)).toBeInTheDocument()
    const signIn = within(main).getByRole('button', { name: TITLE })
    const skip = within(main).getByRole('button', { name: SKIP })
    expect(signIn).toHaveClass('primary')
    expect(skip).not.toHaveClass('primary')
    expect(signIn.compareDocumentPosition(skip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    await wait(60_000)
    expect(bridge.calls).toEqual([])
  })

  it('Use Parley without signing in calls publik_sign_in_skip and nothing else, then goes on', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(SKIP)
    expect(bridge.calls).toEqual(['publik_sign_in_skip'])
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('goes on even when the answer could not be saved', async () => {
    bridge.answers.set('publik_sign_in_skip', () =>
      Promise.reject({ code: 'storage', message: 'Parley could not save your settings.', action: null }),
    )
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(SKIP)
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('Esc does nothing on the screen', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    fireEvent.keyDown(document, { key: 'Escape' })
    await wait(0)
    expect(onDone).not.toHaveBeenCalled()
    expect(bridge.calls).toEqual([])
    expect(screen.getByRole('main', { name: TITLE })).toBeInTheDocument()
  })
})

describe('Sign in with publik', () => {
  it('waits with the note and both buttons, checks every 3 seconds and goes on once signed in', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    expect(count('publik_sign_in_start')).toBe(1)
    expect(screen.getByRole('status')).toHaveTextContent(WAITING)
    expect(screen.getByRole('button', { name: TITLE })).toBeEnabled()
    expect(screen.getByRole('button', { name: SKIP })).toBeEnabled()

    await wait(2_999)
    expect(count('publik_sign_in_check')).toBe(0)
    await wait(1)
    expect(count('publik_sign_in_check')).toBe(1)
    await wait(3_000)
    expect(count('publik_sign_in_check')).toBe(2)
    expect(onDone).not.toHaveBeenCalled()

    answer('publik_sign_in_check', step('signed_in'))
    await wait(3_000)
    expect(count('publik_sign_in_check')).toBe(3)
    expect(onDone).toHaveBeenCalledTimes(1)
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(3)
    expect(bridge.calls).not.toContain('publik_sign_in_skip')
  })

  it('an install already signed in goes on at once, with no check', async () => {
    answer('publik_sign_in_start', step('signed_in'))
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    expect(onDone).toHaveBeenCalledTimes(1)
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(0)
  })

  it('stops after 200 waiting checks with the timeout note', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    await wait(200 * 3_000)
    expect(count('publik_sign_in_check')).toBe(200)
    expect(screen.getByRole('status')).toHaveTextContent(TIMEOUT)
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(200)
    expect(onDone).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: TITLE })).toBeEnabled()
  })

  it('pressed again while waiting, it starts over: the next check is 3 seconds after the new answer', async () => {
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    await wait(3_000)
    expect(count('publik_sign_in_check')).toBe(1)
    await wait(1_500)
    await press(TITLE)
    expect(count('publik_sign_in_start')).toBe(2)
    expect(screen.getByRole('status')).toHaveTextContent(WAITING)
    await wait(1_500)
    expect(count('publik_sign_in_check')).toBe(1)
    await wait(1_500)
    expect(count('publik_sign_in_check')).toBe(2)
  })

  it('unreachable shows the message with Retry and Use Parley without signing in, and tries nothing by itself', async () => {
    answer('publik_sign_in_start', step('unreachable', UNREACHABLE))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent(UNREACHABLE)
    expect(screen.queryByRole('button', { name: TITLE })).toBeNull()
    expect(screen.getByRole('button', { name: SKIP })).toBeInTheDocument()
    await wait(60_000)
    expect(count('publik_sign_in_start')).toBe(1)
    expect(count('publik_sign_in_check')).toBe(0)

    answer('publik_sign_in_start', step('waiting'))
    await press('Retry')
    expect(count('publik_sign_in_start')).toBe(2)
    expect(screen.queryByRole('alert')).toBeNull()
    expect(screen.getByRole('status')).toHaveTextContent(WAITING)
  })

  it('a check that fails stops the checks and is not retried', async () => {
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    answer('publik_sign_in_check', step('unreachable', UNREACHABLE))
    await wait(3_000)
    expect(count('publik_sign_in_check')).toBe(1)
    expect(screen.getByRole('alert')).toHaveTextContent(UNREACHABLE)
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument()
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(1)
  })

  it("an error answer shows publik's message and keeps Sign in with publik", async () => {
    answer('publik_sign_in_start', step('failed', 'publik answered 500. Try again later.'))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent('publik answered 500. Try again later.')
    expect(screen.getByRole('button', { name: TITLE })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: SKIP })).toBeInTheDocument()
  })

  it('a build without an app token leaves only Use Parley without signing in', async () => {
    answer('publik_sign_in_start', step('failed', NO_TOKEN))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent(NO_TOKEN)
    const buttons = screen.getAllByRole('button').map((button) => button.textContent)
    expect(buttons).toEqual([SKIP])
  })

  it('leaving the screen stops the checks', async () => {
    const view = render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    await wait(3_000)
    expect(count('publik_sign_in_check')).toBe(1)
    view.unmount()
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(1)
  })
})

describe('The Settings dialog', () => {
  it('has the same sign-in with Not now in place of Use Parley without signing in', async () => {
    const onDone = vi.fn()
    render(<SignInDialog onDone={onDone} onClose={vi.fn()} />)
    const dialog = screen.getByRole('dialog', { name: TITLE })
    expect(within(dialog).getByText(LEAD)).toBeInTheDocument()
    expect(within(dialog).getByText(DISCLOSURE)).toBeInTheDocument()
    expect(within(dialog).getByText(COUNTING)).toBeInTheDocument()
    expect(within(dialog).queryByRole('button', { name: SKIP })).toBeNull()
    expect(within(dialog).getByRole('button', { name: 'Not now' })).toBeInTheDocument()
    await press(TITLE, dialog)
    answer('publik_sign_in_check', step('signed_in'))
    await wait(3_000)
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('Not now closes it and stops the checks', async () => {
    const onClose = vi.fn()
    render(<SignInDialog onDone={vi.fn()} onClose={onClose} />)
    const dialog = screen.getByRole('dialog', { name: TITLE })
    await press(TITLE, dialog)
    expect(within(dialog).getByRole('status')).toHaveTextContent(WAITING)
    fireEvent.click(within(dialog).getByRole('button', { name: 'Not now' }))
    expect(onClose).toHaveBeenCalledTimes(1)
    await wait(60_000)
    expect(count('publik_sign_in_check')).toBe(0)
  })

  it('Esc closes it as Not now does', async () => {
    const onClose = vi.fn()
    render(<SignInDialog onDone={vi.fn()} onClose={onClose} />)
    fireEvent.keyDown(document, { key: 'Escape' })
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(bridge.calls).toEqual([])
  })
})
