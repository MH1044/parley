import { useEffect, useRef, useState } from 'react'
import {
  aiStatus,
  asAppError,
  errorMessage,
  lessonStart,
  lessonUseCoursePack,
  onAiStatus,
  pathGet,
  reviewStart,
  settingsGet,
  skillGet,
  type AiStatus,
  type AppError,
  type LessonStarted,
  type PathView,
  type SkillDetail as Detail,
} from '../../api/commands'
import AiBanner from '../../components/AiBanner'
import AiChip from '../../components/AiChip'
import Loading from '../Lesson/Loading'
import AiSetupDialog from '../../components/AiSetupDialog'
import GoalRing from '../../components/GoalRing'
import StreakBadge from '../../components/StreakBadge'
import type { SettingsTab } from '../Settings/Settings'
import { languageName, t } from '../../strings'
import { stateLabel } from './labels'
import SkillDetail from './SkillDetail'

/** How long a start may take before the path says "Getting your lesson…". */
const SLOW_START_MS = 1_000

/** How many cards a review takes at most. */
const REVIEW_LIMIT = 20

interface Props {
  lang: string
  /** A lesson or a review with exercises has started. */
  onStart: (started: LessonStarted) => void
  /** A review found nothing due: its notice. */
  onNothingToReview: (notice: string) => void
  onStats: () => void
  /** Opens Settings, on its AI part when the learner chose their own key or a local model. */
  onSettings: (tab?: SettingsTab) => void
  /** Next lesson was pressed at a lesson end: take the Continue step once the path has loaded. */
  continueAtOnce?: boolean
  /** The Continue step was taken (or there was none). */
  onContinued?: () => void
}

