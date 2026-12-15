// Module 11 and module 16's Scope 5: the Conversation tab on the path. While AI is not set up it
// carries the AI mark and opens the short Uses AI panel first, with no command called and no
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

const LINE = 'A conversation uses AI: about $0.005 a turn with publik API, free with a local model.'

function renderPath(onConversations: () => void) {
  render(
    <Path
      lang="es"
      onStart={() => {}}
      onNothingToReview={() => {}}
      onStats={() => {}}
      onConversations={onConversations}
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

describe('The Conversation tab', () => {
  it('opens the short panel first while AI is not set up, and Not now leaves it', async () => {
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    const onConversations = vi.fn()
    renderPath(onConversations)
    fireEvent.click(await screen.findByRole('button', { name: 'Conversations, uses AI' }))
    const panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(within(panel).getByText(LINE)).toBeInTheDocument()
    expect(screen.queryByRole('dialog', { name: 'Set up AI features' })).toBeNull()
    fireEvent.click(within(panel).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(onConversations).not.toHaveBeenCalled()
    expect(fake.calls.filter((c) => c.command.startsWith('conversation') || c.command === 'ai_consent_accept')).toHaveLength(0)
  })

  it('opens at once, with no mark, once a provider is chosen', async () => {
    fake.answers.set('ai_status', () => ({ provider: 'publik', needs_consent: false }))
    const onConversations = vi.fn()
    renderPath(onConversations)
    fireEvent.click(await screen.findByRole('button', { name: 'Conversations' }))
    expect(onConversations).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('dialog')).toBeNull()
  })
})
