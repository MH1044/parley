// Module 12 and module 16's Scope 5: the Photo and Your media tabs on the path. While AI is not set
// up each carries the AI mark and opens the short Uses AI panel first, with no command called and no
// consent dialog; Not now cancels; with a provider chosen it opens the tab at once.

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

import Path from '../../screens/Path/Path'

const PATH = {
  lang: 'es',
  units: [],
  next_skill_id: null,
  due: 0,
  streak: 0,
  freezes: 0,
  today_xp: 0,
  goal_xp: 20,
}

const PHOTO_LINE = 'A photo uses AI: about $0.009 with publik API, free with a local vision model.'
const MEDIA_LINE =
  'Transcribing a file uses AI: about $0.006 a minute with publik API, free with the local model.'

function renderPath(onPhoto: () => void, onMedia: () => void) {
  render(
    <Path
      lang="es"
      onStart={() => {}}
      onNothingToReview={() => {}}
      onStats={() => {}}
      onPhoto={onPhoto}
      onMedia={onMedia}
      onSettings={() => {}}
    />,
  )
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true }, audio: { autoplay: false } }))
  fake.answers.set('path_get', () => PATH)
})

afterEach(cleanup)

const aiCommands = () =>
  fake.calls.filter(
    (c) => c.command.startsWith('photo_') || c.command.startsWith('media_') || c.command === 'ai_consent_accept',
  )

describe('The Photo and Your media tabs', () => {
  it('open the short panel first while AI is not set up, and Not now leaves it', async () => {
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    const onPhoto = vi.fn()
    const onMedia = vi.fn()
    renderPath(onPhoto, onMedia)

    fireEvent.click(await screen.findByRole('button', { name: 'Photo, uses AI' }))
    let panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(within(panel).getByText(PHOTO_LINE)).toBeInTheDocument()
    expect(screen.queryByRole('dialog', { name: 'Set up AI features' })).toBeNull()
    fireEvent.click(within(panel).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

    fireEvent.click(screen.getByRole('button', { name: 'Your media, uses AI' }))
    panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(within(panel).getByText(MEDIA_LINE)).toBeInTheDocument()
    fireEvent.click(within(panel).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

    expect(onPhoto).not.toHaveBeenCalled()
    expect(onMedia).not.toHaveBeenCalled()
    expect(aiCommands()).toHaveLength(0)
  })

  it('open at once, with no mark, once a provider is chosen', async () => {
    fake.answers.set('ai_status', () => ({ provider: 'publik', needs_consent: false }))
    const onPhoto = vi.fn()
    const onMedia = vi.fn()
    renderPath(onPhoto, onMedia)
    fireEvent.click(await screen.findByRole('button', { name: 'Photo' }))
    fireEvent.click(screen.getByRole('button', { name: 'Your media' }))
    expect(onPhoto).toHaveBeenCalledTimes(1)
    expect(onMedia).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('dialog')).toBeNull()
  })
})
