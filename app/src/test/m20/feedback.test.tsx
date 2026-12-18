// Module 20, Scope 1 and 2 (docs/modules/20-warmth.md, acceptance tests 3 and 4): a right answer
// shows its praise line and keeps the verdict word Correct; a wrong one reads Not quite, says what
// the answer is and that it will come back; module 03's own messages show exactly as before.

import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }))
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  once: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}))

import ResultSheet from '../../components/ResultSheet'
import type { Grade } from '../../api/commands'

afterEach(cleanup)

function grade(fields: Partial<Grade>): Grade {
  return { verdict: 'correct', tags: [], message: null, corrected: null, words: [], rating: 3, ...fields }
}

function sheet(given: Grade) {
  render(<ResultSheet grade={given} onIWasRight={() => {}} />)
  return screen.getByRole('region', { name: 'Result' })
}

describe('The result line', () => {
  it('praises a right answer and keeps the verdict word', () => {
    const result = sheet(grade({ feedback: { kind: 'plain', variant: 2, again_soon: false } }))
    expect(within(result).getByText('Correct')).toBeInTheDocument()
    expect(within(result).getByText('Well done.')).toBeInTheDocument()
  })

  it('names what was done when Parley knows it', () => {
    const lines: [string, string][] = [
      ['came_back', 'You got it this time.'],
      ['tricky', 'Nice, that one was tricky.'],
      ['article', 'Right, and the article too.'],
      ['accents', 'Right, accents and all.'],
    ]
    for (const [kind, line] of lines) {
      const result = sheet(grade({ feedback: { kind: kind as never, variant: 0, again_soon: false } }))
      expect(within(result).getByText(line)).toBeInTheDocument()
      cleanup()
    }
  })

  it('says Not quite, what the word means and that it comes back', () => {
    const result = sheet(
      grade({
        verdict: 'wrong',
        rating: 1,
        corrected: 'meat',
        feedback: { kind: 'meaning', variant: 0, target: 'La viande', meaning: 'meat', again_soon: true },
      }),
    )
    expect(within(result).getByText('Not quite')).toBeInTheDocument()
    expect(within(result).getByText('La viande is meat.')).toBeInTheDocument()
    expect(within(result).getByText("You'll see it again soon.")).toBeInTheDocument()
    expect(within(result).queryByText('Correct answer: meat')).toBeNull()
  })

  it('names the missing word of a gap and a correct answer of a sentence', () => {
    let result = sheet(
      grade({ verdict: 'wrong', rating: 1, feedback: { kind: 'gap', variant: 0, target: 'viande', again_soon: true } }),
    )
    expect(within(result).getByText('The missing word is viande.')).toBeInTheDocument()
    cleanup()
    result = sheet(
      grade({
        verdict: 'wrong',
        rating: 1,
        corrected: 'Je mange de la viande.',
        feedback: { kind: 'answer', variant: 0, target: 'Je mange de la viande.', again_soon: false },
      }),
    )
    expect(within(result).getByText('A correct answer: Je mange de la viande.')).toBeInTheDocument()
    expect(within(result).queryByText("You'll see it again soon.")).toBeNull()
  })

  it("keeps module 03's messages exactly", () => {
    let result = sheet(
      grade({ verdict: 'almost', rating: 2, message: 'Almost: mind the accent: legumes', corrected: 'légumes' }),
    )
    expect(within(result).getByText('Almost: mind the accent: legumes')).toBeInTheDocument()
    cleanup()
    result = sheet(
      grade({
        verdict: 'wrong',
        rating: 1,
        message: 'Día is masculine: el día.',
        corrected: 'el día',
        feedback: { kind: 'word', variant: 0, target: 'el día', meaning: 'Day', again_soon: true },
      }),
    )
    expect(within(result).getByText('Día is masculine: el día.')).toBeInTheDocument()
    expect(within(result).queryByText('Day is el día.')).toBeNull()
    expect(within(result).getByText("You'll see it again soon.")).toBeInTheDocument()
  })
})

describe('Where the answer differs', () => {
  function withGiven(given: string, fields: Partial<Grade>) {
    render(<ResultSheet grade={grade(fields)} given={given} onIWasRight={() => {}} />)
    return screen.getByRole('region', { name: 'Result' })
  }

  it('marks the missing letter and says so for a screen reader', () => {
    const result = withGiven('Je peu parler', {
      verdict: 'almost',
      rating: 2,
      corrected: 'Je peux parler',
    })
    expect(within(result).getByText('You wrote:')).toBeInTheDocument()
    const marks = result.querySelectorAll('mark')
    expect(Array.from(marks).map((m) => m.textContent)).toEqual(['x'])
    expect(
      within(result).getByText(
        'Differences. In your answer: nothing. In the correct answer: “x”.',
      ),
    ).toHaveClass('visually-hidden')
  })

  it('marks a whole wrong word on both sides', () => {
    const result = withGiven('I eat cheese', { verdict: 'wrong', rating: 1, corrected: 'I eat bread' })
    expect(Array.from(result.querySelectorAll('mark')).map((m) => m.textContent)).toEqual(['cheese', 'bread'])
  })

  it('shows nothing extra when the answer is the same, right, or not given', () => {
    let result = withGiven('Je peux', { verdict: 'almost', rating: 2, corrected: 'Je peux' })
    expect(result.querySelector('.answer-diff')).toBeNull()
    cleanup()
    result = withGiven('Je peu', { verdict: 'correct', corrected: 'Je peux' })
    expect(result.querySelector('.answer-diff')).toBeNull()
    cleanup()
    result = sheet(grade({ verdict: 'wrong', rating: 1, corrected: 'Je peux' }))
    expect(result.querySelector('.answer-diff')).toBeNull()
  })

  it('is static: no animation class on the difference lines', () => {
    const result = withGiven('cafe', { verdict: 'wrong', rating: 1, corrected: 'café' })
    expect(result.querySelector('.answer-diff')?.className).toBe('answer-diff')
    expect(result.querySelector('mark')).toHaveClass('diff')
  })
})
