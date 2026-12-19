// Module 23 UI acceptance tests 9 to 11 (docs/modules/23-two-voice-dialogues.md): the dialogue
// screen shows its lines with their speakers and the learner's two turns as radio groups, checks
// a pick, reads lines with the right voice, and leaves with Back or Finish; on the path, Try a
// dialogue opens it once the unit's last skill is practised. The screens are rendered alone; the
// Tauri bridge answers from a table of the spec's result shapes.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fake = vi.hoisted(() => ({
  answers: new Map<string, (args: Record<string, unknown>) => unknown>(),
  calls: [] as { command: string; args: Record<string, unknown> }[],
  ended: [] as (() => void)[],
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
  listen: vi.fn(async (event: string, handler: () => void) => {
    if (event === 'audio://ended') fake.ended.push(handler)
    return () => {}
  }),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import Dialogue from '../../screens/Dialogue/Dialogue'
import Path from '../../screens/Path/Path'

const BETA_LINE = 'This dialogue has not been checked by a native speaker yet.'

function line(target: string, en: string) {
  return { target, en }
}

function started(options: { beta?: boolean; voice?: boolean } = {}) {
  return {
    session_id: 's-0000000000000023',
    kind: 'dialogue',
    skill_id: 'fr.a1.u03.s04',
    origin: 'template',
    exercises: [],
    attributions: [],
    notice: null,
    ai_error: null,
    voice: options.voice ?? true,
    dialogue: {
      title: 'Au café',
      title_en: 'At the café',
      setting_en: "You are at the counter of Camille's café in Lyon.",
      partner: 'Camille',
      beta: options.beta ?? true,
      lines: [
        { speaker: 'partner', ...line('Bonjour ! Vous voulez un café ou un thé ?', 'Hello! Would you like a coffee or a tea?') },
        {
          speaker: 'you',
          options: [
            line("L'addition, s'il vous plaît.", 'The bill, please.'),
            line("Un café, s'il vous plaît.", 'A coffee, please.'),
            line("Je m'appelle Paul, enchanté.", 'My name is Paul, pleased to meet you.'),
          ],
        },
        { speaker: 'partner', ...line('Voilà ! Vous voulez aussi du gâteau ?', 'Here you go! Would you like some cake too?') },
        {
          speaker: 'you',
          options: [
            line('Un thé, s\'il vous plaît.', 'A tea, please.'),
            line('Oui, un gâteau au chocolat, s\'il vous plaît.', 'Yes, a chocolate cake, please.'),
            line('Le café est très chaud, merci.', 'The coffee is very hot, thank you.'),
          ],
        },
      ],
    },
  }
}

const SUMMARY = {
  learned: [],
  to_watch: [],
  freeze_earned: false,
  perfect_bonus: 0,
  xp: 9,
  correct: 2,
  checked: 2,
  unchecked: 0,
  total: 2,
  streak: 1,
  freezes: 0,
  record_week: false,
  daily_xp: 9,
  goal_xp: 20,
  goal_reached_now: false,
}

/** The right option is the second of each turn; answers are graded as the core would. */
function answerTable(autoplay = false) {
  fake.answers.set('settings_get', () => ({ audio: { answer_sounds: false, autoplay } }))
  fake.answers.set('exercise_submit', (args) => {
    const choice = (args as { answer?: { choice?: number } }).answer?.choice
    const wrongText =
      args.exercise_id === 'q1' ? "Un café, s'il vous plaît." : "Oui, un gâteau au chocolat, s'il vous plaît."
    return choice === 1
      ? { verdict: 'correct', tags: [], words: [] }
      : { verdict: 'wrong', tags: [], words: [], corrected: wrongText }
  })
  fake.answers.set('lesson_finish', () => SUMMARY)
  fake.answers.set('dialogue_say', () => ({ source: 'os', cached: false, notice: null, ai_error: null }))
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
  fake.ended.length = 0
})

afterEach(() => {
  cleanup()
})

const calls = (command: string) => fake.calls.filter((call) => call.command === command).map((call) => call.args)

