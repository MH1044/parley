// Module 20, acceptance tests 6 and 7 (docs/modules/20-warmth.md): with Answer sounds on, a right
// answer plays the tick, a wrong one the low tone, an unchecked one nothing, the lesson end the
// chime and a lesson end that reached the goal the goal chime; with it off, nothing plays; the
// answer's autoplay starts after the tick has ended. The verdict and the goal ring animate unless
// the system asks for reduced motion. The sound player is replaced by a recorder.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
  played: [] as Int16Array[],
  /** Ends the sound now playing; set while one plays. */
  finish: null as (() => void) | null,
  /** Sounds end at once unless a test holds them. */
  hold: false,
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

vi.mock('../../sound/play', () => ({
  playSamples: vi.fn((samples: Int16Array) => {
    fake.played.push(samples)
    if (!fake.hold) return Promise.resolve()
    return new Promise<void>((resolve) => {
      fake.finish = resolve
    })
  }),
}))

import GoalRing from '../../components/GoalRing'
import ResultSheet from '../../components/ResultSheet'
import Lesson from '../../screens/Lesson/Lesson'
import Story from '../../screens/Story/Story'
import { chime, goalChime, tick, tone } from '../../sound/tones'

const GAP = {
  id: 'e1',
  item_id: 'fr.a1.u01.s01#l:pain',
  facet: 'productive',
  origin: 'template',
  type: 'translate_to_target',
  prompt_en: 'bread',
  target: 'le pain',
  accepted: ['le pain'],
}

const STARTED = {
  session_id: 's-snd',
  kind: 'lesson',
  skill_id: 'fr.a1.u01.s01',
  origin: 'template',
  exercises: [GAP],
  attributions: [],
  notice: null,
  voice: true,
}

function grade(verdict: string) {
  return { verdict, tags: [], message: null, corrected: 'le pain', words: [], rating: verdict === 'wrong' ? 1 : 3 }
}

const SUMMARY = {
  xp: 12,
  correct: 1,
  checked: 1,
  unchecked: 0,
  streak: 1,
  freezes: 0,
  daily_xp: 12,
  goal_xp: 20,
  goal_reached_now: false,
  learned: [],
  to_watch: [],
}

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

function answers(verdict: string, sounds = true, summary: Record<string, unknown> = SUMMARY) {
  fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: true, answer_sounds: sounds } }))
  fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
  fake.answers.set('tts_prefetch', () => null)
  fake.answers.set('tts_play', () => ({ source: 'os', cached: false, notice: null, ai_error: null }))
  fake.answers.set('exercise_submit', () => grade(verdict))
  fake.answers.set('lesson_finish', () => summary)
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.played.length = 0
  fake.finish = null
  fake.hold = false
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

async function answer() {
  render(<Lesson started={STARTED as never} lang="fr" onExit={() => {}} />)
  await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
  fireEvent.change(await screen.findByRole('textbox'), { target: { value: 'le pain' } })
  fireEvent.click(screen.getByRole('button', { name: 'Check' }))
  await screen.findByRole('region', { name: 'Result' })
}

describe('Answer sounds (acceptance test 6)', () => {
  it('plays the tick for a right answer, then the chime at the lesson end', async () => {
    answers('correct')
    await answer()
    await waitFor(() => expect(fake.played).toEqual([tick()]))
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    await screen.findByRole('heading', { name: 'Lesson complete' })
    await waitFor(() => expect(fake.played).toEqual([tick(), chime()]))
  })

  it('plays the low tone for a wrong answer and nothing for an unchecked one', async () => {
    answers('wrong')
    await answer()
    await waitFor(() => expect(fake.played).toEqual([tone()]))
    cleanup()
    fake.played.length = 0
    fake.calls.length = 0
    answers('unchecked')
    await answer()
    expect(fake.played).toEqual([])
  })

  it('plays the goal chime when the lesson reached the goal', async () => {
    answers('correct', true, { ...SUMMARY, goal_reached_now: true, daily_xp: 20 })
    await answer()
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    await screen.findByRole('heading', { name: 'Lesson complete' })
    await waitFor(() => expect(fake.played).toEqual([tick(), goalChime()]))
  })

  it('plays nothing with Answer sounds off', async () => {
    answers('correct', false)
    await answer()
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    await screen.findByRole('heading', { name: 'Lesson complete' })
    expect(fake.played).toEqual([])
  })

  it('starts the answer’s autoplay only after the tick has ended', async () => {
    answers('correct')
    fake.hold = true
    await answer()
    await waitFor(() => expect(fake.played).toEqual([tick()]))
    const before = calls('tts_play').length
    expect(calls('tts_play').filter((c) => c.args.text === 'le pain')).toHaveLength(0)
    fake.finish?.()
    await waitFor(() => expect(calls('tts_play').filter((c) => c.args.text === 'le pain')).toHaveLength(1))
    expect(calls('tts_play').length).toBe(before + 1)
  })
})

describe('Story sounds (acceptance test 6)', () => {
  it('ticks for a right answer and chimes at Finish', async () => {
    fake.answers.set('settings_get', () => ({ audio: { answer_sounds: true } }))
    fake.answers.set('exercise_submit', () => grade('correct'))
    fake.answers.set('lesson_finish', () => SUMMARY)
    const story = {
      session_id: 's-story',
      kind: 'story',
      skill_id: 'fr.a1.u03',
      origin: 'template',
      exercises: [],
      attributions: [],
      notice: null,
      story: {
        title: 'Un client au café',
        title_en: 'A customer at the café',
        paragraphs: ['Camille a un petit café à Lyon.'],
        questions: [{ question_en: 'Where is the café?', options: ['In Lyon', 'In Paris'], answer_index: 0, paragraph: 0 }],
      },
    }
    render(<Story started={story as never} onExit={() => {}} />)
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
    fireEvent.click(await screen.findByRole('button', { name: 'In Lyon' }))
    await waitFor(() => expect(fake.played).toEqual([tick()]))
    fireEvent.click(await screen.findByRole('button', { name: 'Finish' }))
    await waitFor(() => expect(fake.played).toEqual([tick(), chime()]))
  })
})

function motion(reduce: boolean) {
  vi.stubGlobal(
    'matchMedia',
    vi.fn((query: string) => ({ matches: reduce && query.includes('reduce'), media: query, addEventListener() {}, removeEventListener() {} })),
  )
}

describe('Motion (acceptance test 7)', () => {
  it('the verdict and the ring animate unless reduced motion is asked for', () => {
    motion(false)
    const first = render(
      <>
        <ResultSheet grade={grade('correct') as never} onIWasRight={() => {}} />
        <GoalRing xp={20} goal={20} />
      </>,
    )
    expect(first.container.querySelector('.verdict')).toHaveClass('pulse')
    expect(first.container.querySelector('.goal-ring')).toHaveClass('animate')
    first.unmount()
    motion(true)
    const second = render(
      <>
        <ResultSheet grade={grade('correct') as never} onIWasRight={() => {}} />
        <GoalRing xp={20} goal={20} />
      </>,
    )
    expect(second.container.querySelector('.verdict')).not.toHaveClass('pulse')
    expect(second.container.querySelector('.goal-ring')).not.toHaveClass('animate')
  })
})
