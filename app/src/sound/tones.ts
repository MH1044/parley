// The answer sounds (docs/modules/20-warmth.md, Design notes): triangle tones made at run time
// with integer maths, so they need no sound file, no dependency and no licence, and every platform
// makes the same samples. Every value below stays an integer well inside a double's exact range.

/** Samples a second. */
export const RATE = 48_000

/** Full scale of a 16-bit sample. */
const FULL = 32_767
/** 2^32, the phase accumulator's range. */
const TURN = 4_294_967_296
/** The phase at which the triangle is at its top. */
const TOP = 2_147_483_648

interface Note {
  hz: number
  ms: number
  /** How long the envelope takes to rise from 0 to its peak; then it falls back to 0 at the end. */
  riseMs: number
  /** The peak, in percent of full scale. */
  level: number
}

/** The peak of a tone of `level` percent, in sample units. */
export function peakOf(level: number): number {
  return Math.floor((FULL * level) / 100)
}

/**
 * One note: a triangle wave from an integer phase accumulator under an integer linear envelope
 * that rises from 0 and falls back to 0 on the last sample, so the note starts and ends at zero
 * and never clicks. The phase starts where the wave reaches its top just as the envelope peaks,
 * so the note reaches its level.
 */
function note({ hz, ms, riseMs, level }: Note): Int16Array {
  const n = (RATE / 1000) * ms
  const rise = (RATE / 1000) * riseMs
  const peak = peakOf(level)
  const step = Math.floor((hz * TURN) / RATE)
  let phase = (((TOP - step * rise) % TURN) + TURN) % TURN
  const out = new Int16Array(n)
  for (let i = 0; i < n; i++) {
    const q = Math.floor(phase / 65_536)
    const wave = q < 32_768 ? 2 * q - 32_768 : 2 * (65_535 - q) - FULL
    const envelope =
      i <= rise ? Math.floor((peak * i) / rise) : Math.floor((peak * (n - 1 - i)) / (n - 1 - rise))
    out[i] = Math.trunc((wave * envelope) / 32_768)
    phase = (phase + step) % TURN
  }
  return out
}

/** Notes one after another. */
function joined(notes: Int16Array[]): Int16Array {
  const out = new Int16Array(notes.reduce((sum, part) => sum + part.length, 0))
  let at = 0
  for (const part of notes) {
    out.set(part, at)
    at += part.length
  }
  return out
}

/** The chime's notes: C, E and G, each 110 ms. */
const CHIME_HZ = [523, 659, 784]
/** The note the goal chime adds: the C above. */
const GOAL_HZ = 1047

/** A right answer: 2,000 Hz, 40 ms, peak 15%. */
export function tick(): Int16Array {
  return note({ hz: 2000, ms: 40, riseMs: 2, level: 15 })
}

/** A wrong answer: 220 Hz, 160 ms, a 10 ms rise, peak 12%. */
export function tone(): Int16Array {
  return note({ hz: 220, ms: 160, riseMs: 10, level: 12 })
}

/** The end of a lesson, review, practice or story: three notes, 110 ms each, peak 20%. */
export function chime(): Int16Array {
  return joined(CHIME_HZ.map((hz) => note({ hz, ms: 110, riseMs: 5, level: 20 })))
}

/** The end of a session that reached the daily goal or mastered a skill: the chime and a higher C. */
export function goalChime(): Int16Array {
  return joined([...CHIME_HZ, GOAL_HZ].map((hz) => note({ hz, ms: 110, riseMs: 5, level: 20 })))
}
