// Module 04 acceptance test 16, the launch smoke test: the debug build starts and shows the
// Welcome text within 20 s. A fresh profile opens on Sign in with publik first (module 21): the
// test presses Use Parley without signing in, which sends nothing, and the Welcome text follows
// within the same 20 s. It drives tauri-driver over the W3C WebDriver protocol with fetch, so
// no WebDriver client package is needed. Run with `npm --prefix app run e2e` after building the
// front end and the debug app; tauri-driver and the platform's WebDriver must be on the PATH.
//
// Environment: TAURI_DRIVER (default `tauri-driver`), TAURI_DRIVER_ARGS (extra arguments,
// separated by spaces) and PARLEY_E2E_APP (default target/debug/parley-app, `.exe` on Windows).

import { spawn, type ChildProcess } from 'node:child_process'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'

const DRIVER = 'http://127.0.0.1:4444'
const WELCOME = 'Learn by speaking'
/** The way past the first-launch Sign in with publik screen (module 21). */
const SKIP_SIGN_IN = 'Use Parley without signing in'
/** The key of an element reference in a W3C WebDriver reply. */
const ELEMENT = 'element-6066-11e4-a07e-4abe41b9eaa1'
const DRIVER_READY_MS = 30_000
const WELCOME_WITHIN_MS = 20_000
// Creating the session starts the app. The platform driver waits up to about 60 s for the web
// view to attach before it gives up with its own message, so the request is allowed longer than
// that and the message reaches the log; every other request fails within 10 s.
const SESSION_REQUEST_MS = 90_000
const REQUEST_MS = 10_000
const TEST_MS = SESSION_REQUEST_MS + WELCOME_WITHIN_MS + 30_000

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')
const application =
  process.env.PARLEY_E2E_APP ??
  join(repoRoot, 'target', 'debug', process.platform === 'win32' ? 'parley-app.exe' : 'parley-app')

let driver: ChildProcess | undefined
let driverFailure: Error | undefined
let sessionId: string | undefined

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms))

interface Reply {
  status: number
  value: Record<string, unknown> | null
}

async function webdriver(
  method: string,
  path: string,
  body?: unknown,
  timeoutMs: number = REQUEST_MS,
): Promise<Reply> {
  try {
    const response = await fetch(`${DRIVER}${path}`, {
      method,
      headers: { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    })
    return { status: response.status, value: valueOf(await response.text()) }
  } catch (error) {
    throw new Error(`${method} ${path} got no answer within ${timeoutMs / 1000} s`, {
      cause: error,
    })
  }
}

/** The `value` of a WebDriver reply, or null when the body is not JSON. */
function valueOf(text: string): Record<string, unknown> | null {
  try {
    const parsed = JSON.parse(text) as { value?: unknown }
    return (parsed.value ?? null) as Record<string, unknown> | null
  } catch {
    return null
  }
}

/** The reference of the first element `xpath` finds in the session, or null when there is none. */
async function find(session: string, xpath: string): Promise<string | null> {
  const element = await webdriver('POST', `/session/${session}/element`, { using: 'xpath', value: xpath })
  if (element.status !== 200) return null
  const reference = element.value?.[ELEMENT]
  return typeof reference === 'string' ? reference : null
}

async function waitForDriver() {
  const deadline = Date.now() + DRIVER_READY_MS
  for (;;) {
    if (driverFailure) throw driverFailure
    try {
      const response = await fetch(`${DRIVER}/status`)
      if (response.ok) return
    } catch {
      // Not listening yet.
    }
    if (Date.now() > deadline) throw new Error(`tauri-driver did not answer at ${DRIVER}/status`)
    await sleep(250)
  }
}

beforeAll(async () => {
  const command = process.env.TAURI_DRIVER ?? 'tauri-driver'
  const args = (process.env.TAURI_DRIVER_ARGS ?? '').split(' ').filter((arg) => arg.length > 0)
  driver = spawn(command, args, { stdio: 'inherit' })
  driver.on('error', (error) => {
    driverFailure = error
  })
  await waitForDriver()
}, DRIVER_READY_MS + 5_000)

afterAll(async () => {
  if (sessionId !== undefined) {
    try {
      await webdriver('DELETE', `/session/${sessionId}`)
    } catch {
      // The driver may already be gone.
    }
  }
  driver?.kill()
})

describe('launch smoke (acceptance test 16)', () => {
  it(`shows "${WELCOME}" within ${WELCOME_WITHIN_MS / 1000} s of starting`, async () => {
    console.log(`starting ${application}`)
    const created = await webdriver(
      'POST',
      '/session',
      { capabilities: { alwaysMatch: { 'tauri:options': { application } } } },
      SESSION_REQUEST_MS,
    )
    expect(created.status, `the driver answered: ${JSON.stringify(created.value)}`).toBe(200)
    sessionId = created.value?.sessionId as string | undefined
    expect(sessionId, 'a WebDriver session id').toBeTypeOf('string')
    const started = Date.now()

    const session = sessionId as string
    let found = false
    let skipped = false
    let skipState = `"${SKIP_SIGN_IN}" not seen`
    while (!found && Date.now() - started <= WELCOME_WITHIN_MS) {
      found = (await find(session, `//*[contains(normalize-space(.), '${WELCOME}')]`)) !== null
      if (!found && !skipped) {
        const skip = await find(session, `//button[normalize-space(.)='${SKIP_SIGN_IN}']`)
        if (skip !== null) {
          const clicked = await webdriver('POST', `/session/${session}/element/${skip}/click`, {})
          if (clicked.status === 200) {
            skipped = true
            console.log(`pressed "${SKIP_SIGN_IN}"`)
          } else {
            // Some drivers refuse a click on a web view they consider not interactable; the
            // button's own click is what a press does, so the test presses it that way instead.
            skipState = `the driver's click answered ${clicked.status}: ${JSON.stringify(clicked.value).slice(0, 300)}`
            console.log(skipState)
            const pressed = await webdriver('POST', `/session/${session}/execute/sync`, {
              script: 'arguments[0].click(); return true',
              args: [{ [ELEMENT]: skip }],
            })
            skipped = pressed.status === 200
            if (skipped) console.log(`pressed "${SKIP_SIGN_IN}" through the page`)
          }
        }
      }
      if (!found) await sleep(250)
    }
    const elapsed = Date.now() - started
    if (!found) {
      const shown = await webdriver('POST', `/session/${session}/execute/sync`, {
        script: 'return document.body ? document.body.innerText : document.documentElement.outerHTML',
        args: [],
      })
      console.log(`${skipState}; the window shows: ${JSON.stringify(shown.value).slice(0, 1200)}`)
    }
    expect(found, `"${WELCOME}" appeared`).toBe(true)
    expect(elapsed).toBeLessThanOrEqual(WELCOME_WITHIN_MS)
  }, TEST_MS)
})
