// Module 12, the Your media screen (docs/modules/12-photo-vocabulary-and-your-media.md, acceptance
// tests 14, 16, 19, 20, 21 and 22 on the interface side): a long file shows its number of calls
// and estimated cost and waits for Transcribe, a stopped job keeps its parts and Continue resumes
// it, a tapped sentence is translated once, Translate all confirms a big batch first, Save to
// reviews and Play from here.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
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

import Media from '../../screens/Media/Media'

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

const CONFIRMATION =
  'This file is 23 minutes long. Transcribing it with publik API makes 13 calls to ai.transcribe, about $0.14 (estimate).'

const PLAN = {
  media_id: 'media-1',
  title: 'episode',
  duration_ms: 23 * 60000,
  minutes: 23,
  chunks_total: 13,
  chunks_done: 0,
  calls: 13,
  needs_confirmation: true,
  message: CONFIRMATION,
  can_use_local: true,
  existing: false,
}

function transcript(overrides: Record<string, unknown> = {}) {
  return {
    media_id: 'media-1',
    lang: 'es',
    title: 'episode',
    duration_ms: 23 * 60000,
    chunks_total: 13,
    chunks_done: 13,
    timing_label: 'approximate timing',
    sentences: [
      { n: 0, start_ms: 0, end_ms: 3000, text: 'Hoy vamos a hablar de comida.', translation: null, saved: false },
      { n: 1, start_ms: 3000, end_ms: 6000, text: '¿Qué desayunas normalmente?', translation: 'What do you usually have for breakfast?', saved: false },
    ],
    untranslated: 1,
    translate_all_message: null,
    ...overrides,
  }
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('media_list', () => [])
  fake.answers.set('file_pick', () => 'C:\\Audio\\episode.mp3')
  fake.answers.set('media_import', () => PLAN)
})

afterEach(cleanup)

