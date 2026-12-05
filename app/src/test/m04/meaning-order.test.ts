// No word of a Match the pairs sits beside its own meaning (changed after testing, 2026-12-03,
// when word 1 lined up with its meaning A): an order with any meaning on its own word's row is
// not used, and each meaning moves one row up from its word instead.

import { describe, expect, it } from 'vitest'

import { meaningOrder } from '../../screens/Lesson/draft'

describe('the rows of the meanings', () => {
  it('keeps an order with no meaning on its own row', () => {
    expect(meaningOrder(4, [2, 0, 3, 1])).toEqual([2, 0, 3, 1])
    expect(meaningOrder(4, [1, 0, 3, 2])).toEqual([1, 0, 3, 2])
  })

  it('turns down an order with one meaning beside its word', () => {
    expect(meaningOrder(4, [0, 2, 3, 1])).toEqual([1, 2, 3, 0])
    expect(meaningOrder(4, [1, 0, 2, 3])).toEqual([1, 2, 3, 0])
  })

  it('turns down the words own order and a broken one', () => {
    expect(meaningOrder(4, [0, 1, 2, 3])).toEqual([1, 2, 3, 0])
    expect(meaningOrder(4, [1, 1, 2, 3])).toEqual([1, 2, 3, 0])
    expect(meaningOrder(4)).toEqual([1, 2, 3, 0])
  })
})
