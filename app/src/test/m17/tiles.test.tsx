// Module 17 UI acceptance tests 8, 9 and 11 (docs/modules/17-variety-and-recall.md, Scope 5 to 7),
// with the tiles built in the interface: every typed exercise can be answered with tiles, the
// switch Type / Tiles is saved, 1 to 9 add a tile, Backspace removes one, Enter checks with the
// tiles' text; and the accent letters under an answer in the course language type at the cursor
// (added after testing, 2026-12-03).

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
}))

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
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import type { Exercise } from '../../api/commands'
import Lesson from '../../screens/Lesson/Lesson'
import { accentsOf, tilesFor, wordsOf } from '../../screens/Lesson/draft'

const TO_EN = {
  id: 'e1',
  item_id: 'fr.a1.u03.s02#e:1',
  facet: 'receptive',
  origin: 'template',
  type: 'translate_to_en',
  prompt_target: 'Je mange de la viande.',
  accepted: ['I eat meat.', 'I am eating meat.'],
} as const
const PICK = {
  id: 'e2',
  item_id: 'fr.a1.u03.s02#l:pain',
  facet: 'receptive',
  origin: 'template',
  type: 'pick_meaning',
  prompt_target: 'le pain',
  options: ['bread', 'milk', 'water', 'coffee'],
  answer_index: 0,
} as const
const GAP = {
  id: 'e3',
  item_id: 'fr.a1.u03.s02#l:lait',
  facet: 'productive',
  origin: 'template',
  type: 'fill_gap',
  sentence: 'Je bois du ___.',
  answer: 'lait',
  full_sentence: 'Je bois du lait.',
  hint_en: 'milk',
} as const
const TO_FR = {
  id: 'e4',
  item_id: 'fr.a1.u03.s02#e:2',
  facet: 'productive',
  origin: 'template',
  type: 'translate_to_target',
  prompt_en: 'I drink water.',
  target: "Je bois de l'eau.",
  accepted: ["Je bois de l'eau."],
} as const

const LESSON: Exercise[] = [TO_EN, PICK, GAP, TO_FR] as unknown as Exercise[]

function callsOf(command: string) {
  return fake.calls.filter((call) => call.command === command).map((call) => call.args)
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('tiles for every typed exercise (acceptance tests 8 to 10)', () => {
  it('a translation into English has its answer\'s words and up to three others, the same each time', () => {
    const tiles = tilesFor(LESSON[0], LESSON)
    expect(tiles).not.toBeNull()
    for (const word of ['I', 'eat', 'meat']) expect(tiles).toContain(word)
    const others = (tiles ?? []).filter((tile) => !['I', 'eat', 'meat'].includes(tile))
    expect(others.length).toBeGreaterThan(0)
    expect(others.length).toBeLessThanOrEqual(3)
    expect(tilesFor(LESSON[0], LESSON)).toEqual(tiles)
  })

  it('a gap has its word among the tiles, and a pick the meaning has none', () => {
    const tiles = tilesFor(LESSON[2], LESSON) ?? []
    expect(tiles).toContain('lait')
    expect(tiles.length).toBeLessThanOrEqual(4)
    expect(tilesFor(LESSON[1], LESSON)).toBeNull()
  })

  it('words lose the punctuation at their edges', () => {
    expect(wordsOf('¿Qué hora es?')).toEqual(['Qué', 'hora', 'es'])
    expect(wordsOf("I don't know.")).toEqual(['I', "don't", 'know'])
  })
})

function answerWith(): HTMLElement {
  return screen.getByRole('group', { name: 'Answer with' })
}

describe('Type or Tiles in the lesson (acceptance test 11)', () => {
  it('saves the choice, takes the keys and checks with the tiles\' text', async () => {
    fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('settings_set', () => ({}))
    fake.answers.set('tts_prefetch', () => null)
    fake.answers.set('exercise_submit', () => ({ verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 3 }))
    render(<Lesson started={{ session_id: 's-17', kind: 'lesson', skill_id: 'fr.a1.u03.s02', origin: 'template', exercises: LESSON, attributions: [], notice: null } as never} lang="fr" onExit={() => {}} />)
    const group = await waitFor(() => answerWith())
    expect(within(group).getByRole('button', { name: 'Type' })).toHaveAttribute('aria-pressed', 'true')
    fireEvent.click(within(group).getByRole('button', { name: 'Tiles' }))
    await waitFor(() => expect(callsOf('settings_set')).toEqual([{ patch: { answer_input: 'word_bank' } }]))
    expect(within(answerWith()).getByRole('button', { name: 'Tiles' })).toHaveAttribute('aria-pressed', 'true')

    const tiles = tilesFor(LESSON[0], LESSON) ?? []
    const want = ['I', 'eat', 'meat'].map((word) => tiles.indexOf(word))
    for (const index of want) fireEvent.keyDown(window, { key: String(index + 1) })
    fireEvent.keyDown(window, { key: '9' })
    const chosen = screen.getByRole('group', { name: 'Chosen words' })
    expect(within(chosen).getAllByRole('button')).toHaveLength(3)
    fireEvent.keyDown(window, { key: 'Backspace' })
    expect(within(chosen).getAllByRole('button')).toHaveLength(2)
    fireEvent.keyDown(window, { key: String(want[2] + 1) })
    fireEvent.keyDown(window, { key: 'Enter' })
    await waitFor(() => expect(callsOf('exercise_submit')).toHaveLength(1))
    expect(callsOf('exercise_submit')[0]).toMatchObject({ answer: { text: 'I eat meat' } })
  })
})

describe('accent letters (added after testing)', () => {
  it('type at the cursor under an answer in the course language, and not under English', async () => {
    fake.answers.set('settings_get', () => ({ answer_input: 'typing', audio: { autoplay: false }, speaking: {} }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('tts_prefetch', () => null)
    render(<Lesson started={{ session_id: 's-17', kind: 'lesson', skill_id: 'fr.a1.u03.s02', origin: 'template', exercises: [TO_FR, TO_EN], attributions: [], notice: null } as never} lang="fr" onExit={() => {}} />)
    const box = await screen.findByRole('textbox', { name: 'Your answer' })
    fireEvent.change(box, { target: { value: 'tre' } })
    ;(box as HTMLInputElement).setSelectionRange(2, 2)
    const letters = screen.getByRole('group', { name: 'Letters with accents' })
    fireEvent.click(within(letters).getByRole('button', { name: 'è' }))
    expect(box).toHaveValue('trèe')
    expect(accentsOf('de')).toEqual(['ä', 'ö', 'ü', 'ß'])
    expect(accentsOf('en')).toEqual([])
  })
})