describe('the dialogue screen (acceptance test 9)', () => {
  it('shows the setting and the partner\'s first line with its speaker, and marks no answer', () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    expect(screen.getByRole('heading', { name: 'Au café' })).toBeInTheDocument()
    expect(screen.getByText("You are at the counter of Camille's café in Lyon.")).toBeInTheDocument()
    expect(screen.getByText('Camille')).toBeInTheDocument()
    expect(screen.getByText('Bonjour ! Vous voulez un café ou un thé ?')).toBeInTheDocument()
    // Only the first of the learner's two turns is open, as a radio group of three.
    const group = screen.getByRole('radiogroup', { name: 'Your reply' })
    expect(within(group).getAllByRole('radio')).toHaveLength(3)
    expect(screen.queryByText('Voilà ! Vous voulez aussi du gâteau ?')).toBeNull()
    expect(screen.getAllByRole('radiogroup')).toHaveLength(1)
    expect(screen.queryByText('Correct')).toBeNull()
  })

  it('marks an unreviewed dialogue as Beta and leaves a reviewed one alone', () => {
    answerTable()
    const first = render(<Dialogue started={started({ beta: true }) as never} onExit={() => {}} />)
    expect(screen.getByText('Beta')).toBeInTheDocument()
    expect(screen.getByText(BETA_LINE)).toBeInTheDocument()
    first.unmount()
    render(<Dialogue started={started({ beta: false }) as never} onExit={() => {}} />)
    expect(screen.queryByText('Beta')).toBeNull()
    expect(screen.queryByText(BETA_LINE)).toBeNull()
  })

  it('keeps Check disabled until a reply is chosen, then shows Correct, the learner\'s line and the partner\'s next line', async () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    const check = screen.getByRole('button', { name: 'Check' })
    expect(check).toBeDisabled()
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    expect(check).toBeEnabled()
    fireEvent.click(check)
    expect(await screen.findByText('Correct')).toBeInTheDocument()
    expect(calls('exercise_submit')).toEqual([
      { session_id: 's-0000000000000023', exercise_id: 'q1', answer: { choice: 1 }, response_ms: null, used_hint: false },
    ])
    expect(screen.getAllByText('You').length).toBeGreaterThan(0)
    expect(screen.getByText("Un café, s'il vous plaît.")).toBeInTheDocument()
    expect(screen.getByText('Voilà ! Vous voulez aussi du gâteau ?')).toBeInTheDocument()
    // The second turn is now open.
    expect(screen.getByRole('radiogroup', { name: 'Your reply' })).toBeInTheDocument()
  })

  it('shows the right line after a wrong pick and carries on', async () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    fireEvent.click(screen.getByRole('radio', { name: "L'addition, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    expect(await screen.findByText('Not quite: this reply fits better.')).toBeInTheDocument()
    expect(screen.getByText("Un café, s'il vous plaît.")).toBeInTheDocument()
    expect(screen.getByText('Voilà ! Vous voulez aussi du gâteau ?')).toBeInTheDocument()
  })

  it('shows a line\'s English on request', () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    expect(screen.queryByText('Hello! Would you like a coffee or a tea?')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Show in English' }))
    expect(screen.getByText('Hello! Would you like a coffee or a tea?')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Hide the English' }))
    expect(screen.queryByText('Hello! Would you like a coffee or a tea?')).toBeNull()
  })

  it('finishes after the second check with the lesson end', async () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    await screen.findByText('Correct')
    expect(screen.queryByRole('button', { name: 'Finish' })).toBeNull()
    fireEvent.click(screen.getByRole('radio', { name: "Oui, un gâteau au chocolat, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    fireEvent.click(await screen.findByRole('button', { name: 'Finish' }))
    await waitFor(() => expect(calls('lesson_finish')).toEqual([{ session_id: 's-0000000000000023' }]))
    expect(calls('exercise_submit').map((args) => args.exercise_id)).toEqual(['q1', 'q2'])
    expect(await screen.findByText(/9 XP|\+9|9/)).toBeInTheDocument()
  })

  it('leaves at once with Back to the path', () => {
    answerTable()
    const onExit = vi.fn()
    render(<Dialogue started={started() as never} onExit={onExit} />)
    fireEvent.click(screen.getByRole('button', { name: 'Back to the path' }))
    expect(onExit).toHaveBeenCalledTimes(1)
    expect(calls('lesson_finish')).toEqual([])
  })

  it('makes no request but the lesson\'s own and opens no dialog', async () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    await screen.findByText('Correct')
    expect(screen.queryByRole('dialog')).toBeNull()
    const used = new Set(fake.calls.map((call) => call.command))
    expect([...used].sort()).toEqual(['exercise_submit', 'settings_get'])
  })
})

describe('voices (acceptance test 10)', () => {
  it('plays a line with its speaker: 0 for the partner, 1 for the learner', async () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: "Play Camille's line" }))
    await waitFor(() =>
      expect(calls('dialogue_say')).toEqual([
        { text: 'Bonjour ! Vous voulez un café ou un thé ?', lang: 'fr', speaker: 0 },
      ]),
    )
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    await screen.findByText('Correct')
    fireEvent.click(screen.getByRole('button', { name: "Play You's line" }))
    await waitFor(() => expect(calls('dialogue_say')[1]).toEqual({ text: "Un café, s'il vous plaît.", lang: 'fr', speaker: 1 }))
    // Nothing played by itself: autoplay is off.
    expect(calls('dialogue_say')).toHaveLength(2)
  })

  it('with autoplay on, a check reads the learner\'s line and then the partner\'s reply', async () => {
    answerTable(true)
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    await waitFor(() => expect(fake.ended.length).toBeGreaterThan(0))
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1))
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    // Autoplay is read once the settings have arrived.
    await new Promise((resolve) => setTimeout(resolve, 0))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    await waitFor(() =>
      expect(calls('dialogue_say')).toEqual([{ text: "Un café, s'il vous plaît.", lang: 'fr', speaker: 1 }]),
    )
    // The partner's reply follows when the first line has ended.
    fake.ended.forEach((handler) => handler())
    await waitFor(() =>
      expect(calls('dialogue_say')[1]).toEqual({ text: 'Voilà ! Vous voulez aussi du gâteau ?', lang: 'fr', speaker: 0 }),
    )
  })

  it('without a voice there is no Play and no call', async () => {
    answerTable(true)
    render(<Dialogue started={started({ voice: false }) as never} onExit={() => {}} />)
    expect(screen.queryByRole('button', { name: /^Play/ })).toBeNull()
    fireEvent.click(screen.getByRole('radio', { name: "Un café, s'il vous plaît." }))
    fireEvent.click(screen.getByRole('button', { name: 'Check' }))
    await screen.findByText('Correct')
    expect(calls('dialogue_say')).toEqual([])
    expect(screen.queryByRole('button', { name: /^Play/ })).toBeNull()
  })
})

