// Module 11, conversation role-play (docs/modules/11-conversation-roleplay.md, acceptance tests 1,
// 4, 5, 9, 10, 13, 14 and 15 on the interface side): the opening is spoken, the reply streams in
// greyed and becomes the turn only once the command returns, a failed turn keeps its text in the
// input with the message and its one link, a reply's new word offers Add to reviews, the turn
// limit closes the input, the summary shows its mistakes and items or its offline stand-in with
// Summarise again, and the Conversation tab shows the short AI panel before anything else while AI
// is not set up and no Start while there is no connection.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
  listeners: new Map<string, ((event: { payload: unknown }) => void)[]>(),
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
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    fake.listeners.set(name, [...(fake.listeners.get(name) ?? []), handler])
    return () => {}
  }),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Chat from '../../screens/Conversation/Chat'
import ConversationList from '../../screens/Conversation/List'

const calls = (command: string) => fake.calls.filter((c) => c.command === command)

function emit(name: string, payload: unknown) {
  for (const handler of fake.listeners.get(name) ?? []) handler({ payload })
}

const GOALS = [
  { id: 'greet', text_en: 'Greet the waiter', done: false },
  { id: 'order_drink', text_en: 'Order a drink', done: false },
]

function state(overrides: Record<string, unknown> = {}) {
  return {
    id: 'c-1',
    scenario_id: 'cafe',
    lang: 'es',
    title_en: 'At a café',
    setting_en: 'a small café in Madrid in the morning',
    partner_role_en: 'the waiter',
    learner_role_en: 'a customer',
    turn: 0,
    cap: 12,
    turn_label: 'Turn 1 of 12',
    goals: GOALS,
    turns: [
      {
        n: 0,
        role: 'partner',
        text: '¡Buenos días! ¿Qué le pongo?',
        text_en: 'Good morning! What can I get you?',
        correction: null,
        input_mode: null,
        new_words: [],
      },
    ],
    closed: false,
    ended: false,
    cost_micros: 0,
    cost_line: 'This conversation: $0.00',
    ...overrides,
  }
}

const REPLY = '¿Prefiere un cruasán o un café con leche?'

const AFTER_TURN = state({
  turn: 1,
  turn_label: 'Turn 2 of 12',
  goals: [{ ...GOALS[0], done: true }, GOALS[1]],
  cost_micros: 4_900,
  cost_line: 'This conversation: $0.0049',
  turns: [
    ...state().turns,
    {
      n: 1,
      role: 'learner',
      text: 'Hola, quiero una café.',
      text_en: null,
      correction: {
        original: 'una café',
        corrected: 'un café',
        explanation_en: 'Café is masculine: un café.',
        tags: ['gender'],
      },
      input_mode: 'typed',
      new_words: [],
    },
    {
      n: 2,
      role: 'partner',
      text: REPLY,
      text_en: 'Would you like a croissant or a coffee with milk?',
      correction: null,
      input_mode: null,
      new_words: ['cruasán'],
    },
  ],
})

const TURN_RESULT = {
  reply: REPLY,
  reply_en: 'Would you like a croissant or a coffee with milk?',
  correction: null,
  goals_done: ['greet'],
  end: false,
  new_words: ['cruasán'],
  turn: 1,
  cap: 12,
  cost_micros: 4_900,
}

function summary(overrides: Record<string, unknown> = {}) {
  return {
    conversation_id: 'c-1',
    summary_en: 'You greeted the waiter. Practise the gender of café.',
    mistakes: [{ original: 'una café', corrected: 'un café', explanation_en: 'Café is masculine.' }],
    items: [{ id: 'i1', target: 'una tostada con tomate', en: 'a toast with tomato', kind: 'phrase' }],
    goals: [{ ...GOALS[0], done: true }, GOALS[1]],
    turns: 1,
    xp: 2 + 5,
    cost_micros: 7_900,
    cost_line: 'This conversation: $0.0079',
    fallback: false,
    error: null,
    ...overrides,
  }
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.listeners.clear()
  fake.answers.set('conversation_get', () => state())
  fake.answers.set('tts_play', () => ({ source: 'os', cached: false, notice: null, ai_error: null }))
  fake.answers.set('ai_status', () => ({ provider: 'publik', needs_consent: false }))
})

