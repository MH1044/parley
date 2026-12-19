import { useEffect, useRef, useState } from 'react'
import { reducedMotion } from '../motion'
import { meaningOrder, pairKey, rowLetter, type HalfPair } from '../screens/Lesson/draft'
import { t } from '../strings'

interface Props {
  /** [target, English] pairs as the exercise gives them. */
  pairs: [string, string][]
  /** The meanings column as pair indexes (`english_order`). */
  order?: number[]
  /** How long the round lasts. */
  seconds: number
  /** A dialog is open over the lesson: the clock waits. */
  paused: boolean
  /** The round is over and Continue was pressed: the words (= pair indexes) matched, in order. */
  onDone: (matched: number[]) => void
}

type Phase = 'intro' | 'playing' | 'over'

/** The pair's colour: the page has five, a number is always shown too. */
function colourOf(word: number): string {
  return `pair-${(word % 5) + 1}`
}

/**
 * The lesson's quick round (module 22): eight pairs of words already met, matched against a
 * clock. Nothing is timed before **Start**; a right pair locks at once and a wrong choice is let
 * go; time up, **Skip** or the last pair ends the round, and **Continue** hands back the pairs
 * made. The figure counting down is not read out each second: a screen reader is told the time
 * at the start and at ten seconds left. With reduced motion asked for, the bar is not drawn.
 */
export default function QuickRound({ pairs, order, seconds, paused, onDone }: Props) {
  const [phase, setPhase] = useState<Phase>('intro')
  const [left, setLeft] = useState(seconds * 1000)
  const [matched, setMatched] = useState<number[]>([])
  const [half, setHalf] = useState<HalfPair | null>(null)
  const [miss, setMiss] = useState(false)
  const [spoken, setSpoken] = useState('')
  const [timeUp, setTimeUp] = useState(false)
  const told = useRef(false)
  const count = pairs.length
  const rows = meaningOrder(count, order)

  // The clock: whole time spent while the round is on screen and not paused.
  useEffect(() => {
    if (phase !== 'playing' || paused) return
    let last = Date.now()
    const timer = setInterval(() => {
      const now = Date.now()
      const spent = now - last
      last = now
      setLeft((current) => Math.max(0, current - spent))
    }, 250)
    return () => clearInterval(timer)
  }, [phase, paused])

  useEffect(() => {
    if (phase !== 'playing') return
    if (left <= 10_000 && !told.current && seconds > 10) {
      told.current = true
      setSpoken(t('quick.ten_left'))
    }
    if (left <= 0) {
      setTimeUp(true)
      setPhase('over')
    }
  }, [left, phase, seconds])

  function start() {
    setSpoken(t('quick.starts', { s: seconds }))
    setPhase('playing')
  }

  function end() {
    setPhase('over')
  }

  function choose(choice: HalfPair) {
    if (phase !== 'playing' || paused) return
    setMiss(false)
    if (half === null || half.side === choice.side) {
      setHalf(choice)
      return
    }
    const word = half.side === 'word' ? half.index : choice.index
    const meaning = half.side === 'word' ? choice.index : half.index
    setHalf(null)
    if (word !== meaning) {
      setMiss(true)
      return
    }
    const made = [...matched, word]
    setMatched(made)
    if (made.length === count) end()
  }

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (paused || event.ctrlKey || event.metaKey || event.altKey) return
      if (phase === 'playing') {
        const choice = pairKey(event.key, count, rows)
        if (choice) {
          event.preventDefault()
          choose(choice)
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  const made = (word: number) => matched.includes(word)
  const button = (choice: HalfPair, text: string, key: string, pairNumber?: number) => {
    const done = pairNumber !== undefined
    const pressed = half !== null && half.side === choice.side && half.index === choice.index
    return (
      <button
        key={`${choice.side}-${choice.index}`}
        type="button"
        className={done ? `match matched ${colourOf(pairNumber - 1)}` : 'match'}
        aria-pressed={pressed}
        aria-keyshortcuts={done ? undefined : key}
        aria-label={done ? t('match.paired', { text, n: pairNumber }) : undefined}
        disabled={done || phase !== 'playing'}
        onClick={() => choose(choice)}
      >
        <span className="match-key" aria-hidden="true">
          {done ? pairNumber : key}
        </span>
        <span className="match-text">{text}</span>
      </button>
    )
  }

  const result =
    matched.length === count
      ? t('quick.all', { pairs: count })
      : timeUp
        ? t('quick.time_up', { matched: matched.length, pairs: count })
        : t('quick.some', { matched: matched.length, pairs: count })

  return (
    <div className="quick-round">
      <h1>{t('quick.title')}</h1>
      <p role="status" className="visually-hidden">
        {spoken}
      </p>
      {phase === 'intro' && (
        <>
          <p>{t('quick.intro', { n: count, s: seconds })}</p>
          <div className="actions">
            <button type="button" onClick={() => onDone([])}>
              {t('quick.skip')}
            </button>
            <button type="button" className="primary" autoFocus onClick={start}>
              {t('quick.start')}
            </button>
          </div>
        </>
      )}
      {phase === 'playing' && (
        <>
          <p className="quick-timer" aria-hidden="true">
            {t('quick.seconds', { n: Math.ceil(left / 1000) })}
          </p>
          {!reducedMotion() && (
            <div className="quick-bar" aria-hidden="true">
              <div className="quick-bar-fill" style={{ width: `${(left / (seconds * 1000)) * 100}%` }} />
            </div>
          )}
          <p role="status" className="hint quick-miss">
            {miss ? t('quick.not_that') : ''}
          </p>
        </>
      )}
      {phase !== 'intro' && (
        <div className="match-pairs">
          <div className="match-columns">
            <div className="match-column" role="group" aria-label={t('match.targets')}>
              {pairs.map(([target], index) =>
                button({ side: 'word', index }, target, String(index + 1), made(index) ? index + 1 : undefined),
              )}
            </div>
            <div className="match-column" role="group" aria-label={t('match.meanings')}>
              {rows.map((index, row) =>
                button(
                  { side: 'meaning', index },
                  pairs[index]?.[1] ?? '',
                  rowLetter(row),
                  made(index) ? index + 1 : undefined,
                ),
              )}
            </div>
          </div>
        </div>
      )}
      {phase === 'playing' && (
        <div className="actions">
          <button type="button" onClick={end}>
            {t('quick.skip')}
          </button>
        </div>
      )}
      {phase === 'over' && (
        <>
          <p role="status" className="quick-result">
            {result}
          </p>
          <div className="actions">
            <button type="button" className="primary" autoFocus onClick={() => onDone(matched)}>
              {t('quick.continue')}
            </button>
          </div>
        </>
      )}
    </div>
  )
}
