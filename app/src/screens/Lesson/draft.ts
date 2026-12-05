// What the learner has entered for the current exercise, and the answer it makes.

import type { Answer, Exercise } from '../../api/commands'

/**
 * One side of a pair, chosen and waiting for the other: a word by its index, or a meaning by the
 * index of the pair it belongs to (match_pairs).
 */
export interface HalfPair {
  side: 'word' | 'meaning'
  index: number
}

export interface Draft {
  text: string
  choice: number | null
  tiles: number[]
  /** Pairs made: [word index, index of the pair whose meaning was chosen]. */
  pairs: [number, number][]
  half: HalfPair | null
}

export const EMPTY_DRAFT: Draft = { text: '', choice: null, tiles: [], pairs: [], half: null }

/**
 * Whether a typed exercise is answered from tiles: Tiles is chosen and the exercise has tiles
 * (`tiles`, from `tilesFor`; without them, the tiles a translation into the course language
 * carries).
 */
export function usesWordBank(exercise: Exercise, wordBank: boolean, tiles?: string[] | null): boolean {
  const given = tiles ?? (exercise.type === 'translate_to_target' ? exercise.tiles : null)
  return wordBank && (given?.length ?? 0) > 0
}

/** The exercise's answer is typed (or built from tiles), not chosen or matched or spoken. */
export function isTyped(exercise: Exercise): boolean {
  return (
    exercise.type === 'translate_to_target' ||
    exercise.type === 'translate_to_en' ||
    exercise.type === 'fill_gap' ||
    exercise.type === 'listen_type'
  )
}

/**
 * The first letter of a typed exercise's expected answer, for "Starts with v" (the gap's word,
 * or the first accepted sentence, past any opening "¿" or "¡"); null for any other exercise.
 */
export function firstLetter(exercise: Exercise): string | null {
  let expected: string | undefined
  switch (exercise.type) {
    case 'fill_gap':
      expected = exercise.answer
      break
    case 'translate_to_target':
      expected = exercise.accepted[0] ?? exercise.target
      break
    case 'translate_to_en':
      expected = exercise.accepted[0]
      break
    case 'listen_type':
      expected = exercise.accepted[0] ?? exercise.text
      break
    default:
      return null
  }
  return expected?.match(/\p{L}/u)?.[0] ?? null
}

/** The answer a draft gives, or null while there is none to check yet. */
export function answerOf(
  exercise: Exercise,
  draft: Draft,
  wordBank: boolean,
  tiles?: string[] | null,
): Answer | null {
  switch (exercise.type) {
    case 'pick_meaning':
      return draft.choice === null ? null : { choice: draft.choice }
    case 'match_pairs':
      return draft.pairs.length > 0 && draft.pairs.length === exercise.pairs.length
        ? { pairs: draft.pairs }
        : null
    default: {
      const bank = tiles ?? (exercise.type === 'translate_to_target' ? (exercise.tiles ?? []) : [])
      const text = usesWordBank(exercise, wordBank, tiles)
        ? draft.tiles.map((index) => bank[index]).join(' ')
        : draft.text
      return text.trim() === '' ? null : { text }
    }
  }
}

/**
 * The draft after choosing one side of a pair: a side already in a pair changes nothing; the half
 * chosen again is let go; another of the same side takes its place; the other side makes the pair.
 */
export function choosePair(draft: Draft, choice: HalfPair): Draft {
  const column = choice.side === 'word' ? 0 : 1
  if (draft.pairs.some((pair) => pair[column] === choice.index)) return draft
  const half = draft.half
  if (half === null || half.side === choice.side) {
    const same = half !== null && half.index === choice.index
    return { ...draft, half: same ? null : choice }
  }
  const word = choice.side === 'word' ? choice.index : half.index
  const meaning = choice.side === 'meaning' ? choice.index : half.index
  return { ...draft, pairs: [...draft.pairs, [word, meaning]], half: null }
}

/**
 * The rows of the meanings column, top to bottom, as pair indexes: the order the exercise gives
 * when it is every pair once with none on its own word's row; otherwise each meaning one row up
 * from its word (the first at the foot), so no word ever sits beside its own meaning.
 */
export function meaningOrder(count: number, given?: number[]): number[] {
  const own = Array.from({ length: count }, (_, index) => index)
  if (
    given !== undefined &&
    given.length === count &&
    [...given].sort((a, b) => a - b).every((index, at) => index === at) &&
    // No meaning on its own word's row (added after testing, 2026-12-03).
    given.every((index, at) => index !== at)
  ) {
    return [...given]
  }
  return own.map((index) => (index + 1) % count)
}

/**
 * The side a key chooses in a match_pairs exercise of `count` pairs: 1 to the count the word with
 * that number, A to the count's letter (either case) the meaning on that row; any other key none.
 */
export function pairKey(key: string, count: number, rows: number[]): HalfPair | null {
  if (/^[1-9]$/.test(key)) {
    const index = Number(key) - 1
    return index < count ? { side: 'word', index } : null
  }
  if (/^[a-z]$/i.test(key)) {
    const row = key.toLowerCase().charCodeAt(0) - 'a'.charCodeAt(0)
    return row < count && row < rows.length ? { side: 'meaning', index: rows[row] } : null
  }
  return null
}

/**
 * The lemma of a vocabulary item (`<skill>#l:<lemma>`) when a gap asks for another form of it,
 * so the hint can name the word to put in the right form ("can (pouvoir)"); null when the gap's
 * answer is the lemma itself or the item is not a word.
 */
