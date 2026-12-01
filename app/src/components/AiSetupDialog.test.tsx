// The first-run card of the consent dialog (docs/modules/21-publik-sign-in.md, scope 6): it keeps
// its content and gains the counting line under Sign in with publik.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

const bridge = vi.hoisted(() => ({ status: {} as Record<string, unknown> }))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === 'ai_consent_accept') return bridge.status
    return null
  }),
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}))

import AiSetupDialog from './AiSetupDialog'

const COUNTING =
  'While you are signed in, Parley tells publik when you open it and every 30 minutes while you use it, with no computer name. You can turn this off in Settings > AI.'

const ANONYMOUS = {
  provider: 'publik',
  needs_consent: false,
  connected: true,
  claim_state: 'anonymous',
  balance_micros: 0,
  balance_line: '$0.00 · link this computer for $0.05 of free use',
  cost_sentence: 'A typical use costs about $0.01 on publik-balanced and $0.001 on publik-fast.',
  claim_url: 'https://publikhq.com/claim/5f0c8a52',
  add_credit_url: 'https://publikhq.com/wallet/add-credit',
  top_up_url: null,
  needs_credit: false,
  own_key_stored: false,
  local_model: null,
}

afterEach(() => {
  cleanup()
})

async function firstRunCard(status: Record<string, unknown>) {
  bridge.status = status
  render(<AiSetupDialog onClose={vi.fn()} onChooseOther={vi.fn()} />)
  fireEvent.click(screen.getByRole('button', { name: 'Continue with publik API' }))
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Continue with publik API' })).toBeNull())
}

describe('The first-run card', () => {
  it('shows the counting line under Sign in with publik, before the other buttons', async () => {
    await firstRunCard(ANONYMOUS)
    const signIn = screen.getByRole('button', { name: 'Sign in with publik' })
    const line = screen.getByText(COUNTING)
    const ownKey = screen.getByRole('button', { name: 'Use my own key' })
    expect(signIn.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(line.compareDocumentPosition(ownKey) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    for (const name of ['Use a local model', 'Continue']) {
      expect(screen.getByRole('button', { name })).toBeInTheDocument()
    }
  })

  it('once claimed shows Add a plan or pack and no counting line', async () => {
    await firstRunCard({ ...ANONYMOUS, claim_state: 'claimed', balance_line: '$3.12 of publik balance' })
    expect(screen.getByRole('button', { name: 'Add a plan or pack' })).toBeInTheDocument()
    expect(screen.queryByText(COUNTING)).toBeNull()
  })
})
