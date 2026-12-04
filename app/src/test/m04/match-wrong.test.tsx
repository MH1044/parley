// Match the pairs answered wrong (added after testing, 2026-12-03): the pairs made wrong are marked
// (outlined, a cross, and "wrong" in their names), and the result sheet lists the right pairs.

import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'
import MatchPairs from '../../components/MatchPairs'
import ResultSheet from '../../components/ResultSheet'

afterEach(cleanup)

const PAIRS: [string, string][] = [
  ['le pain', 'bread'],
  ['la viande', 'meat'],
  ['le lait', 'milk'],
  ['le café', 'coffee'],
]

describe('a wrong match the pairs', () => {
  it('marks the pairs made wrong once checked', () => {
    // Pairs: 1 bread (right), 2 milk (wrong), 3 meat (wrong), 4 coffee (right).
    render(
      <MatchPairs
        pairs={PAIRS}
        rows={[1, 2, 3, 0]}
        matched={[[0, 0], [1, 2], [2, 1], [3, 3]]}
        half={null}
        disabled
        checked
        onChoose={() => {}}
        onStartOver={() => {}}
      />,
    )
    const words = screen.getByRole('group', { name: 'Words' })
    expect(within(words).getByRole('button', { name: 'le pain, pair 1' })).toBeInTheDocument()
    expect(within(words).getByRole('button', { name: 'la viande, pair 2, wrong' })).toHaveClass('pair-wrong')
    expect(within(words).getByRole('button', { name: 'le lait, pair 3, wrong' })).toHaveClass('pair-wrong')
    expect(within(words).getByRole('button', { name: 'le café, pair 4' })).not.toHaveClass('pair-wrong')
    expect(screen.getAllByText('✗')).toHaveLength(4)
  })

  it('leaves the pairs unmarked before the check', () => {
    render(
      <MatchPairs
        pairs={PAIRS}
        rows={[1, 2, 3, 0]}
        matched={[[1, 2]]}
        half={null}
        onChoose={() => {}}
        onStartOver={() => {}}
      />,
    )
    expect(screen.queryByText('✗')).toBeNull()
  })

  it('lists the right pairs under a wrong verdict', () => {
    render(
      <ResultSheet
        grade={{ verdict: 'wrong', tags: [], message: null, corrected: null, words: [], rating: 1 }}
        exerciseType="match_pairs"
        onIWasRight={() => {}}
        pairs={PAIRS}
      />,
    )
    expect(screen.getByText('Here are the pairs:')).toBeInTheDocument()
    expect(screen.getByText('la viande')).toBeInTheDocument()
    expect(screen.getByText('meat')).toBeInTheDocument()
  })
})
