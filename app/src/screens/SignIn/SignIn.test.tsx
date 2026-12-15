// Sign in with publik on its own (docs/modules/21-publik-sign-in.md, UI and Messages; ADR-0018):
// the gate and the Settings dialog body. The bridge answers from a table. One press makes one
// publik_sign_in_start, which answers when publik's page, shown inside the app by the core, has
// closed; nothing is polled.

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
const LEAD = 'This app uses your publik account. Click Sign in with publik and sign in here. No browser opens.'
const DISCLOSURE =
  "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time."
const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'
const WAITING = 'You are not signed in yet. Click Sign in with publik to try again.'
const UNREACHABLE = 'publik is not reachable. Check your connection.'
const NO_TOKEN = 'This build has no publik API app token.'

const step = (state: SignInStep['state'], message: string | null = null): SignInStep => ({ state, message })

function answer(command: string, value: unknown) {
  bridge.answers.set(command, () => value)
}

function count(command: string): number {
  return bridge.calls.filter((called) => called === command).length
}

/** Lets pending answers settle. */
async function settle() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0)
  })
}

async function press(name: string, container: HTMLElement = document.body) {
  fireEvent.click(within(container).getByRole('button', { name }))
  await settle()
}

beforeEach(() => {
  vi.useFakeTimers()
  bridge.calls.length = 0
  bridge.answers.clear()
  answer('publik_sign_in_start', step('waiting'))
  answer('publik_sign_in_check', step('waiting'))
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('The gate', () => {
  it('is a main region named Sign in with publik with the Messages and sends nothing by itself', async () => {
    render(<SignIn onDone={vi.fn()} />)
    const main = screen.getByRole('main', { name: TITLE })
    expect(within(main).getByRole('heading', { level: 1, name: TITLE })).toBeInTheDocument()
    expect(within(main).getByText(LEAD)).toBeInTheDocument()
    expect(within(main).getByText(DISCLOSURE)).toHaveClass('note')
    expect(within(main).getByText(COUNTING)).toBeInTheDocument()
    expect(within(main).getAllByRole('button').map((b) => b.textContent)).toEqual([TITLE])
    expect(within(main).getByRole('button', { name: TITLE })).toHaveClass('primary')
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000)
    })
    expect(bridge.calls).toEqual([])
  })

  it('has no Use Parley without signing in, and no command for it', async () => {
    render(<SignIn onDone={vi.fn()} />)
    expect(screen.queryByRole('button', { name: SKIP })).toBeNull()
    await press(TITLE)
    expect(screen.queryByRole('button', { name: SKIP })).toBeNull()
    expect(bridge.calls).not.toContain('publik_sign_in_skip')
  })

  it('Esc does nothing on the screen', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    fireEvent.keyDown(document, { key: 'Escape' })
    await settle()
    expect(onDone).not.toHaveBeenCalled()
    expect(bridge.calls).toEqual([])
    expect(screen.getByRole('main', { name: TITLE })).toBeInTheDocument()
  })
})

describe('Sign in with publik', () => {
  it('one press is one publik_sign_in_start; signed in goes on, and nothing is polled', async () => {
    answer('publik_sign_in_start', step('signed_in'))
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    expect(count('publik_sign_in_start')).toBe(1)
    expect(onDone).toHaveBeenCalledTimes(1)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000)
    })
    expect(bridge.calls).toEqual(['publik_sign_in_start'])
  })

  it('a window closed before signing in shows the note under the button and keeps the gate', async () => {
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    expect(screen.getByRole('status')).toHaveTextContent(WAITING)
    expect(screen.getByRole('button', { name: TITLE })).toBeEnabled()
    expect(onDone).not.toHaveBeenCalled()
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000)
    })
    expect(count('publik_sign_in_check')).toBe(0)
    expect(count('publik_sign_in_start')).toBe(1)

    answer('publik_sign_in_start', step('signed_in'))
    await press(TITLE)
    expect(count('publik_sign_in_start')).toBe(2)
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('the button waits while publik\'s page is open', async () => {
    let finish: (value: SignInStep) => void = () => {}
    bridge.answers.set('publik_sign_in_start', () => new Promise<SignInStep>((resolve) => (finish = resolve)))
    const onDone = vi.fn()
    render(<SignIn onDone={onDone} />)
    await press(TITLE)
    expect(screen.getByRole('button', { name: TITLE })).toBeDisabled()
    await act(async () => finish(step('signed_in')))
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('unreachable shows the message with Retry only, and tries nothing by itself', async () => {
    answer('publik_sign_in_start', step('unreachable', UNREACHABLE))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent(UNREACHABLE)
    expect(screen.queryByRole('button', { name: TITLE })).toBeNull()
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Retry'])
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000)
    })
    expect(count('publik_sign_in_start')).toBe(1)

    answer('publik_sign_in_start', step('waiting'))
    await press('Retry')
    expect(count('publik_sign_in_start')).toBe(2)
    expect(screen.queryByRole('alert')).toBeNull()
    expect(screen.getByRole('status')).toHaveTextContent(WAITING)
  })

  it("an error answer shows publik's message with Retry", async () => {
    answer('publik_sign_in_start', step('failed', 'publik answered 500. Try again later.'))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent('publik answered 500. Try again later.')
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: SKIP })).toBeNull()
  })

  it('a build without an app token shows its message with Retry and no way past', async () => {
    answer('publik_sign_in_start', step('failed', NO_TOKEN))
    render(<SignIn onDone={vi.fn()} />)
    await press(TITLE)
    expect(screen.getByRole('alert')).toHaveTextContent(NO_TOKEN)
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Retry'])
  })

  it('an answer that arrives after the screen was left is dropped', async () => {
    let finish: (value: SignInStep) => void = () => {}
    bridge.answers.set('publik_sign_in_start', () => new Promise<SignInStep>((resolve) => (finish = resolve)))
    const onDone = vi.fn()
    const view = render(<SignIn onDone={onDone} />)
    await press(TITLE)
    view.unmount()
    await act(async () => finish(step('signed_in')))
    expect(onDone).not.toHaveBeenCalled()
  })
})

describe('The Settings dialog', () => {
  it('has the same sign-in with Not now, and no way past it either', async () => {
    const onDone = vi.fn()
    render(<SignInDialog onDone={onDone} onClose={vi.fn()} />)
    const dialog = screen.getByRole('dialog', { name: TITLE })
    expect(within(dialog).getByText(LEAD)).toBeInTheDocument()
    expect(within(dialog).getByText(DISCLOSURE)).toBeInTheDocument()
    expect(within(dialog).getByText(COUNTING)).toBeInTheDocument()
    expect(within(dialog).queryByRole('button', { name: SKIP })).toBeNull()
    expect(within(dialog).getByRole('button', { name: 'Not now' })).toBeInTheDocument()
    answer('publik_sign_in_start', step('signed_in'))
    await press(TITLE, dialog)
    expect(onDone).toHaveBeenCalledTimes(1)
  })

  it('Not now closes it', async () => {
    const onClose = vi.fn()
    render(<SignInDialog onDone={vi.fn()} onClose={onClose} />)
    const dialog = screen.getByRole('dialog', { name: TITLE })
    await press(TITLE, dialog)
    expect(within(dialog).getByRole('status')).toHaveTextContent(WAITING)
    fireEvent.click(within(dialog).getByRole('button', { name: 'Not now' }))
    expect(onClose).toHaveBeenCalledTimes(1)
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