describe('the path (acceptance test 11)', () => {
  function pathView(available: boolean) {
    return {
      lang: 'fr',
      units: [
        {
          id: 'fr.a1.u03',
          n: 3,
          title: 'Food and drink',
          cefr: 'A1',
          skills: [
            {
              id: 'fr.a1.u03.s04',
              title: 'Hungry and thirsty',
              can_do: 'I can say that I am hungry.',
              cefr: 'A1',
              state: available ? 'practised' : 'learning',
              mastery: 0.5,
              tested_out: false,
            },
          ],
          banner: 'Camille runs a small café in Lyon.',
          written_story: { skill_id: 'fr.a1.u03.s04', available },
          dialogue: { skill_id: 'fr.a1.u03.s04', available },
        },
      ],
      next_skill_id: null,
      due: 0,
      streak: 0,
      freezes: 0,
      today_xp: 0,
      goal_xp: 20,
    }
  }

  function renderPath(onStart = vi.fn()) {
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    return onStart
  }

  it('Try a dialogue starts the dialogue of the unit, with no AI', async () => {
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => pathView(true))
    fake.answers.set('lesson_start', () => started())
    const onStart = renderPath()
    const unit = (await screen.findByRole('heading', { name: 'Unit 3: Food and drink · A1' })).closest('section') as HTMLElement
    fireEvent.click(within(unit).getByRole('button', { name: 'Try a dialogue' }))
    await waitFor(() => expect(onStart).toHaveBeenCalled())
    expect(calls('lesson_start')).toEqual([{ skill_id: 'fr.a1.u03.s04', mode: 'dialogue' }])
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('is disabled until the unit\'s last skill is practised', async () => {
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => pathView(false))
    renderPath()
    const unit = (await screen.findByRole('heading', { name: 'Unit 3: Food and drink · A1' })).closest('section') as HTMLElement
    expect(within(unit).getByRole('button', { name: 'Try a dialogue' })).toBeDisabled()
    expect(within(unit).getByText('Practise the last skill of this unit first.')).toBeInTheDocument()
  })
})

describe('keyboard and motion (acceptance test 11)', () => {
  it('the replies are native radios of one group, and the first takes focus', () => {
    answerTable()
    render(<Dialogue started={started() as never} onExit={() => {}} />)
    const radios = screen.getAllByRole('radio') as HTMLInputElement[]
    expect(radios.every((radio) => radio.name === radios[0].name)).toBe(true)
    expect(radios[0]).toHaveFocus()
    // The line log is announced politely and nothing animates.
    expect(screen.getByRole('log', { name: 'The dialogue' })).toBeInTheDocument()
    expect(document.querySelector('.animate, .pulse')).toBeNull()
  })
})