export function lemmaToForm(itemId: string, answer: string): string | null {
  const at = itemId.indexOf('#l:')
  if (at < 0) return null
  const lemma = itemId.slice(at + 3)
  return lemma.toLowerCase() === answer.toLowerCase() ? null : lemma
}

/** The letter of a meanings row: A for the first. */
export function rowLetter(row: number): string {
  return String.fromCharCode('A'.charCodeAt(0) + row)
}

/** Punctuation that opens or closes a word and is not part of a tile. */
const EDGES = /^[¿¡"«“‘'(]+|[.,;:!?"»”’')]+$/gu

/** The words of a text as tiles: split on spaces, without the punctuation at their edges. */
export function wordsOf(text: string): string[] {
  return text
    .split(/\s+/u)
    .map((word) => word.replace(EDGES, ''))
    .filter((word) => word.length > 0)
}

/** A number from a text, the same on every render, to shuffle tiles with. */
function seedOf(text: string): number {
  let hash = 2166136261
  for (const char of text) {
    hash ^= char.codePointAt(0) ?? 0
    hash = Math.imul(hash, 16777619) >>> 0
  }
  return hash
}

/** `items` in an order drawn from `seed` (a small linear congruential generator). */
function shuffled<T>(items: T[], seed: number): T[] {
  const out = [...items]
  let state = seed || 1
  for (let i = out.length - 1; i > 0; i -= 1) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0
    const j = state % (i + 1)
    ;[out[i], out[j]] = [out[j], out[i]]
  }
  return out
}

/** The English and course-language words of a lesson's exercises, for distractor tiles. */
function lessonWords(exercises: Exercise[]): { en: string[]; target: string[] } {
  const en: string[] = []
  const target: string[] = []
  for (const ex of exercises) {
    switch (ex.type) {
      case 'pick_meaning':
        ex.options.forEach((option) => en.push(...wordsOf(option)))
        target.push(...wordsOf(ex.prompt_target))
        break
      case 'translate_to_en':
        en.push(...wordsOf(ex.accepted[0] ?? ''))
        target.push(...wordsOf(ex.prompt_target))
        break
      case 'translate_to_target':
        en.push(...wordsOf(ex.prompt_en))
        target.push(...wordsOf(ex.target))
        break
      case 'fill_gap':
        en.push(...wordsOf(ex.hint_en))
        target.push(...wordsOf(ex.full_sentence))
        break
      case 'listen_type':
      case 'speak':
        target.push(...wordsOf(ex.text))
        break
      case 'match_pairs':
        ex.pairs.forEach(([word, meaning]) => {
          target.push(...wordsOf(word))
          en.push(...wordsOf(meaning))
        })
        break
    }
  }
  return { en, target }
}

/** Up to `count` words of `pool` not equal (ignoring case) to any of `answer`, in pool order. */
function distractors(pool: string[], answer: string[], count: number): string[] {
  const taken = new Set(answer.map((word) => word.toLocaleLowerCase()))
  const out: string[] = []
  for (const word of pool) {
    const key = word.toLocaleLowerCase()
    if (taken.has(key)) continue
    taken.add(key)
    out.push(word)
    if (out.length === count) break
  }
  return out
}

/** How many wrong tiles a typed exercise's tiles include. */
const DISTRACTORS = 3

/**
 * The tiles of a typed exercise (module 17, "Tiles for every typed exercise"): a translation into
 * the course language keeps the tiles its exercise carries; a translation into English, a
 * listening exercise and a gap get the words of their answer and up to three other words of the
 * same language from the rest of the lesson, shuffled the same way on every render. A tiles answer
 * is graded as the text of its tiles, exactly like a typed one. Null for an exercise with no
 * typed answer.
 */
export function tilesFor(exercise: Exercise, exercises: Exercise[]): string[] | null {
  const others = exercises.filter((ex) => ex.id !== exercise.id)
  const { en, target } = lessonWords(others)
  let answer: string[]
  let pool: string[]
  switch (exercise.type) {
    case 'translate_to_target':
      if (exercise.tiles && exercise.tiles.length > 0) return exercise.tiles
      answer = wordsOf(exercise.target)
      pool = target
      break
    case 'translate_to_en':
      answer = wordsOf(exercise.accepted[0] ?? '')
      pool = en
      break
    case 'listen_type':
      answer = wordsOf(exercise.text)
      pool = target
      break
    case 'fill_gap':
      answer = wordsOf(exercise.answer)
      pool = target
      break
    default:
      return null
  }
  if (answer.length === 0) return null
  const wrong = distractors(shuffled(pool, seedOf(`${exercise.id}:pool`)), answer, DISTRACTORS)
  return shuffled([...answer, ...wrong], seedOf(exercise.id))
}

/** The accent and special letters of a course language, for the buttons under a typed answer. */
export function accentsOf(lang: string): string[] {
  switch (lang) {
    case 'fr':
      return ['é', 'è', 'ê', 'à', 'â', 'ç', 'ù', 'û', 'î', 'ô', 'ë', 'ï', 'œ']
    case 'es':
      return ['á', 'é', 'í', 'ó', 'ú', 'ñ', 'ü', '¿', '¡']
    case 'de':
      return ['ä', 'ö', 'ü', 'ß']
    default:
      return []
  }
}