/** The learning path: units and skills in order, the streak, today's XP, and the way in. */
export default function Path({
  lang,
  onStart,
  onNothingToReview,
  onStats,
  onSettings,
  continueAtOnce = false,
  onContinued,
}: Props) {
  const [path, setPath] = useState<PathView | null>(null)
  const [detail, setDetail] = useState<Detail | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  // A lesson, review or story that takes more than a second to start says so (Getting your
  // lesson…), so the greyed buttons are never a silent wait.
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    if (!busy) return
    const timer = setTimeout(() => setSlow(true), SLOW_START_MS)
    return () => {
      clearTimeout(timer)
      setSlow(false)
    }
  }, [busy])
  // Nothing AI-related shows until ai_status answers, and nothing while it fails.
  const [ai, setAi] = useState<AiStatus | null>(null)
  const [setup, setSetup] = useState(false)
  // The AI action that opened the consent dialog, run again after its Continue.
  const afterSetup = useRef<(() => void) | null>(null)
  // Fresh lessons are on unless the settings say otherwise.
  const [freshLessons, setFreshLessons] = useState(true)
  // The skill whose fresh lesson is being written, and whether the learner took the course pack.
  const [writing, setWriting] = useState<string | null>(null)
  const superseded = useRef(false)
  // The story being written, or why it could not be.
  const [story, setStory] = useState<{ skillId: string; error: AppError | null } | null>(null)

  useEffect(() => {
    let cancelled = false
    settingsGet().then(
      (settings) => {
        if (!cancelled && settings?.ai) setFreshLessons(settings.ai.fresh_lessons)
      },
      () => {},
    )
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    aiStatus(false).then(
      (status) => {
        if (!cancelled && status) setAi(status)
      },
      () => {},
    )
    const unlisten = onAiStatus((status) => {
      if (!cancelled) setAi(status)
    })
    return () => {
      cancelled = true
      void unlisten.then((stop) => stop())
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    pathGet(lang).then(
      (view) => {
        if (!cancelled && view) setPath(view)
      },
      (reason: unknown) => {
        if (!cancelled) setError(errorMessage(reason))
      },
    )
    return () => {
      cancelled = true
    }
  }, [lang])

  // Next lesson at a lesson end: the Continue step, once, as soon as the path is here.
  useEffect(() => {
    if (!continueAtOnce || !path) return
    onContinued?.()
    continueOn(path)
    // Taken once per press of Next lesson; the handlers read the latest state when they run.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [continueAtOnce, path])

  /**
   * Continue: a finished unit's story comes first (module 19); a skill's first lesson opens on
   * its page, so its words are shown before they are asked (module 15); later lessons start at
   * once. Nothing when every skill is practised.
   */
  function continueOn(view: PathView) {
    if (view.story_next) void startWrittenStory(view.story_next.skill_id)
    else if (view.next?.first_lesson) void openSkill(view.next.skill_id)
    else if (view.next_skill_id) void startLesson(view.next_skill_id)
  }

  async function startLesson(skillId: string) {
    setBusy(true)
    setError(null)
    superseded.current = false
    if (ai && ai.provider !== 'unset' && freshLessons) setWriting(skillId)
    try {
      const started = await lessonStart(skillId, 'learn')
      // After Use the course pack instead, the fresh lesson is no longer wanted.
      if (superseded.current) return
      if (started) onStart(started)
    } catch (reason) {
      if (!superseded.current) setError(errorMessage(reason))
    } finally {
      if (!superseded.current) {
        setBusy(false)
        setWriting(null)
      }
    }
  }

  async function takeCoursePack(skillId: string) {
    superseded.current = true
    try {
      const started = await lessonUseCoursePack(skillId)
      if (started) onStart(started)
    } catch (reason) {
      setError(errorMessage(reason))
      setWriting(null)
      setBusy(false)
    }
  }

  async function startStory(skillId: string) {
    setError(null)
    setStory({ skillId, error: null })
    try {
      const started = await lessonStart(skillId, 'story')
      setStory(null)
      if (started) onStart(started)
    } catch (reason) {
      const appError = asAppError(reason)
      if (appError?.code === 'needs_consent') {
        setStory(null)
        afterSetup.current = () => void startStory(skillId)
        setSetup(true)
        return
      }
      setStory({
        skillId,
        error: appError ?? { code: 'not_found', message: errorMessage(reason), action: null },
      })
    }
  }

  /** A unit's written story (module 19): course content, read with no AI and no request. */
  async function startWrittenStory(skillId: string) {
    setBusy(true)
    setError(null)
    try {
      const started = await lessonStart(skillId, 'written_story')
      if (started) onStart(started)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  async function startReview() {
    setBusy(true)
    setError(null)
    try {
      const started = await reviewStart(lang, REVIEW_LIMIT)
      if (!started) return
      if (started.exercises.length > 0) onStart(started)
      else onNothingToReview(started.notice ?? '')
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  async function openSkill(skillId: string) {
    setError(null)
    try {
      const found = await skillGet(skillId)
      if (found) setDetail(found)
    } catch (reason) {
      setError(errorMessage(reason))
    }
  }

  if (detail) {
    return (
      <SkillDetail
        detail={detail}
        busy={busy}
        error={error}
        onStart={() => void startLesson(detail.id)}
        onBack={() => {
          setDetail(null)
          setError(null)
        }}
      />
    )
  }

  if (writing) {
    return <Loading onUseCoursePack={() => void takeCoursePack(writing)} />
  }

  // Until the path arrives, a calm placeholder and no buttons: in testing, a half-drawn header
  // read "Review (0)" for a second or more, and a press on it did nothing.
  if (!path && !error) {
    return (
      <main className="path loading" aria-busy="true">
        <h1>{languageName(lang)}</h1>
        <p role="status">{t('path.loading')}</p>
        <ul className="skills skeleton" aria-hidden="true">
          {[0, 1, 2, 3].map((row) => (
            <li key={row} className="skill skeleton-row" />
          ))}
        </ul>
      </main>
    )
  }

  return (
    <main className="path">
      <header className="path-header">
        <h1>{languageName(lang)}</h1>
        {path && (
          <>
            <StreakBadge streak={path.streak} freezes={path.freezes} />
            <GoalRing xp={path.today_xp} goal={path.goal_xp} />
          </>
        )}
        <nav className="actions">
          {(path?.next_skill_id || path?.story_next) && (
            <button
              type="button"
              className="primary"
              disabled={busy}
              onClick={() => continueOn(path)}
            >
              {t('path.continue')}
            </button>
          )}
          <button type="button" disabled={busy} onClick={() => void startReview()}>
            {t('path.review', { due: path?.due ?? 0 })}
          </button>
          <button type="button" onClick={onStats}>
            {t('path.stats')}
          </button>
          <button type="button" onClick={() => onSettings()}>
            {t('path.settings')}
          </button>
        </nav>
        {ai && ai.provider !== 'unset' && <AiChip status={ai} />}
      </header>
      {ai?.provider === 'unset' && (
        <section className="ai-card">
          <p>{t('ai.card.text')}</p>
          <button type="button" onClick={() => setSetup(true)}>
            {t('ai.card.set_up')}
          </button>
        </section>
      )}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {busy && slow && <p role="status">{t('path.getting_lesson')}</p>}
      {story && !story.error && <p role="status">{t('story.writing')}</p>}
      {story?.error && (
        <AiBanner
          error={story.error}
          claimState={ai?.claim_state}
          onStatus={setAi}
          onRetry={() => void startStory(story.skillId)}
        />
      )}
      {path && !path.next_skill_id && <p>{t('path.all_done')}</p>}
      {path?.units.map((unit) => (
        <section key={unit.id} className="unit">
          <h2>{t('path.unit', { n: unit.n, title: unit.title })}</h2>
          {unit.banner && <p className="unit-banner">{unit.banner}</p>}
          <ul className="skills">
            {unit.skills.map((skill) => (
              <li key={skill.id} className={`skill state-${skill.state}`}>
                <button type="button" onClick={() => void openSkill(skill.id)}>
                  {skill.title}
                </button>
                {/* A skill the placement test passed over says so, not "Mastered": its cards
                    were reviewed once by placement, not learnt here (module 18). Once its
                    reviews show it slipping, its state shows again. */}
                {!(skill.tested_out && (skill.state === 'practised' || skill.state === 'mastered')) && (
                  <span className="state">{stateLabel(skill.state)}</span>
                )}
                {skill.tested_out && <span className="tested-out">{t('path.tested_out')}</span>}
              </li>
            ))}
          </ul>
          {(unit.written_story || unit.story) && (
            <div className="story-node">
              {unit.written_story && (
                <button
                  type="button"
                  disabled={!unit.written_story.available || busy}
                  onClick={() => unit.written_story && void startWrittenStory(unit.written_story.skill_id)}
                >
                  {t('path.story')}
                </button>
              )}
              {unit.story && (
                <button
                  type="button"
                  disabled={!unit.story.available || (story !== null && !story.error)}
                  onClick={() => unit.story && void startStory(unit.story.skill_id)}
                >
                  {unit.written_story ? t('story.fresh') : t('path.story')}
                </button>
              )}
              {!(unit.written_story ?? unit.story)?.available && (
                <span className="hint">{t('path.story_locked')}</span>
              )}
            </div>
          )}
        </section>
      ))}
      {/* The dialog comes last on the page, after every skill and story button. */}
      {setup && (
        <AiSetupDialog
          onStatus={setAi}
          onClose={(proceed) => {
            setSetup(false)
            const action = afterSetup.current
            afterSetup.current = null
            if (proceed && action) action()
          }}
          onChooseOther={() => {
            setSetup(false)
            afterSetup.current = null
            onSettings('ai')
          }}
        />
      )}
    </main>
  )
}