afterEach(cleanup)

describe('The conversation', () => {
  it('speaks the opening with tts_play and shows the turn, the goals and the cost', async () => {
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    expect(await screen.findByText('Turn 1 of 12')).toBeInTheDocument()
    expect(screen.getByText('This conversation: $0.00')).toBeInTheDocument()
    expect(screen.getByText('Greet the waiter, not yet')).toBeInTheDocument()
    await waitFor(() => expect(calls('tts_play')).toHaveLength(1))
    expect(calls('tts_play')[0].args).toEqual({
      text: '¡Buenos días! ¿Qué le pongo?',
      lang: 'es',
      slow: false,
      session_id: 'c-1',
    })
    expect(calls('conversation_turn')).toHaveLength(0)
  })

  it('shows the reply greyed while it streams and as the turn only after it returns', async () => {
    let finish: (value: unknown) => void = () => {}
    fake.answers.set(
      'conversation_turn',
      () => new Promise((resolve) => (finish = resolve)),
    )
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox', { name: 'Your message' })
    fireEvent.change(box, { target: { value: 'Hola, quiero una café.' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(calls('conversation_turn')).toHaveLength(1))
    expect(calls('conversation_turn')[0].args).toEqual({
      conversation_id: 'c-1',
      text: 'Hola, quiero una café.',
      spoken: false,
    })
    await waitFor(() => expect(fake.listeners.get('conversation://delta')?.length).toBeGreaterThan(0))
    act(() => emit('conversation://delta', { conversation_id: 'c-1', text: '¿Prefiere un crua' }))
    const provisional = await screen.findByText('¿Prefiere un crua')
    expect(provisional).toHaveStyle({ opacity: '0.6' })
    expect(calls('tts_play')).toHaveLength(1)

    fake.answers.set('conversation_get', () => AFTER_TURN)
    await act(async () => finish(TURN_RESULT))
    expect(await screen.findByText('Turn 2 of 12')).toBeInTheDocument()
    expect(screen.queryByText('¿Prefiere un crua')).toBeNull()
    expect(screen.getByText('This conversation: $0.0049')).toBeInTheDocument()
    expect(screen.getByText('Better: un café')).toBeInTheDocument()
    expect(screen.getByText('Greet the waiter, done')).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Your message' })).toHaveValue('')
    // The validated reply is spoken, once.
    await waitFor(() => expect(calls('tts_play')).toHaveLength(2))
    expect(calls('tts_play')[1].args.text).toBe(REPLY)
  })

  it('keeps the text in the input and shows the message and its one link when a turn fails', async () => {
    fake.answers.set('conversation_turn', () =>
      Promise.reject({
        code: 'needs_credit',
        message: 'Your publik balance is $0.00. Add a plan or pack to keep using AI features.',
        action: { top_up_url: 'https://publikhq.com/wallet/add-credit?from=402' },
      }),
    )
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox', { name: 'Your message' })
    fireEvent.change(box, { target: { value: 'Hola, quiero una café.' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    expect(await screen.findByText(/Your publik balance is \$0\.00/)).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Your message' })).toHaveValue('Hola, quiero una café.')
    expect(screen.getByText('Turn 1 of 12')).toBeInTheDocument()
    expect(screen.getAllByRole('button', { name: 'Get a plan' })).toHaveLength(1)
  })

  it('shows "The AI answer could not be used." with Try again and the text back in the input', async () => {
    let attempt = 0
    fake.answers.set('conversation_turn', () => {
      attempt += 1
      if (attempt === 1) {
        return Promise.reject({ code: 'ai_invalid', message: 'The AI answer could not be used.', action: null })
      }
      fake.answers.set('conversation_get', () => AFTER_TURN)
      return TURN_RESULT
    })
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox', { name: 'Your message' })
    fireEvent.change(box, { target: { value: 'Hola, quiero una café.' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    expect(await screen.findByText('The AI answer could not be used.')).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Your message' })).toHaveValue('Hola, quiero una café.')
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }))
    expect(await screen.findByText('Turn 2 of 12')).toBeInTheDocument()
    expect(calls('conversation_turn')).toHaveLength(2)
  })

  it('underlines a new word, shows the translation and adds it to the reviews', async () => {
    fake.answers.set('conversation_get', () => AFTER_TURN)
    fake.answers.set('conversation_add_word', () => ({ item_id: 'x', added: true }))
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    const word = await screen.findByRole('button', { name: 'cruasán' })
    fireEvent.click(word)
    const card = screen.getByRole('group', { name: 'A new word' })
    expect(within(card).getByText('Would you like a croissant or a coffee with milk?')).toBeInTheDocument()
    fireEvent.click(within(card).getByRole('button', { name: 'Add to reviews' }))
    expect(await within(card).findByText('Added to your reviews.')).toBeInTheDocument()
    expect(calls('conversation_add_word')[0].args).toEqual({
      conversation_id: 'c-1',
      turn: 2,
      word: 'cruasán',
    })
  })

  it('turns the input off at the turn limit and offers the summary', async () => {
    fake.answers.set('conversation_turn', () =>
      Promise.reject({
        code: 'turn_cap_reached',
        message: 'This conversation has reached its turn limit. End it to see your summary.',
        action: null,
      }),
    )
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    const box = await screen.findByRole('textbox', { name: 'Your message' })
    fireEvent.change(box, { target: { value: 'Una más.' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    expect(
      await screen.findByText('This conversation has reached its turn limit. End it to see your summary.'),
    ).toBeInTheDocument()
    expect(screen.queryByRole('textbox', { name: 'Your message' })).toBeNull()
    expect(screen.getByRole('button', { name: 'End conversation' })).toBeInTheDocument()
  })

  it('has no input once the conversation has closed', async () => {
    fake.answers.set('conversation_get', () => state({ closed: true, turn: 12, turn_label: 'Turn 12 of 12' }))
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    expect(await screen.findByText('Turn 12 of 12')).toBeInTheDocument()
    expect(screen.queryByRole('textbox', { name: 'Your message' })).toBeNull()
    expect(screen.getByText('This conversation is over. End it to see your summary.')).toBeInTheDocument()
  })

  it('records a spoken turn and puts what was heard in the input, sent as spoken', async () => {
    fake.answers.set('mic_start', () => null)
    fake.answers.set('mic_stop', () => ({ id: 'take-1', duration_ms: 1000 }))
    fake.answers.set('conversation_transcribe', () => ({
      text: 'Hola, quiero una café.',
      transcriber: 'provider',
      cached: false,
      notice: null,
    }))
    fake.answers.set('conversation_turn', () => {
      fake.answers.set('conversation_get', () => AFTER_TURN)
      return TURN_RESULT
    })
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Speak' }))
    await waitFor(() => expect(calls('mic_start')).toHaveLength(1))
    expect(calls('mic_start')[0].args).toEqual({ max_s: 30 })
    const form = screen.getByRole('textbox', { name: 'Your message' }).closest('form') as HTMLElement
    fireEvent.click(await within(form).findByRole('button', { name: 'Stop' }))
    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: 'Your message' })).toHaveValue('Hola, quiero una café.'),
    )
    expect(calls('conversation_transcribe')[0].args).toEqual({
      conversation_id: 'c-1',
      recording_id: 'take-1',
      local: false,
    })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(calls('conversation_turn')).toHaveLength(1))
    expect(calls('conversation_turn')[0].args.spoken).toBe(true)
  })
})

describe('The summary', () => {
  async function ended(result: unknown) {
    fake.answers.set('conversation_end', () => result)
    render(<Chat conversationId="c-1" lang="es" onExit={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'End conversation' }))
  }

  it('shows the summary, the mistakes, the new items, the XP and the cost', async () => {
    await ended(summary())
    expect(await screen.findByText(/You greeted the waiter/)).toBeInTheDocument()
    expect(screen.getByText('un café')).toBeInTheDocument()
    expect(screen.getByText('una tostada con tomate')).toBeInTheDocument()
    expect(screen.getByText('7 XP earned')).toBeInTheDocument()
    expect(screen.getByText('This conversation: $0.0079')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Summarise again' })).toBeNull()
  })

  it('says so when there are no mistakes', async () => {
    await ended(summary({ mistakes: [], items: [] }))
    expect(await screen.findByText('No mistakes to review. Well done.')).toBeInTheDocument()
  })

  it('offers Summarise again after an unusable summary, and one press makes one request', async () => {
    await ended(
      summary({
        summary_en: null,
        fallback: true,
        error: { code: 'ai_invalid', message: 'The AI answer could not be used.', action: null },
      }),
    )
    expect(await screen.findByText('The AI answer could not be used.')).toBeInTheDocument()
    expect(screen.getByText(/these are the corrections from your conversation/)).toBeInTheDocument()
    fake.answers.set('conversation_end', () => summary())
    fireEvent.click(screen.getByRole('button', { name: 'Summarise again' }))
    expect(await screen.findByText(/You greeted the waiter/)).toBeInTheDocument()
    expect(calls('conversation_end')).toHaveLength(2)
    expect(screen.queryByRole('button', { name: 'Summarise again' })).toBeNull()
  })
})

describe('The Conversation tab', () => {
  const LIST = {
    scenarios: [
      {
        id: 'cafe',
        title_en: 'At a café',
        cefr: 'A1',
        partner_role_en: 'the waiter',
        learner_role_en: 'a customer',
        setting_en: 'a small café in Madrid in the morning',
        goals: [{ id: 'greet', text_en: 'Greet the waiter' }],
        turn_cap: 12,
        unfinished: null,
      },
    ],
    ready: true,
    needs_setup: false,
    message: null,
  }

  it('lists the scenarios and starts one, with no AI call', async () => {
    fake.answers.set('scenario_list', () => LIST)
    fake.answers.set('conversation_start', () => state())
    const onOpen = vi.fn()
    render(<ConversationList lang="es" onOpen={onOpen} onBack={() => {}} />)
    expect(await screen.findByText('At a café')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Start' }))
    await waitFor(() => expect(onOpen).toHaveBeenCalledWith('c-1'))
    expect(calls('conversation_start')[0].args).toEqual({ lang: 'es', scenario_id: 'cafe' })
    expect(calls('conversation_turn')).toHaveLength(0)
  })

  it('offers Continue for an unfinished conversation', async () => {
    fake.answers.set('scenario_list', () => ({
      ...LIST,
      scenarios: [
        {
          ...LIST.scenarios[0],
          unfinished: { conversation_id: 'c-9', turn: 5, cap: 12, label: 'Continue: At a café, turn 5' },
        },
      ],
    }))
    const onOpen = vi.fn()
    render(<ConversationList lang="es" onOpen={onOpen} onBack={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Continue: At a café, turn 5' }))
    expect(onOpen).toHaveBeenCalledWith('c-9')
  })

  it('says so, with no Start, when there is no connection and no local model', async () => {
    fake.answers.set('scenario_list', () => ({
      ...LIST,
      ready: false,
      message: 'Conversations need a connection or a local model.',
    }))
    render(<ConversationList lang="es" onOpen={() => {}} onBack={() => {}} />)
    expect(await screen.findByText('Conversations need a connection or a local model.')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Start' })).toBeNull()
  })

  it('opens the short AI panel first, before the consent dialog, while AI is not set up', async () => {
    fake.answers.set('scenario_list', () => ({ ...LIST, ready: false, needs_setup: true }))
    render(<ConversationList lang="es" onOpen={() => {}} onBack={() => {}} />)
    const panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(
      within(panel).getByText('A conversation uses AI: about $0.005 a turn with publik API, free with a local model.'),
    ).toBeInTheDocument()
    expect(screen.queryByRole('dialog', { name: 'Set up AI features' })).toBeNull()
    expect(calls('ai_consent_accept')).toHaveLength(0)
    expect(screen.queryByRole('button', { name: 'Start' })).toBeNull()
  })
})
