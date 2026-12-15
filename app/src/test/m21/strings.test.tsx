// Module 21 Messages and acceptance test 20 (docs/modules/21-publik-sign-in.md): every interface
// string of Sign in with publik is in app/src/strings/en.json word for word, the disclosure the
// screen shows is the reference module's, and commands.ts lists the three new commands at the end
// of its 56.

import { describe, expect, it } from 'vitest'
import { COMMANDS } from '../../api/commands'
import en from '../../strings/en.json'

const strings: Record<string, string> = en

/** `DISCLOSURE` of the publik API reference module, word for word. */
const DISCLOSURE =
  "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time."

/** The spec's Messages that live in en.json (the ones marked core come from Rust). */
const MESSAGES = [
  'Sign in with publik',
  'This app uses your publik account. Click Sign in with publik and sign in here. No browser opens.',
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.',
  'You are not signed in yet. Click Sign in with publik to try again.',
  'Retry',
  'Not signed in.',
  'Signed in with publik.',
  'Count my use for publik',
  'Tells publik when you open Parley and every 30 minutes while you use it. No computer name is sent.',
  'Not now',
]

describe('Sign in with publik strings (Messages)', () => {
  it('holds every interface string of the spec word for word', () => {
    const values = new Set(Object.values(strings))
    expect(MESSAGES.filter((text) => !values.has(text))).toEqual([])
  })

  it('keeps the reference DISCLOSURE the screen shows', () => {
    expect(Object.values(strings)).toContain(DISCLOSURE)
    expect(strings['ai.setup.disclosure']).toBe(DISCLOSURE)
  })

  it('talks in dollars in the new strings (copy rule)', () => {
    // Built from parts, so this file does not quote the phrases it looks for.
    const banned = [
      ['publik', 'credits'],
      ['in', 'credits'],
      ['gemini', 'credit'],
      ['chatgpt', 'credit'],
      ['openai', 'api'],
    ].map((words) => words.join(' '))
    const found = Object.values(strings).filter((text) =>
      banned.some((phrase) => text.toLowerCase().includes(phrase)),
    )
    expect(found).toEqual([])
  })
})

describe('Strings that must be gone (ADR-0018)', () => {
  it('has no Use Parley without signing in, and nothing about signing in in the browser', () => {
    const values = Object.values(strings)
    expect(values.filter((text) => text.includes('without signing in'))).toEqual([])
    expect(values.filter((text) => text.includes('in your browser'))).toEqual([])
  })

  it('holds the 402 words of publik (Get a plan, why and features) word for word', () => {
    const values = new Set(Object.values(strings))
    for (const text of ['Get a plan', 'Why you may need credit', 'Credit powers these features:']) {
      expect(values.has(text), text).toBe(true)
    }
  })
})

describe('Commands (acceptance test 20)', () => {
  // Later modules append their commands after these three.
  it('commands.ts lists the three sign-in commands as names 54 to 56', () => {
    expect(COMMANDS.length).toBeGreaterThanOrEqual(56)
    expect(COMMANDS.slice(53, 56)).toEqual(['publik_sign_in_start', 'publik_sign_in_check', 'publik_get_plan'])
    expect(new Set(COMMANDS).size).toBe(COMMANDS.length)
  })
})
