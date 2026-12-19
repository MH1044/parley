// Module 22, acceptance tests 6 to 9 (docs/modules/22-quick-round.md): the quick round's intro and
// clock, its matching, what Continue and Skip send, the lesson end's line, and the bar with and
// without reduced motion.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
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

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

vi.mock('../../sound/play', () => ({ playSamples: vi.fn(async () => {}) }))

import QuickRound from '../../components/QuickRound'
import Lesson from '../../screens/Lesson/Lesson'

const PAIRS: [string, string][] = Array.from({ length: 8 }, (_, i) => [`w${i + 1}`, `e${i + 1}`])
// The meanings column: row A shows pair 2's meaning, and so on; none on its own word's row.
const ORDER = [1, 2, 3, 4, 5, 6, 7, 0]

const ROUND = {
  id: 'q1',
  item_id: 'es.a1.u01.s01#l:hola',
  facet: 'receptive',
  origin: 'template',
  type: 'match_pairs',
  pairs: PAIRS,
  english_order: ORDER,
  timed_seconds: 30,
}

const STARTED = {
  session_id: 's-quick',
  kind: 'lesson',
  skill_id: 'es.a1.u01.s01',
  origin: 'template',
  exercises: [ROUND],
  attributions: [],
  notice: null,
  voice: false,
}

const SUMMARY = {
  xp: 15,
  correct: 0,
  checked: 0,
  unchecked: 0,
  streak: 1,
  freezes: 0,
  daily_xp: 15,
  goal_xp: 20,
  goal_reached_now: false,
  learned: [],
  to_watch: [],
  quick_round: { matched: 6, pairs: 8 },
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { answer_sounds: false } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('exercise_submit', () => ({
    verdict: 'almost',
    tags: [],
    message: '6 of 8 pairs',
    corrected: null,
    words: [],
    rating: null,
  }))
  fake.answers.set('lesson_finish', () => SUMMARY)
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

function motion(reduce: boolean) {
  vi.stubGlobal(
    'matchMedia',
    vi.fn((query: string) => ({
      matches: reduce && query.includes('reduce'),
      media: query,
      addEventListener() {},
      removeEventListener() {},
    })),
  )
}

/** Makes pair `n` (1 to 8): its word, then its meaning. */
function pair(n: number) {
  fireEvent.click(screen.getByRole('button', { name: `w${n}` }))
  fireEvent.click(screen.getByRole('button', { name: `e${n}` }))
}

const passTime = (ms: number) =>
  act(() => {
    vi.advanceTimersByTime(ms)
  })

describe('The clock (acceptance test 6)', () => {
  it('shows an intro and does not run before Start; a screen reader hears 30 and then 10 seconds', () => {
    vi.useFakeTimers()
    render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    expect(screen.getByText('Match 8 pairs in 30 seconds. Nothing is lost if time runs out.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Skip' })).toBeInTheDocument()
    passTime(5_000)
    expect(screen.queryByText(/^\d+ s$/)).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    const spoken = () => screen.getAllByRole('status')[0]
    expect(spoken()).toHaveTextContent('30 seconds')
    expect(screen.getByText('30 s')).toBeInTheDocument()
    passTime(1_000)
    expect(screen.getByText('29 s')).toBeInTheDocument()
    // The figure itself is not read out each second.
    expect(screen.getByText('29 s')).toHaveAttribute('aria-hidden', 'true')
    expect(spoken()).toHaveTextContent('30 seconds')
    passTime(19_000)
    expect(spoken()).toHaveTextContent('10 seconds left')
    passTime(9_750)
    expect(screen.getByText('1 s')).toBeInTheDocument()
    passTime(500)
    expect(screen.getByText("Time's up: 0 of 8 pairs")).toBeInTheDocument()
  })

  it('waits while a dialog is open', () => {
    vi.useFakeTimers()
    const view = render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    passTime(2_000)
    expect(screen.getByText('28 s')).toBeInTheDocument()
    view.rerender(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused onDone={() => {}} />)
    passTime(10_000)
    expect(screen.getByText('28 s')).toBeInTheDocument()
    view.rerender(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    passTime(1_000)
    expect(screen.getByText('27 s')).toBeInTheDocument()
  })
})

describe('Matching (acceptance test 7)', () => {
  it('locks a right pair, lets a wrong choice go, and ends when all eight are made', () => {
    render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    pair(1)
    expect(screen.getByRole('button', { name: 'w1, pair 1' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'e1, pair 1' })).toBeDisabled()

    fireEvent.click(screen.getByRole('button', { name: 'w2' }))
    fireEvent.click(screen.getByRole('button', { name: 'e3' }))
    expect(screen.getByText('Not that one')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'w2' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'e3' })).toBeEnabled()
    // A meaning first, then its word, makes the pair too.
    fireEvent.click(screen.getByRole('button', { name: 'e2' }))
    fireEvent.click(screen.getByRole('button', { name: 'w2' }))
    expect(screen.queryByText('Not that one')).toBeNull()
    for (const n of [3, 4, 5, 6, 7]) pair(n)
    expect(screen.queryByText('All 8 pairs')).toBeNull()
    pair(8)
    expect(screen.getByText('All 8 pairs')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Continue' })).toBeInTheDocument()
  })

  it('takes the keys 1 to 8 for words and A to H for meanings', () => {
    render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    // Word 1, then the row that shows its meaning: ORDER puts pair 0 on row H.
    fireEvent.keyDown(window, { key: '1' })
    fireEvent.keyDown(window, { key: 'h' })
    expect(screen.getByRole('button', { name: 'w1, pair 1' })).toBeDisabled()
    // Row A shows pair 2's meaning (e2): word 2 pairs with A.
    fireEvent.keyDown(window, { key: '2' })
    fireEvent.keyDown(window, { key: 'A' })
    expect(screen.getByRole('button', { name: 'w2, pair 2' })).toBeDisabled()
  })
})

