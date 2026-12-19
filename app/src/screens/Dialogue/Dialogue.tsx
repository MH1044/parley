import { useEffect, useRef, useState } from 'react'
import {
  asAppError,
  dialogueSay,
  errorMessage,
  exerciseSubmit,
  lessonFinish,
  onAudioEnded,
  settingsGet,
  type Grade,
  type LessonStarted,
  type LessonSummary,
  type Spoken,
} from '../../api/commands'
import { playSamples } from '../../sound/play'
import { chime, goalChime, tick, tone } from '../../sound/tones'
import { BackGuard } from '../../layout/BackGuard'
import { t } from '../../strings'
import Summary from '../Lesson/Summary'

interface Props {
  started: LessonStarted
  onExit: () => void
}

/** A line waiting to be read: its text and whose voice reads it (0 the partner, 1 the learner). */
interface Queued {
  text: string
  speaker: 0 | 1
}

/**
 * A two-voice dialogue (module 23): the partner's lines and the learner's two turns, each turn a
 * radio group of three replies. A line appears as it is reached; a check says whether the pick fit
 * and shows the learner's right line, then the partner's next line. Each line is text with its
 * speaker's name and an English translation on request, and with a voice a Play button reads it
 * (the partner with one voice, the learner with another); with the autoplay setting on, a check
 * reads the learner's line and then the partner's reply. Nothing here opens a dialog or makes a
 * request, and nothing moves: a line just appears.
 */
