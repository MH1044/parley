import { useEffect, useId, useState } from 'react'
import {
  errorMessage,
  placementAnswer,
  placementChoose,
  type Answer,
  type PlacementOutcome,
  type PlacementQuestion,
} from '../../api/commands'
import MatchPairs from '../../components/MatchPairs'
import { t } from '../../strings'
import { choosePair, meaningOrder, pairKey, type HalfPair } from '../Lesson/draft'

interface Props {
  first: PlacementQuestion
  /** The course language's code, for the `lang` attributes. */
  lang: string
  /** The course language's English name. */
  language: string
  onDone: () => void
}

interface Pairs {
  made: [number, number][]
  half: HalfPair | null
}

const NO_PAIRS: Pairs = { made: [], half: null }

/**
 * The placement test (module 18): "Question 4 of 15" with a progress bar, then one question at a
 * time, a typed translation into English or into the course language, a gap in one of the
 * skill's sentences with the sentence's English, or four words to match with their meanings.
 * At the end, the score and where the learner starts, with the choice of starting at Unit 1;
 * nothing is recorded until they choose.
 */
export default function Placement({ first, lang, language, onDone }: Props) {
  const [question, setQuestion] = useState<PlacementQuestion>(first)
  const [text, setText] = useState('')
  const [pairs, setPairs] = useState<Pairs>(NO_PAIRS)
  const [outcome, setOutcome] = useState<PlacementOutcome | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const answerId = useId()
  const exercise = question.exercise

  async function answer(given: Answer) {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      const step = await placementAnswer(question.session_id, given)
      if (step?.next) {
        setQuestion(step.next)
        setText('')
        setPairs(NO_PAIRS)
      } else if (step?.result) {
        setOutcome(step.result)
      }
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  async function choose(fromUnitOne: boolean) {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await placementChoose(question.session_id, fromUnitOne)
      onDone()
    } catch (reason) {
      setError(errorMessage(reason))
      setBusy(false)
    }
  }

  // A match the pairs question takes module 04's keys: a number and a letter make a pair, and
  // Backspace lets go of a half-made one.
  useEffect(() => {
    if (outcome || exercise.type !== 'match_pairs') return
    const count = exercise.pairs.length
    const rows = meaningOrder(count, exercise.english_order)
    function onKey(event: KeyboardEvent) {
      if (event.ctrlKey || event.metaKey || event.altKey) return
      if (event.key === 'Backspace') {
        event.preventDefault()
        setPairs((current) => ({ ...current, half: null }))
        return
      }
      const choice = pairKey(event.key, count, rows)
      if (choice) {
        event.preventDefault()
        setPairs((current) => {
          const next = choosePair({ text: '', choice: null, tiles: [], pairs: current.made, half: current.half }, choice)
          return { made: next.pairs, half: next.half }
        })
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [exercise, outcome])

  if (outcome) {
    const where = { n: outcome.start_unit, title: outcome.start_unit_title }
    const scored = outcome.right !== undefined && outcome.asked !== undefined
    const score = { right: outcome.right ?? 0, asked: outcome.asked ?? 0 }
    const sentence = scored
      ? outcome.label === 'Pre-A1'
        ? t('placement.result_score_pre_a1', { ...score, ...where })
        : t('placement.result_score', { ...score, label: outcome.label, ...where })
      : outcome.label === 'Pre-A1'
        ? t('placement.result_pre_a1', where)
        : t('placement.result', { label: outcome.label, ...where })
    return (
      <main className="onboarding placement">
        <h1>{t('placement.title')}</h1>
        <p className="placement-result">{sentence}</p>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <div className="actions">
          {outcome.start_unit > 1 ? (
            <>
              <button type="button" className="primary" autoFocus disabled={busy} onClick={() => void choose(false)}>
                {t('placement.start_at', { n: outcome.start_unit })}
              </button>
              <button type="button" disabled={busy} onClick={() => void choose(true)}>
                {t('placement.start_at_one')}
              </button>
            </>
          ) : (
            <button type="button" className="primary" autoFocus disabled={busy} onClick={() => void choose(false)}>
              {t('placement.go')}
            </button>
          )}
        </div>
      </main>
    )
  }

  const total = question.total
  const matching = exercise.type === 'match_pairs'
  const complete = matching && pairs.made.length === exercise.pairs.length
  const typedAnswer = (): Answer => ({ text })
  const next = () => void answer(matching ? { pairs: pairs.made } : typedAnswer())
  // A skill the test comes back to may ask a word into the course language.
  const intoTarget = exercise.type === 'translate_to_target' || exercise.type === 'fill_gap'
  const heading =
    exercise.type === 'translate_to_target'
      ? t('exercise.translate_to_target', { language })
      : exercise.type === 'fill_gap'
        ? t('exercise.fill_gap')
        : exercise.type === 'match_pairs'
          ? t('exercise.match_pairs')
          : t('exercise.translate_to_en')
  const prompt =
    exercise.type === 'translate_to_target'
      ? exercise.prompt_en
      : exercise.type === 'translate_to_en'
        ? exercise.prompt_target
        : exercise.type === 'fill_gap'
          ? exercise.sentence
          : ''
  return (
    <main className="onboarding placement">
      <h1>{t('placement.title')}</h1>
      <p className="counter">
        {total ? t('placement.question_of', { n: question.n, total }) : t('placement.question', { n: question.n })}
      </p>
      {total ? (
        <progress
          className="placement-progress"
          aria-label={t('placement.progress')}
          aria-valuenow={question.n}
          aria-valuemax={total}
          value={question.n}
          max={total}
        />
      ) : null}
      <h2>{heading}</h2>
      {matching ? (
        <MatchPairs
          key={question.n}
          pairs={exercise.pairs}
          rows={meaningOrder(exercise.pairs.length, exercise.english_order)}
          matched={pairs.made}
          half={pairs.half}
          disabled={busy}
          onChoose={(choice) =>
            setPairs((current) => {
              const made = choosePair({ text: '', choice: null, tiles: [], pairs: current.made, half: current.half }, choice)
              return { made: made.pairs, half: made.half }
            })
          }
          onStartOver={() => setPairs(NO_PAIRS)}
        />
      ) : (
        <>
          <p className="prompt" lang={exercise.type === 'translate_to_target' ? 'en' : lang}>
            {prompt}
          </p>
          {exercise.type === 'fill_gap' && question.sentence_en && (
            <p className="hint" lang="en">
              {t('placement.in_english', { sentence: question.sentence_en })}
            </p>
          )}
          <div className="answer">
            <label htmlFor={answerId}>{t('exercise.answer')}</label>
            {/* A new box for every question, so `autoFocus` puts the cursor in it however the last
                one was answered: a click on Next or I don't know moves the focus to that button,
                which is disabled while the answer is sent, and nothing else would bring it back. */}
            <input
              key={question.n}
              id={answerId}
              type="text"
              lang={intoTarget ? lang : 'en'}
              value={text}
              autoComplete="off"
              spellCheck={false}
              autoFocus
              onChange={(event) => setText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault()
                  void answer(typedAnswer())
                }
              }}
            />
          </div>
        </>
      )}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <div className="actions">
        <button type="button" className="primary" disabled={busy || (matching && !complete)} onClick={next}>
          {t('placement.next')}
        </button>
        <button type="button" disabled={busy} onClick={() => void answer({ text: '' })}>
          {t('placement.dont_know')}
        </button>
      </div>
    </main>
  )
}
