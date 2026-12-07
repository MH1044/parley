// Module 20, acceptance test 5 (docs/modules/20-warmth.md): each tone has 48 samples a
// millisecond, starts and ends at 0, peaks within 1% of its level, crosses zero about twice per
// cycle of its frequency, and two calls give identical samples.

import { describe, expect, it } from 'vitest'
import { chime, goalChime, peakOf, RATE, tick, tone } from '../../sound/tones'

/** Sign changes between non-zero samples, a second. */
function crossingsPerSecond(samples: Int16Array): number {
  let crossings = 0
  let last = 0
  for (const sample of samples) {
    if (sample === 0) continue
    if (last !== 0 && Math.sign(sample) !== Math.sign(last)) crossings += 1
    last = sample
  }
  return (crossings * RATE) / samples.length
}

function peak(samples: Int16Array): number {
  return samples.reduce((top, sample) => Math.max(top, Math.abs(sample)), 0)
}

/** A note checked on its own: length, ends at zero, peak and frequency. */
function expectNote(samples: Int16Array, ms: number, level: number, hz: number) {
  expect(samples.length).toBe(48 * ms)
  expect(samples[0]).toBe(0)
  expect(samples[samples.length - 1]).toBe(0)
  expect(Math.abs(peak(samples) - peakOf(level))).toBeLessThanOrEqual(peakOf(level) / 100)
  expect(Math.abs(crossingsPerSecond(samples) - 2 * hz)).toBeLessThanOrEqual(0.02 * 2 * hz)
}

describe('The answer tones', () => {
  it('a tick: 2,000 Hz, 40 ms, peak 15%', () => {
    expectNote(tick(), 40, 15, 2000)
  })

  it('a wrong answer: 220 Hz, 160 ms, peak 12%', () => {
    expectNote(tone(), 160, 12, 220)
  })

  it('the chime: three notes of 110 ms at 523, 659 and 784 Hz, each starting and ending at zero', () => {
    const samples = chime()
    expect(samples.length).toBe(48 * 330)
    ;[523, 659, 784].forEach((hz, n) => {
      expectNote(samples.slice(n * 48 * 110, (n + 1) * 48 * 110), 110, 20, hz)
    })
  })

  it('the goal chime: the chime and 1,047 Hz', () => {
    const samples = goalChime()
    expect(samples.length).toBe(48 * 440)
    expect(samples.slice(0, 48 * 330)).toEqual(chime())
    expectNote(samples.slice(48 * 330), 110, 20, 1047)
  })

  it('makes the same samples every time', () => {
    expect(tick()).toEqual(tick())
    expect(tone()).toEqual(tone())
    expect(goalChime()).toEqual(goalChime())
  })
})