export default function Dialogue({ started, onExit }: Props) {
  const view = started.dialogue
  const lang = started.skill_id?.slice(0, 2) ?? ''
  const voice = started.voice === true
  const [picked, setPicked] = useState<Record<number, number>>({})
  // The learner's checked lines: the right line's text, and whether the pick was it.
  const [checked, setChecked] = useState<Record<number, { text: string; right: boolean }>>({})
  const [english, setEnglish] = useState<Record<number, boolean>>({})
  const [summary, setSummary] = useState<LessonSummary | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [answerSounds, setAnswerSounds] = useState(true)
  const [autoplay, setAutoplay] = useState(false)
  const queue = useRef<Queued[]>([])
  const mounted = useRef(true)
  const firstRadio = useRef<HTMLInputElement | null>(null)

  useEffect(() => {
    mounted.current = true
    let cancelled = false
    settingsGet().then(
      (settings) => {
        if (cancelled) return
        if (settings?.audio?.answer_sounds === false) setAnswerSounds(false)
        if (settings?.audio?.autoplay === true) setAutoplay(true)
      },
      () => {},
    )
    // The next queued line is read when the one before it ends.
    const unlisten = onAudioEnded(() => {
      const next = queue.current.shift()
      if (next && mounted.current) void say(next.text, next.speaker, true)
    })
    return () => {
      cancelled = true
      mounted.current = false
      queue.current = []
      void unlisten.then((stop) => stop())
    }
    // say reads only refs and the lang of this dialogue.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // The first reply of a turn takes focus as the turn appears, so the keyboard goes straight on.
  const lines = view?.lines ?? []
  const firstOpen = lines.findIndex((line, i) => line.speaker === 'you' && checked[i] === undefined)
  useEffect(() => {
    firstRadio.current?.focus()
  }, [firstOpen])

  if (!view) return null
  if (summary) return <Summary summary={summary} onContinue={onExit} />

  const shown = firstOpen === -1 ? lines.length : firstOpen + 1
  const done = firstOpen === -1
  const questionOf = (index: number) => lines.slice(0, index).filter((line) => line.speaker === 'you').length

  async function say(text: string, speaker: 0 | 1, auto = false) {
    if (!auto) setFailure(null)
    try {
      await dialogueSay(text, lang, speaker)
    } catch (reason) {
      queue.current = []
      const problem = asAppError(reason)
      if (!auto && problem?.code === 'no_voice') setFailure(problem.message)
    }
  }

  async function check(index: number) {
    const line = lines[index]
    const choice = picked[index]
    if (line?.speaker !== 'you' || choice === undefined) return
    setBusy(true)
    setError(null)
    try {
      const grade: Grade | null = await exerciseSubmit(
        started.session_id,
        `q${questionOf(index) + 1}`,
        { choice },
        null,
        false,
      )
      if (!grade) return
      const right = grade.verdict !== 'wrong'
      const text = right ? line.options[choice].target : (grade.corrected ?? '')
      setChecked((all) => ({ ...all, [index]: { text, right } }))
      if (answerSounds) void playSamples(right ? tick() : tone())
      const reply = lines[index + 1]
      if (voice && autoplay) {
        queue.current = reply?.speaker === 'partner' ? [{ text: reply.target, speaker: 0 }] : []
        void say(text, 1, true)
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

  function englishOf(index: number, text: string): string {
    const line = lines[index]
    if (line?.speaker === 'partner') return line.en
    if (line?.speaker === 'you') return line.options.find((option: Spoken) => option.target === text)?.en ?? ''
    return ''
  }

  function lineView(index: number, who: string, text: string, speaker: 0 | 1) {
    return (
      <li key={index} className={`dialogue-line ${speaker === 0 ? 'partner' : 'you'}`}>
        <span className="speaker">{who}</span>{' '}
        <span className="said" lang={lang}>
          {text}
        </span>
        <div className="actions">
          {voice && (
            <button
              type="button"
              aria-label={t('dialogue.play_label', { speaker: who })}
              onClick={() => void say(text, speaker)}
            >
              {t('dialogue.play')}
            </button>
          )}
          <button type="button" aria-pressed={english[index] === true} onClick={() => setEnglish((all) => ({ ...all, [index]: !all[index] }))}>
            {english[index] ? t('reading.hide_english') : t('reading.show_english')}
          </button>
        </div>
        {english[index] && <p className="line-en">{englishOf(index, text)}</p>}
      </li>
    )
  }

  return (
    <main className="story dialogue">
      <h1 lang={lang}>{view.title}</h1>
      <p className="title-en">{view.title_en}</p>
      {view.beta && (
        <p className="beta">
          <span className="badge beta-tag">{t('story.beta')}</span> {t('dialogue.beta_line')}
        </p>
      )}
      <p className="setting">{view.setting_en}</p>
      <div role="log" aria-label={t('dialogue.lines')}>
        <ol className="dialogue-lines">
          {lines.slice(0, shown).map((line, i) => {
            if (line.speaker === 'partner') return lineView(i, view.partner, line.target, 0)
            const result = checked[i]
            if (result) {
              return (
                <li key={i} className="dialogue-turn">
                  {lineView(i, t('dialogue.you'), result.text, 1)}
                  <p role="status" className={`verdict ${result.right ? 'correct' : 'wrong'}`}>
                    {result.right ? t('story.correct') : t('dialogue.better')}
                  </p>
                </li>
              )
            }
            const group = `reply-${i}`
            return (
              <li key={i} className="dialogue-turn">
                <span className="speaker">{t('dialogue.you')}</span>
                <div role="radiogroup" aria-labelledby={`${group}-label`} className="replies">
                  <p id={`${group}-label`}>{t('dialogue.reply')}</p>
                  {line.options.map((option, j) => (
                    <label key={j} className="reply">
                      <input
                        ref={j === 0 ? firstRadio : undefined}
                        type="radio"
                        name={group}
                        value={j}
                        checked={picked[i] === j}
                        disabled={busy}
                        onChange={() => setPicked((all) => ({ ...all, [i]: j }))}
                      />{' '}
                      <span lang={lang}>{option.target}</span>
                    </label>
                  ))}
                </div>
                <div className="actions">
                  <button
                    type="button"
                    className="primary"
                    disabled={busy || picked[i] === undefined}
                    onClick={() => void check(i)}
                  >
                    {t('dialogue.check')}
                  </button>
                </div>
              </li>
            )
          })}
        </ol>
      </div>
      {failure && <p className="error">{failure}</p>}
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
