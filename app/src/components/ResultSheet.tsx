import type { ReactNode } from 'react'
import type {
  AiStatus,
  AppError,
  Exercise,
  ExplainNotes,
  Feedback,
  Grade,
  Verdict,
} from '../api/commands'
import { t, type StringKey } from '../strings'
import { reducedMotion } from '../motion'
import AiMark from './AiMark'
import { aiLabel } from './aiLabel'
import AiBanner from './AiBanner'
import { changedText, diffAnswers, type Segment } from './answerDiff'

const VERDICT_KEYS: Record<Verdict, StringKey> = {
  correct: 'result.correct',
  almost: 'result.almost',
  typo: 'result.typo',
  wrong: 'result.wrong',
  unchecked: 'result.unchecked',
}

/**
 * What Explain shows: the explanation being written, written, or why it could not be; or, without
 * AI (and under an AI error), the course's own notes (module 16).
 */
export type ExplainView =
  | { state: 'loading' }
  | { state: 'done'; text: string; tip: string | null }
  | { state: 'error'; error: AppError }
  | { state: 'notes'; notes: ExplainNotes; error: AppError | null }

interface Props {
  /** The grade to show; none yet while the AI judge decides the first time. */
  grade: Grade | null
  /** The AI judge is deciding: the sheet says "Checking…" and offers nothing. */
  checking?: boolean
  /** The exercise's type: Explain is never offered on a match-the-pairs answer. */
  exerciseType?: Exercise['type']
  /** The Tatoeba author of the exercise's sentence: a name, '' for none, undefined when the
   * sentence is not from Tatoeba. */
  author?: string
  busy?: boolean
  /** The AI status's claim state, for the label of a 402's one link. */
  claimState?: string | null
  /** What Explain shows, once asked for. */
  explain?: ExplainView | null
  onIWasRight: () => void
  /** I was right was pressed: the sheet asks "Accept this answer from now on?" (added after
   * testing), and the answer goes to `onAccept` with whether to remember it. */
  asking?: boolean
  onAccept?: (remember: boolean) => void
  /** Check with AI on an unchecked answer, and Try again after the judge's call failed. */
  onCheckWithAi?: () => void
  /** AI is not set up: Check with AI carries the "AI" mark (module 16). */
  aiMarked?: boolean
  /** Explain, after an answer that was almost right or wrong. */
  onExplain?: () => void
  /** "More detailed explanations: set up AI (optional)" under an explanation from the notes. */
  onSetUpAi?: () => void
  /** Reconnect succeeded: the new status. */
  onStatus?: (status: AiStatus) => void
  /** Play and Slow for the correct answer, when it is in the course language (module 09). */
  answerPlay?: ReactNode
  /** The exercise's first accepted answer, shown under a Not checked verdict. */
  modelAnswer?: string | null
  /** The right pairs of a match the pairs answered wrong, shown under the verdict. */
  pairs?: [string, string][] | null
  /** What the learner typed, to set against the correct answer where they differ (module 20). */
  given?: string | null
}

/** A sentence with the parts that differ in a mark: underlined and bold, not only coloured. */
function Marked({ segments }: { segments: Segment[] }) {
  return (
    <>
      {segments.map((s, i) =>
        s.changed ? (
          <mark key={i} className="diff">
            {s.text}
          </mark>
        ) : (
          <span key={i}>{s.text}</span>
        ),
      )}
    </>
  )
}

/**
 * The verdict of a checked answer, read out as it appears: the verdict line, the reason, the
 * correct answer, and the sheet's own buttons. An unchecked answer shows a correct answer, the
 * exercise's first accepted one, under the learner's own, and offers Check with AI (or, when the
 * AI judge's call failed, says why, as the AI banner does) and I was right; an answer that was
 * almost right or wrong offers Explain. While the AI judge decides, the same sheet says "Checking…"
 * with no buttons. Continue is not the sheet's: it is the lesson's, in the action bar under the
 * sheet, where Check was, so it is in the same place however many lines the sheet has.
 */
