import { describe, expect, it } from 'vitest'
import { changedText, diffAnswers } from './answerDiff'

const changed = (segments: { text: string; changed: boolean }[]) =>
  segments.filter((s) => s.changed).map((s) => s.text)

describe('diffAnswers', () => {
  it('marks nothing when the answers are the same', () => {
    const diff = diffAnswers('I eat bread', 'I eat bread')
    expect(diff.differs).toBe(false)
    expect(diff.given).toEqual([{ text: 'I eat bread', changed: false }])
  })

  it('marks only the missing letter of a near miss', () => {
    const diff = diffAnswers('Je peu parler', 'Je peux parler')
    expect(changed(diff.given)).toEqual([])
    expect(changed(diff.correct)).toEqual(['x'])
    expect(diff.differs).toBe(true)
  })

  it('marks a wrong letter on both sides', () => {
    const diff = diffAnswers('Ich habe Hunger', 'Ich habe Hunde')
    expect(changed(diff.given)).toEqual(['g', 'r'])
    expect(changed(diff.correct)).toEqual(['d'])
  })

  it('treats a missing accent or a changed case as a difference', () => {
    expect(changed(diffAnswers('cafe', 'café').correct)).toEqual(['é'])
    expect(changed(diffAnswers('le chat', 'Le chat').correct)).toEqual(['L'])
  })

  it('marks a whole word that is not close to the right one', () => {
    const diff = diffAnswers('I eat cheese', 'I eat bread')
    expect(changed(diff.given)).toEqual(['cheese'])
    expect(changed(diff.correct)).toEqual(['bread'])
  })

  it('marks a missing and an extra word', () => {
    expect(changed(diffAnswers('I eat bread', 'I eat the bread').correct)).toEqual(['the'])
    expect(changed(diffAnswers('I eat the red bread', 'I eat the bread').given)).toEqual(['red'])
  })

  it('keeps the spaces so each side reads as the sentence', () => {
    const diff = diffAnswers('I eat cheese', 'I eat bread')
    expect(diff.given.map((s) => s.text).join('')).toBe('I eat cheese')
    expect(diff.correct.map((s) => s.text).join('')).toBe('I eat bread')
  })

  it('reads the changed parts out for a screen reader', () => {
    const diff = diffAnswers('Je peu parler', 'Je peux parler')
    expect(changedText(diff.correct)).toBe('“x”')
    expect(changedText(diff.given)).toBe('')
  })
})