describe('What Continue and Skip send (acceptance test 8)', () => {
  it('Continue sends exactly the pairs made, and the lesson end shows the round', async () => {
    render(<Lesson started={STARTED as never} lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Start' }))
    for (const n of [1, 2, 3, 4, 5, 6]) pair(n)
    fireEvent.click(screen.getByRole('button', { name: 'Skip' }))
    expect(screen.getByText('6 of 8 pairs')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    await screen.findByRole('heading', { name: 'Lesson complete' })
    expect(calls('exercise_submit')).toHaveLength(1)
    expect(calls('exercise_submit')[0].args).toMatchObject({
      exercise_id: 'q1',
      answer: { pairs: [0, 1, 2, 3, 4, 5].map((i) => [i, i]) },
    })
    expect(screen.getByText('Quick round: 6 of 8 pairs')).toBeInTheDocument()
  })

  it('sends nothing when no pair was made, or when it is skipped before Start', async () => {
    fake.answers.set('lesson_finish', () => ({ ...SUMMARY, quick_round: undefined }))
    const first = render(<Lesson started={STARTED as never} lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Skip' }))
    await screen.findByRole('heading', { name: 'Lesson complete' })
    expect(calls('exercise_submit')).toHaveLength(0)
    expect(screen.queryByText(/Quick round:/)).toBeNull()
    first.unmount()

    render(<Lesson started={STARTED as never} lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Start' }))
    fireEvent.click(screen.getByRole('button', { name: 'Skip' }))
    fireEvent.click(await screen.findByRole('button', { name: 'Continue' }))
    await waitFor(() => expect(calls('lesson_finish')).toHaveLength(2))
    expect(calls('exercise_submit')).toHaveLength(0)
  })

  it('says "all 8 pairs" at the lesson end when every pair was made', async () => {
    fake.answers.set('lesson_finish', () => ({ ...SUMMARY, quick_round: { matched: 8, pairs: 8 } }))
    render(<Lesson started={STARTED as never} lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Start' }))
    for (let n = 1; n <= 8; n++) pair(n)
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    await screen.findByText('Quick round: all 8 pairs')
  })
})

describe('Reduced motion (acceptance test 9)', () => {
  it('draws the bar unless reduced motion is asked for', () => {
    motion(false)
    const first = render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    expect(first.container.querySelector('.quick-bar')).not.toBeNull()
    first.unmount()
    motion(true)
    const second = render(<QuickRound pairs={PAIRS} order={ORDER} seconds={30} paused={false} onDone={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    expect(second.container.querySelector('.quick-bar')).toBeNull()
    expect(screen.getByText('30 s')).toBeInTheDocument()
  })
})