/** The praise line of a right answer (module 20). */
function praiseLine(feedback: Feedback): string | null {
  switch (feedback.kind) {
    case 'came_back':
    case 'tricky':
    case 'article':
    case 'accents':
      return t(`feedback.${feedback.kind}` as StringKey)
    case 'plain':
      return t(`feedback.plain.${Math.min(4, Math.max(0, feedback.variant))}` as StringKey)
    default:
      return null
  }
}

/** What the answer is, for a wrong one (module 20); the pairs have their own list. */
function wrongAnswerLine(feedback: Feedback): string | null {
  const target = feedback.target ?? ''
  const meaning = feedback.meaning ?? ''
  switch (feedback.kind) {
    case 'meaning':
      return target && meaning ? t('feedback.meaning', { target, meaning }) : null
    case 'word':
      return target && meaning ? t('feedback.word', { target, meaning }) : null
    case 'gap':
      return target ? t('feedback.gap', { answer: target }) : null
    case 'answer':
      return target ? t('feedback.answer', { answer: target }) : null
    default:
      return null
  }
}

export default function ResultSheet({
  grade,
  checking,
  exerciseType,
  author,
  busy,
  claimState,
  explain,
  onIWasRight,
  asking = false,
  onAccept,
  onCheckWithAi,
  aiMarked = false,
  onExplain,
  onSetUpAi,
  onStatus,
  answerPlay,
  modelAnswer,
  pairs,
  given,
}: Props) {
  if (checking || !grade) {
    return (
      <section aria-label={t('result.region')} aria-live="polite" className="result-sheet checking">
        <p className="verdict" role="status">
          {t('result.checking')}
        </p>
      </section>
    )
  }
  const unchecked = grade.verdict === 'unchecked'
  const judgeError = unchecked ? (grade.judge_error ?? null) : null
  const explainable =
    (grade.verdict === 'almost' || grade.verdict === 'wrong') &&
    exerciseType !== 'match_pairs' &&
    onExplain !== undefined
  const offerCheckWithAi = unchecked && !judgeError && onCheckWithAi !== undefined
  const offerExplain = explainable && !explain
  // Module 20: praise for a right answer, and for a wrong one what the answer is.
  const feedback = grade.feedback ?? null
  const praise = grade.verdict === 'correct' && feedback ? praiseLine(feedback) : null
  // A wrong answer's line takes the place of "Correct answer: …"; module 03's own message (an
  // article rule) is kept, and then no second line is added.
  const wrongLine =
    grade.verdict === 'wrong' && feedback && !grade.message ? wrongAnswerLine(feedback) : null

  // The learner's answer against the correct one, with the differences marked (module 20).
  const diff =
    given && grade.corrected && ['almost', 'typo', 'wrong'].includes(grade.verdict)
      ? diffAnswers(given, grade.corrected)
      : null
  const showDiff = diff !== null && diff.differs

  return (
    <section
      aria-label={t('result.region')}
      aria-live="polite"
      className={`result-sheet verdict-${grade.verdict}`}
    >
      <p className={reducedMotion() ? 'verdict' : 'verdict pulse'}>
        {t(VERDICT_KEYS[grade.verdict] ?? 'result.wrong')}
      </p>
      {praise && <p className="praise">{praise}</p>}
      {judgeError && (
        <AiBanner
          error={judgeError}
          claimState={claimState}
          onRetry={onCheckWithAi}
          onStatus={onStatus}
        />
      )}
      {grade.message && <p className="grade-message">{grade.message}</p>}
      {!unchecked && grade.explanation && <p className="judge-explanation">{grade.explanation}</p>}
      {wrongLine && <p className="wrong-line">{wrongLine}</p>}
      {grade.corrected && !wrongLine && (
        <p className="corrected">{t('result.corrected', { corrected: grade.corrected })}</p>
      )}
      {showDiff && diff && (
        <div className="answer-diff">
          <p className="diff-given">
            {t('result.diff_given')} <Marked segments={diff.given} />
          </p>
          <p className="diff-correct">
            {t('result.diff_correct')} <Marked segments={diff.correct} />
          </p>
          <p className="visually-hidden">
            {t('result.diff_summary', {
              given: changedText(diff.given) || t('result.diff_nothing'),
              correct: changedText(diff.correct) || t('result.diff_nothing'),
            })}
          </p>
        </div>
      )}
      {grade.expected && (
        <p className="also-correct">{t('result.also_correct', { expected: grade.expected })}</p>
      )}
      {grade.verdict === 'wrong' && pairs && pairs.length > 0 && (
        <div className="right-pairs">
          <p>{t('result.right_pairs')}</p>
          <ul>
            {pairs.map(([word, meaning]) => (
              <li key={`${word}-${meaning}`}>
                <span lang="und">{word}</span> – <span lang="en">{meaning}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {grade.verdict === 'wrong' && feedback?.again_soon && (
        <p className="again-soon">{t('feedback.again_soon')}</p>
      )}
      {unchecked && modelAnswer && (
        <p className="model-answer">{t('result.model_answer', { answer: modelAnswer })}</p>
      )}
      {answerPlay}
      {author !== undefined && (
        <p className="attribution">
          {author
            ? t('result.attribution', { author })
            : t('result.attribution_anonymous')}
        </p>
      )}
      {explain?.state === 'loading' && <p role="status">{t('result.explaining')}</p>}
      {explain?.state === 'done' && (
        <div className="explanation">
          <p>{explain.text}</p>
          {explain.tip && <p className="tip">{t('result.tip', { tip: explain.tip })}</p>}
        </div>
      )}
      {explain?.state === 'notes' && (
        <div className="explanation notes">
          {explain.error && (
            <AiBanner
              error={explain.error}
              claimState={claimState}
              onRetry={onExplain}
              onStatus={onStatus}
            />
          )}
          <p>{t('result.model_answer', { answer: explain.notes.answer })}</p>
          {explain.notes.word && (
            <p>{t('explain.word', { target: explain.notes.word.target, meaning: explain.notes.word.en })}</p>
          )}
          {explain.notes.grammar_note && (
            <>
              <h3>{t('explain.from', { skill: explain.notes.skill_title })}</h3>
              <p>{explain.notes.grammar_note}</p>
            </>
          )}
          {!explain.error && onSetUpAi && (
            <button type="button" className="link" onClick={onSetUpAi}>
              {t('explain.set_up')}
            </button>
          )}
        </div>
      )}
      {explain?.state === 'error' && (
        <AiBanner
          error={explain.error}
          claimState={claimState}
          onRetry={onExplain}
          onStatus={onStatus}
        />
      )}
      {unchecked && asking && onAccept && (
        <div className="accept-question" role="group" aria-label={t('result.accept_question')}>
          <p>{t('result.accept_question')}</p>
          <div className="actions">
            <button type="button" autoFocus onClick={() => onAccept(true)} disabled={busy}>
              {t('result.accept_yes')}
            </button>
            <button type="button" onClick={() => onAccept(false)} disabled={busy}>
              {t('result.accept_once')}
            </button>
          </div>
        </div>
      )}
      {(offerCheckWithAi || unchecked || offerExplain) && (
        <div className="actions">
          {offerCheckWithAi && (
            <button
              type="button"
              onClick={onCheckWithAi}
              disabled={busy}
              aria-label={aiMarked ? aiLabel(t('result.check_with_ai')) : undefined}
            >
              {t('result.check_with_ai')}
              {aiMarked && <AiMark />}
            </button>
          )}
          {unchecked && !asking && (
            <button type="button" onClick={onIWasRight} disabled={busy}>
              {t('result.i_was_right')}
            </button>
          )}
          {offerExplain && (
            <button type="button" onClick={onExplain} disabled={busy}>
              {t('result.explain')}
            </button>
          )}
        </div>
      )}
    </section>
  )
}
