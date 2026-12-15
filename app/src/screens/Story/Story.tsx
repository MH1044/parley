import { useEffect, useState } from 'react'
import {
  errorMessage,
  exerciseSubmit,
  lessonFinish,
  settingsGet,
  type Grade,
  type LessonStarted,
  type LessonSummary,
} from '../../api/commands'
import { playSamples } from '../../sound/play'
import { chime, goalChime, tick, tone } from '../../sound/tones'
import { BackGuard } from '../../layout/BackGuard'
import { t } from '../../strings'
import Summary from '../Lesson/Summary'
import { ReadingParagraph } from './Reading'

interface Props {
  started: LessonStarted
  onExit: () => void
}

/**
 * A graded story (module 07): the title and its English translation, the paragraphs, then each
 * question with its options as buttons. An answer shows Correct or the right option; after the
 * last, Finish shows the XP. Stories never change review cards. A written story (module 19) shows
 * every word as a button with its English, each paragraph's English on request, and a Beta tag
 * while no native speaker has checked it; nothing on it opens a dialog or makes a request.
 */
export default function Story({ started, onExit }: Props) {
  const story = started.story
  const [grades, setGrades] = useState<Record<number, Grade>>({})
  const [summary, setSummary] = useState<LessonSummary | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  // Answer sounds (module 20): a tick or a low tone for each answer and a chime at Finish, unless
  // the settings turn them off.
  const [answerSounds, setAnswerSounds] = useState(true)

  useEffect(() => {
    let cancelled = false
    settingsGet().then(
      (settings) => {
        if (!cancelled && settings?.audio?.answer_sounds === false) setAnswerSounds(false)
      },
      () => {},
    )
    return () => {
      cancelled = true
    }
  }, [])

  if (!story) return null
  if (summary) return <Summary summary={summary} onContinue={onExit} />

  const done = story.questions.every((_, i) => grades[i] !== undefined)
  const reading = started.reading ?? null
  const lang = started.skill_id?.slice(0, 2)

  async function answer(question: number, choice: number) {
    setBusy(true)
    setError(null)
    try {
      const grade = await exerciseSubmit(started.session_id, `q${question + 1}`, { choice }, null, false)
      if (grade) {
        setGrades((all) => ({ ...all, [question]: grade }))
        if (answerSounds) void playSamples(grade.verdict === 'wrong' ? tone() : tick())
      }
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  async function finish() {
    setBusy(true)
    setError(null)
    try {
      const result = await lessonFinish(started.session_id)
      if (result) {
        setSummary(result)
        if (answerSounds) {
          void playSamples(result.goal_reached_now || result.skill?.mastered_now ? goalChime() : chime())
        }
      }
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="story">
      <h1 lang={lang}>{story.title}</h1>
      <p className="title-en">{story.title_en}</p>
      {reading?.beta && (
        <p className="beta">
          <span className="badge beta-tag">{t('story.beta')}</span> {t('story.beta_line')}
        </p>
      )}
      {reading
        ? reading.paragraphs.map((spans, i) => (
            <ReadingParagraph key={i} spans={spans} english={reading.paragraphs_en[i] ?? ''} lang={lang ?? ''} />
          ))
        : story.paragraphs.map((paragraph, i) => (
            <p key={i} className="paragraph" lang={lang}>
              {paragraph}
            </p>
          ))}
      <ol className="questions">
        {story.questions.map((question, i) => {
          const grade = grades[i]
          return (
            <li key={i}>
              <p>{question.question_en}</p>
              <div className="options">
                {question.options.map((option, j) => (
                  <button
                    key={j}
                    type="button"
                    disabled={busy || grade !== undefined}
                    onClick={() => void answer(i, j)}
                  >
                    {option}
                  </button>
                ))}
              </div>
              {grade && (
                <p role="status" className={`verdict ${grade.verdict}`}>
                  {grade.verdict === 'correct'
                    ? t('story.correct')
                    : t('story.wrong', { answer: grade.corrected ?? '' })}
                </p>
              )}
            </li>
          )
        })}
      </ol>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <div className="actions">
        {done ? (
          <button type="button" className="primary" disabled={busy} onClick={() => void finish()}>
            {t('story.finish')}
          </button>
        ) : (
          <button type="button" onClick={onExit}>
            {t('story.back')}
          </button>
        )}
      </div>
      <BackGuard active onLeave={onExit} />
    </main>
  )
}
