// A gap that asks for another form of its word names the word in its hint ("can (pouvoir)"),
// so the learner knows which verb to put in the right form (added after testing, 2026-12-03); a
// gap whose answer is the word itself shows the meaning alone.

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }))
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import ExerciseView from '../../screens/Lesson/ExerciseView'
import { EMPTY_DRAFT, lemmaToForm } from '../../screens/Lesson/draft'

afterEach(cleanup)

function help() {
  return { hint: true, letter: null, letterAsked: false, onHint: () => {}, onLetter: () => {} }
}

function gap(itemId: string, answer: string) {
  return {
    id: 'e1',
    item_id: itemId,
    facet: 'productive' as const,
    origin: 'template' as const,
    type: 'fill_gap' as const,
    sentence: 'Je ne ___ pas vous aider.',
    answer,
    full_sentence: `Je ne ${answer} pas vous aider.`,
    hint_en: 'can',
  }
}

describe('the hint of a gap', () => {
  it('names the verb when the gap wants another form of it', () => {
    render(
      <ExerciseView
        exercise={gap('fr.a1.u04.s03#l:pouvoir', 'peux')}
        lang="fr"
        language="French"
        wordBank={false}
        draft={EMPTY_DRAFT}
        checked={false}
        onDraft={() => {}}
        help={help()}
      />,
    )
    expect(screen.getByText('(pouvoir)')).toBeInTheDocument()
    expect(screen.getByText('can')).toBeInTheDocument()
  })

  it('shows the meaning alone when the answer is the word itself', () => {
    expect(lemmaToForm('fr.a1.u04.s03#l:chercher', 'chercher')).toBeNull()
    expect(lemmaToForm('fr.a1.u04.s03#e:7', 'peux')).toBeNull()
    expect(lemmaToForm('fr.a1.u04.s03#l:pouvoir', 'peux')).toBe('pouvoir')
  })
})