describe('The Your media screen', () => {
  it('shows the confirmation of a long file and sends nothing until Transcribe', async () => {
    fake.answers.set('media_transcribe', () => ({ media_id: 'media-1', kind: 'transcribe', done: 13, total: 13, cost_line: null }))
    fake.answers.set('media_get', () => transcript())
    render(<Media lang="es" onBack={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Choose a file' }))
    expect(await screen.findByText(CONFIRMATION)).toBeInTheDocument()
    expect(calls('file_pick')[0].args).toEqual({ kind: 'media' })
    expect(calls('media_transcribe')).toHaveLength(0)
    expect(screen.getByRole('button', { name: 'Use the local model' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Cancel' })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Transcribe' }))
    await waitFor(() => expect(calls('media_transcribe')).toHaveLength(1))
    expect(calls('media_transcribe')[0].args).toEqual({ media_id: 'media-1', confirmed: true, local: false })
    expect(await screen.findByText('Hoy vamos a hablar de comida.')).toBeInTheDocument()
    expect(screen.getByText(/approximate timing/)).toBeInTheDocument()
  })

  it('Cancel sends nothing, and the local model is asked for by name', async () => {
    fake.answers.set('media_transcribe', () => ({ media_id: 'media-1', kind: 'transcribe', done: 13, total: 13, cost_line: null }))
    fake.answers.set('media_get', () => transcript())
    render(<Media lang="es" onBack={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Choose a file' }))
    await screen.findByText(CONFIRMATION)
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(screen.queryByText(CONFIRMATION)).toBeNull()
    expect(calls('media_transcribe')).toHaveLength(0)
    fireEvent.click(screen.getByRole('button', { name: 'Choose a file' }))
    await screen.findByText(CONFIRMATION)
    fireEvent.click(screen.getByRole('button', { name: 'Use the local model' }))
    await waitFor(() => expect(calls('media_transcribe')).toHaveLength(1))
    expect(calls('media_transcribe')[0].args).toEqual({ media_id: 'media-1', confirmed: true, local: true })
  })

  it('keeps the finished parts after a payment problem and Continue resumes', async () => {
    fake.answers.set('media_transcribe', () =>
      Promise.reject({
        code: 'needs_credit',
        message: 'Your publik balance is empty.',
        action: { top_up_url: 'https://example.invalid/top-up' },
      }),
    )
    fake.answers.set('media_get', () => transcript({ chunks_done: 4, untranslated: 0 }))
    fake.answers.set('media_list', () => [
      { media_id: 'media-1', title: 'episode', duration_ms: 23 * 60000, chunks_total: 13, chunks_done: 4, sentences: 4 },
    ])
    render(<Media lang="es" onBack={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Open' }))
    expect(await screen.findByText(/4 of 13 parts transcribed/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }))
    expect(await screen.findByText('Your publik balance is empty.')).toBeInTheDocument()
    expect(screen.getByText(/4 of 13 parts transcribed/)).toBeInTheDocument()
    fake.answers.set('media_transcribe', () => ({ media_id: 'media-1', kind: 'transcribe', done: 13, total: 13, cost_line: null }))
    fake.answers.set('media_get', () => transcript({ untranslated: 0 }))
    const buttons = screen.getAllByRole('button', { name: 'Continue' })
    fireEvent.click(buttons[0])
    await waitFor(() => expect(calls('media_transcribe')).toHaveLength(2))
    expect(calls('media_transcribe')[1].args).toEqual({ media_id: 'media-1', confirmed: true, local: false })
  })

  async function openFile(file: ReturnType<typeof transcript>) {
    fake.answers.set('media_get', () => file)
    fake.answers.set('media_list', () => [
      { media_id: 'media-1', title: 'episode', duration_ms: 23 * 60000, chunks_total: 13, chunks_done: 13, sentences: 2 },
    ])
    render(<Media lang="es" onBack={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Open' }))
    await screen.findByText('Hoy vamos a hablar de comida.')
  }

  it('translates a tapped sentence once and plays and saves it', async () => {
    fake.answers.set('media_translate', () => 'Today we are going to talk about food.')
    fake.answers.set('media_play', () => undefined)
    fake.answers.set('media_save_sentence', () => ({ item_id: 'es.personal.media#p:abc', added: true }))
    await openFile(transcript())
    const items = screen.getAllByRole('listitem')
    fireEvent.click(within(items[0]).getByRole('button', { name: 'Translate' }))
    await waitFor(() => expect(calls('media_translate')).toHaveLength(1))
    expect(calls('media_translate')[0].args).toEqual({ media_id: 'media-1', n: 0 })
    fireEvent.click(within(items[0]).getByRole('button', { name: 'Play from here' }))
    await waitFor(() => expect(calls('media_play')).toHaveLength(1))
    expect(calls('media_play')[0].args).toEqual({ media_id: 'media-1', n: 0 })
    fireEvent.click(within(items[1]).getByRole('button', { name: 'Save to reviews' }))
    await waitFor(() => expect(calls('media_save_sentence')).toHaveLength(1))
    expect(await screen.findByText('Saved to your reviews.')).toBeInTheDocument()
    // A sentence that already has its translation offers no Translate.
    expect(within(items[1]).queryByRole('button', { name: 'Translate' })).toBeNull()
  })

  it('says the original file has moved when Play from here fails', async () => {
    fake.answers.set('media_play', () =>
      Promise.reject({
        code: 'not_found',
        message: 'The original file has moved. Import it again to play it.',
        action: null,
      }),
    )
    await openFile(transcript())
    fireEvent.click(screen.getAllByRole('button', { name: 'Play from here' })[0])
    expect(
      await screen.findByText('The original file has moved. Import it again to play it.'),
    ).toBeInTheDocument()
  })

  it('confirms Translate all above ten sentences before any call', async () => {
    const message = 'This makes 42 calls to publik-fast, about $0.0037.'
    fake.answers.set('media_translate_all', () => ({ translated: 42 }))
    await openFile(transcript({ untranslated: 42, translate_all_message: message }))
    fireEvent.click(screen.getByRole('button', { name: 'Translate all' }))
    expect(await screen.findByText(message)).toBeInTheDocument()
    expect(calls('media_translate_all')).toHaveLength(0)
    const dialog = screen.getByRole('alertdialog')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Translate all' }))
    await waitFor(() => expect(calls('media_translate_all')).toHaveLength(1))
    expect(calls('media_translate_all')[0].args).toEqual({ media_id: 'media-1', confirmed: true })
  })

  it('translates all at once when there are ten or fewer', async () => {
    fake.answers.set('media_translate_all', () => ({ translated: 1 }))
    await openFile(transcript({ untranslated: 1, translate_all_message: null }))
    fireEvent.click(screen.getByRole('button', { name: 'Translate all' }))
    await waitFor(() => expect(calls('media_translate_all')).toHaveLength(1))
    expect(calls('media_translate_all')[0].args).toEqual({ media_id: 'media-1', confirmed: false })
  })
})
