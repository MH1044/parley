// Module 12, the Photo screen (docs/modules/12-photo-vocabulary-and-your-media.md, acceptance tests
// 4, 7 and 8 on the interface side): the words found with their article in the colour of their
// gender, the doubtful ones unticked, Save to my words sending only the ticked ones, the messages
// of a failed call, and the first request asking for consent.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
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

import Photo from '../../screens/Photo/Photo'

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

const FOUND = {
  words: [
    { en: 'cup', target: 'die Tasse', article: 'die', gender: 'f', plural: 'die Tassen', confidence: 0.95, ticked: true },
    { en: 'table', target: 'der Tisch', article: 'der', gender: 'm', plural: 'die Tische', confidence: 0.9, ticked: true },
    { en: 'lamp', target: 'die Lampe', article: 'die', gender: 'f', plural: 'die Lampen', confidence: 0.4, ticked: false },
  ],
  cached: false,
  charge_micros: 9300,
  width: 1176,
  height: 1568,
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('file_pick', () => 'C:\\Pictures\\kitchen.jpg')
  fake.answers.set('photo_vocab', () => FOUND)
  fake.answers.set('photo_save', () => ({ added: 2, already: 0 }))
})

afterEach(cleanup)

async function findWords() {
  render(<Photo lang="de" onBack={() => {}} />)
  fireEvent.click(screen.getByRole('button', { name: 'Choose a photo' }))
  expect(await screen.findByText('Photo: kitchen.jpg')).toBeInTheDocument()
  expect(calls('photo_vocab')).toHaveLength(0)
  fireEvent.click(screen.getByRole('button', { name: 'Find words' }))
  await screen.findByText('die Tasse')
}

describe('The Photo screen', () => {
  it('sends the photo only on Find words and shows the words with their gender', async () => {
    await findWords()
    expect(calls('file_pick')[0].args).toEqual({ kind: 'photo' })
    expect(calls('photo_vocab')[0].args).toEqual({ lang: 'de', image_path: 'C:\\Pictures\\kitchen.jpg' })
    expect(screen.getByText('die Tasse')).toHaveClass('gender-f')
    expect(screen.getByText('der Tisch')).toHaveClass('gender-m')
    expect(screen.getAllByText(/feminine/)).toHaveLength(2)
    const boxes = screen.getAllByRole('checkbox')
    expect(boxes.map((box) => (box as HTMLInputElement).checked)).toEqual([true, true, false])
    expect(screen.getByText(/not sure/)).toBeInTheDocument()
  })

  it('saves only the ticked words', async () => {
    await findWords()
    fireEvent.click(screen.getByRole('button', { name: 'Save to my words' }))
    expect(await screen.findByText('2 added to your words.')).toBeInTheDocument()
    expect(calls('photo_save')[0].args).toEqual({
      lang: 'de',
      words: [
        { en: 'cup', target: 'die Tasse', article: 'die', gender: 'f', plural: 'die Tassen' },
        { en: 'table', target: 'der Tisch', article: 'der', gender: 'm', plural: 'die Tische' },
      ],
    })
  })

  it('saves nothing with nothing ticked', async () => {
    await findWords()
    for (const box of screen.getAllByRole('checkbox')) {
      if ((box as HTMLInputElement).checked) fireEvent.click(box)
    }
    fireEvent.click(screen.getByRole('button', { name: 'Save to my words' }))
    expect(await screen.findByText('Tick at least one word to save.')).toBeInTheDocument()
    expect(calls('photo_save')).toHaveLength(0)
  })

  it('shows the message of a failed call, and a local model that cannot see', async () => {
    fake.answers.set('photo_vocab', () =>
      Promise.reject({
        code: 'provider_error',
        message: "This local model can't read images. Choose a vision model in Settings > AI.",
        action: null,
      }),
    )
    render(<Photo lang="de" onBack={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Choose a photo' }))
    await screen.findByText('Photo: kitchen.jpg')
    fireEvent.click(screen.getByRole('button', { name: 'Find words' }))
    expect(
      await screen.findByText("This local model can't read images. Choose a vision model in Settings > AI."),
    ).toBeInTheDocument()
  })

  it('opens the short AI panel when the first request needs consent', async () => {
    fake.answers.set('photo_vocab', () =>
      Promise.reject({ code: 'needs_consent', message: 'AI features are not set up yet.', action: null }),
    )
    render(<Photo lang="de" onBack={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: 'Choose a photo' }))
    await screen.findByText('Photo: kitchen.jpg')
    fireEvent.click(screen.getByRole('button', { name: 'Find words' }))
    await waitFor(() => expect(screen.getByRole('dialog', { name: 'Uses AI' })).toBeInTheDocument())
  })
})
