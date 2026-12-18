/**
 * Where a learner's answer differs from the correct one (module 20): both sentences cut into
 * segments, each marked `changed` or not. Words are matched in order; a wrong word that is a near
 * miss of the right one (same place, some letters in common) is compared letter by letter, so
 * "peu" against "peux" marks only the x. Case and accents count: they are differences.
 */
export interface Segment {
  text: string
  changed: boolean
}

export interface AnswerDiff {
  given: Segment[]
  correct: Segment[]
  /** Whether anything differs at all. */
  differs: boolean
}

function lcsPairs<T>(a: T[], b: T[]): [number, number][] {
  const n = a.length
  const m = b.length
  const table: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0))
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1])
    }
  }
  const pairs: [number, number][] = []
  let i = 0
  let j = 0
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      pairs.push([i, j])
      i++
      j++
    } else if (table[i + 1][j] >= table[i][j + 1]) {
      i++
    } else {
      j++
    }
  }
  return pairs
}

/** Join chars into segments, merging neighbours of the same kind. */
function pushSegment(out: Segment[], text: string, changed: boolean) {
  if (text === '') return
  const last = out[out.length - 1]
  if (last && last.changed === changed) last.text += text
  else out.push({ text, changed })
}

function charDiff(given: string, correct: string): [Segment[], Segment[]] {
  const a = Array.from(given)
  const b = Array.from(correct)
  const kept = lcsPairs(a, b)
  const keptA = new Set(kept.map(([i]) => i))
  const keptB = new Set(kept.map(([, j]) => j))
  const left: Segment[] = []
  const right: Segment[] = []
  a.forEach((ch, i) => pushSegment(left, ch, !keptA.has(i)))
  b.forEach((ch, j) => pushSegment(right, ch, !keptB.has(j)))
  return [left, right]
}

/** A near miss: the two words share at least half the letters of the longer one. */
function similar(given: string, correct: string): boolean {
  const common = lcsPairs(Array.from(given), Array.from(correct)).length
  return common * 2 >= Math.max(Array.from(given).length, Array.from(correct).length)
}

export function diffAnswers(given: string, correct: string): AnswerDiff {
  const g = given.trim().split(/\s+/).filter(Boolean)
  const c = correct.trim().split(/\s+/).filter(Boolean)
  const kept = lcsPairs(g, c)
  const left: Segment[] = []
  const right: Segment[] = []
  const space = (out: Segment[]) => pushSegment(out, ' ', false)
  const emit = (out: Segment[], words: Segment[][]) => {
    words.forEach((segments) => {
      if (out.length > 0) space(out)
      segments.forEach((s) => pushSegment(out, s.text, s.changed))
    })
  }
  const wholeWord = (word: string): Segment[] => [{ text: word, changed: true }]
  const plainWord = (word: string): Segment[] => [{ text: word, changed: false }]

  let gi = 0
  let ci = 0
  const gap = (gEnd: number, cEnd: number) => {
    const gRun = g.slice(gi, gEnd)
    const cRun = c.slice(ci, cEnd)
    if (gRun.length === cRun.length) {
      const gWords: Segment[][] = []
      const cWords: Segment[][] = []
      gRun.forEach((word, k) => {
        if (similar(word, cRun[k])) {
          const [l, r] = charDiff(word, cRun[k])
          gWords.push(l)
          cWords.push(r)
        } else {
          gWords.push(wholeWord(word))
          cWords.push(wholeWord(cRun[k]))
        }
      })
      emit(left, gWords)
      emit(right, cWords)
    } else {
      emit(left, gRun.map(wholeWord))
      emit(right, cRun.map(wholeWord))
    }
  }
  for (const [i, j] of kept) {
    gap(i, j)
    emit(left, [plainWord(g[i])])
    emit(right, [plainWord(c[j])])
    gi = i + 1
    ci = j + 1
  }
  gap(g.length, c.length)
  const differs = left.some((s) => s.changed) || right.some((s) => s.changed)
  return { given: left, correct: right, differs }
}

/** The changed parts of one side, joined for a screen reader: `"x", "y"`. */
export function changedText(segments: Segment[]): string {
  return segments
    .filter((s) => s.changed)
    .map((s) => `“${s.text}”`)
    .join(', ')
}
