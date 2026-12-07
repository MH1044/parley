// Module 19 UI acceptance tests 9 and 10 (docs/modules/19-offline-stories-and-characters.md): a
// written story's words show their English, the arrow keys move between them, each paragraph's
// English shows on request, and an unreviewed story carries the Beta tag; on the path, Read a
// story opens the written story and the AI story is Fresh story (AI). The screens are rendered
// alone; the Tauri bridge answers from a table of the spec's result shapes.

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

import Path from '../../screens/Path/Path'
import Story from '../../screens/Story/Story'

const BETA_LINE = 'This story has not been checked by a native speaker yet.'

function started(beta: boolean) {
  return {
    session_id: 's-0000000000000019',
    kind: 'story',
    skill_id: 'fr.a1.u03',
    origin: 'template',
    exercises: [],
    attributions: [],
    notice: null,
    ai_error: null,
    story: {
      title: 'Un client au café',
      title_en: 'A customer at the café',
      paragraphs: ['Camille a un petit café à Lyon.'],
      questions: [{ question_en: 'Where is the café?', options: ['In Lyon', 'In Paris'], answer_index: 0, paragraph: 0 }],
    },
    reading: {
      paragraphs: [
        [
          { kind: 'name', surface: 'Camille' },
          { kind: 'text', text: ' ' },
          { kind: 'word', surface: 'a', lemma: 'avoir', en: 'to have' },
          { kind: 'text', text: ' ' },
          { kind: 'word', surface: 'un', lemma: null, en: 'a, one' },
          { kind: 'text', text: ' ' },
          { kind: 'word', surface: 'petit', lemma: null, en: 'small, little' },
          { kind: 'text', text: ' ' },
          { kind: 'word', surface: 'café', lemma: null, en: 'coffee, café' },
          { kind: 'text', text: ' à ' },
          { kind: 'name', surface: 'Lyon' },
          { kind: 'text', text: '.' },
        ],
      ],
      paragraphs_en: ['Camille has a small café in Lyon.'],
      beta,
    },
  }
}

beforeEach(() => {
  fake.answers.clear()
  fake.calls.length = 0
})

afterEach(cleanup)

describe('reading a written story (acceptance test 9)', () => {
  it('shows a word\'s English on a click, and Esc closes it', () => {
    render(<Story started={started(false) as never} onExit={() => {}} />)
    const petit = screen.getByRole('button', { name: 'petit' })
    fireEvent.click(petit)
    expect(screen.getByRole('tooltip')).toHaveTextContent('petit: small, little')
    fireEvent.keyDown(petit, { key: 'Escape' })
    expect(screen.queryByRole('tooltip')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'a' }))
    expect(screen.getByRole('tooltip')).toHaveTextContent('a (avoir): to have')
    fireEvent.click(screen.getByRole('button', { name: 'Camille' }))
    expect(screen.getByRole('tooltip')).toHaveTextContent('Camille: a name')
  })

  it('is one tab stop, and the arrow keys move between its words', () => {
    render(<Story started={started(false) as never} onExit={() => {}} />)
    const words = ['Camille', 'a', 'un', 'petit', 'café', 'Lyon'].map((name) =>
      screen.getByRole('button', { name }),
    )
    expect(words.filter((word) => word.tabIndex === 0)).toEqual([words[0]])
    words[0].focus()
    fireEvent.keyDown(words[0], { key: 'ArrowRight' })
    expect(words[1]).toHaveFocus()
    fireEvent.keyDown(words[1], { key: 'End' })
    expect(words[5]).toHaveFocus()
    fireEvent.keyDown(words[5], { key: 'ArrowLeft' })
    expect(words[4]).toHaveFocus()
  })

  it('shows the paragraph\'s English on request', () => {
    render(<Story started={started(false) as never} onExit={() => {}} />)
    expect(screen.queryByText('Camille has a small café in Lyon.')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Show in English' }))
    expect(screen.getByText('Camille has a small café in Lyon.')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Hide the English' }))
    expect(screen.queryByText('Camille has a small café in Lyon.')).toBeNull()
  })
})

describe('Beta (acceptance test 10)', () => {
  it('marks an unreviewed story', () => {
    render(<Story started={started(true) as never} onExit={() => {}} />)
    expect(screen.getByText('Beta')).toBeInTheDocument()
    expect(screen.getByText(BETA_LINE)).toBeInTheDocument()
  })

  it('leaves a reviewed story unmarked', () => {
    render(<Story started={started(false) as never} onExit={() => {}} />)
    expect(screen.queryByText('Beta')).toBeNull()
    expect(screen.queryByText(BETA_LINE)).toBeNull()
  })
})

describe('the path (acceptance test 8)', () => {
  function pathView() {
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
              state: 'practised',
              mastery: 0.5,
              tested_out: false,
            },
          ],
          story: { skill_id: 'fr.a1.u03.s04', available: true },
          banner: 'Camille runs a small café in Lyon. Today a new customer comes in.',
          written_story: { skill_id: 'fr.a1.u03.s04', available: true },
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

  it('shows the banner, and Read a story opens the written story with no AI', async () => {
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => pathView())
    fake.answers.set('lesson_start', () => started(true))
    const onStart = vi.fn()
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    expect(await screen.findByText('Camille runs a small café in Lyon. Today a new customer comes in.')).toBeInTheDocument()
    const unit = screen.getByRole('heading', { name: 'Unit 3: Food and drink · A1' }).closest('section') as HTMLElement
    // With AI not set up, Fresh story (AI) carries module 16's mark.
    expect(within(unit).getByRole('button', { name: 'Fresh story (AI), uses AI' })).toBeInTheDocument()
    fireEvent.click(within(unit).getByRole('button', { name: 'Read a story' }))
    await waitFor(() => expect(onStart).toHaveBeenCalled())
    expect(fake.calls.filter((call) => call.command === 'lesson_start').map((call) => call.args)).toEqual([
      { skill_id: 'fr.a1.u03.s04', mode: 'written_story' },
    ])
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('Fresh story (AI) opens the short AI panel while AI is not set up, and starts the AI story once it is (acceptance test 11)', async () => {
    fake.answers.set('settings_get', () => ({ ai: { fresh_lessons: true } }))
    fake.answers.set('ai_status', () => ({ provider: 'unset', needs_consent: true }))
    fake.answers.set('path_get', () => pathView())
    fake.answers.set('lesson_start', () => started(true))
    const first = render(
      <Path lang="fr" onStart={() => {}} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />,
    )
    fireEvent.click(await screen.findByRole('button', { name: 'Fresh story (AI), uses AI' }))
    const panel = await screen.findByRole('dialog', { name: 'Uses AI' })
    expect(
      within(panel).getByText('A fresh story uses AI: about $0.01 with publik API, free with a local model.'),
    ).toBeInTheDocument()
    fireEvent.click(within(panel).getByRole('button', { name: 'Not now' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(fake.calls.filter((call) => call.command === 'lesson_start')).toHaveLength(0)
    first.unmount()

    fake.calls.length = 0
    fake.answers.set('ai_status', () => ({ provider: 'publik', needs_consent: false }))
    const onStart = vi.fn()
    render(<Path lang="fr" onStart={onStart} onNothingToReview={() => {}} onStats={() => {}} onSettings={() => {}} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Fresh story (AI)' }))
    await waitFor(() => expect(onStart).toHaveBeenCalled())
    expect(fake.calls.filter((call) => call.command === 'lesson_start').map((call) => call.args)).toEqual([
      { skill_id: 'fr.a1.u03.s04', mode: 'story' },
    ])
  })
})
