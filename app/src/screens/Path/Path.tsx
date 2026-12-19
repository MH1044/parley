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
  settingsSet,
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
import AiPanel from '../../components/AiPanel'
import AiMark from '../../components/AiMark'
import { aiLabel } from '../../components/aiLabel'
import GoalRing from '../../components/GoalRing'
import StreakBadge from '../../components/StreakBadge'
import type { SettingsTab } from '../Settings/Settings'
import { languageName, t } from '../../strings'
import VoiceNote from '../../components/VoiceNote'
import MasteredBadge from '../../components/MasteredBadge'
import { BottomNav, SideNav } from '../../layout/BottomNav'
import { useNarrow } from '../../layout/useNarrow'
import { stateLabel } from './labels'
import { levelOf } from './level'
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
  /** Opens the Conversation tab (module 11). */
  onConversations?: () => void
  /** Opens the Photo tab (module 12). */
  onPhoto?: () => void
  /** Opens the Your media tab (module 12). */
  onMedia?: () => void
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
  onConversations,
  onPhoto,
  onMedia,
  onSettings,
  continueAtOnce = false,
  onContinued,
}: Props) {
  const [path, setPath] = useState<PathView | null>(null)
  // Locked units are collapsed (Top 25 #6); the learner can open one to see its skills.
  const [opened, setOpened] = useState<string[]>([])
  // The skill Continue leads to: marked "You are here" and scrolled into view once.
  const here = useRef<HTMLLIElement | null>(null)
  const scrolled = useRef(false)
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
  // The short panel the AI story opens while AI is not set up (module 16).
  const [storyPanel, setStoryPanel] = useState(false)
  // The short panel an AI tab opens while AI is not set up (module 16): which tab it is for.
  const [tabPanel, setTabPanel] = useState<'conversation' | 'photo' | 'media' | null>(null)
  // AI is set up: a provider chosen and agreed to (module 16's marks and panel).
  const narrow = useNarrow()
  const aiReady = ai !== null && ai.provider !== 'unset' && !ai.needs_consent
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

  // The voice note shows while the language has no voice, unless Don't show again was pressed
  // for it (module 16); hidden until the settings answer.
  const [voiceNote, setVoiceNote] = useState(false)

  useEffect(() => {
    let cancelled = false
    settingsGet().then(
      (settings) => {
        if (cancelled) return
        if (settings?.ai) setFreshLessons(settings.ai.fresh_lessons)
        const notes = settings?.audio?.voice_note as Record<string, boolean> | undefined
        setVoiceNote(notes?.[lang] !== false)
      },
      () => {},
    )
    return () => {
      cancelled = true
    }
  }, [lang])

  function dismissVoiceNote() {
    setVoiceNote(false)
    settingsSet({ audio: { voice_note: { [lang]: false } } }).catch(() => {})
  }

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

  // The current skill is scrolled into view when the path opens, at once when the system asks for
  // reduced motion.
  useEffect(() => {
    if (!path || scrolled.current || !here.current) return
    scrolled.current = true
    const reduced =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    here.current.scrollIntoView?.({ block: 'center', behavior: reduced ? 'auto' : 'smooth' })
  }, [path])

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

  /**
   * The Conversation tab (module 16, Scope 5): while AI is not set up it opens the short panel
   * first, before the consent dialog, and calls nothing.
   */
  function openTab(tab: 'conversation' | 'photo' | 'media', open?: () => void) {
    if (!aiReady) {
      afterSetup.current = () => open?.()
      setTabPanel(tab)
      return
    }
    open?.()
  }

  /**
   * An AI story. While AI is not set up it opens the short panel and calls nothing; `ready` is
   * set when the setup dialog's Continue runs it.
   */
  async function startStory(skillId: string, ready = false) {
    if (!ready && !aiReady) {
      afterSetup.current = () => void startStory(skillId, true)
      setStoryPanel(true)
      return
    }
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
        afterSetup.current = () => void startStory(skillId, true)
        setStoryPanel(true)
        return
      }
      setStory({
        skillId,
        error: appError ?? { code: 'not_found', message: errorMessage(reason), action: null },
      })
    }
  }

  /** A unit's written story (module 19): course content, read with no AI and no request. */
  /** A unit's two-voice dialogue (module 23): course content, played with no AI and no request. */
  async function startDialogue(skillId: string) {
    setBusy(true)
    setError(null)
    try {
      const started = await lessonStart(skillId, 'dialogue')
      if (started) onStart(started)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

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

  // The level line: "Level: A1 · 34% of the way to A2" (Top 25 #19 of the test report).
  const level = path ? levelOf(path) : null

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

  const actions = (
    <>
      <button type="button" disabled={busy} onClick={() => void startReview()}>
        {t('path.review', { due: path?.due ?? 0 })}
      </button>
      {onConversations && (
        <button
          type="button"
          onClick={() => openTab('conversation', onConversations)}
          aria-label={aiReady ? undefined : aiLabel(t('path.conversations'))}
        >
          {t('path.conversations')}
          {!aiReady && <AiMark />}
        </button>
      )}
      {onPhoto && (
        <button
          type="button"
          onClick={() => openTab('photo', onPhoto)}
          aria-label={aiReady ? undefined : aiLabel(t('path.photo'))}
        >
          {t('path.photo')}
          {!aiReady && <AiMark />}
        </button>
      )}
      {onMedia && (
        <button
          type="button"
          onClick={() => openTab('media', onMedia)}
          aria-label={aiReady ? undefined : aiLabel(t('path.media'))}
        >
          {t('path.media')}
          {!aiReady && <AiMark />}
        </button>
      )}
      <button type="button" onClick={onStats}>
        {t('path.stats')}
      </button>
      <button type="button" onClick={() => onSettings()}>
        {t('path.settings')}
      </button>
    </>
  )

  return (
    <main className="path">
      <header className="path-header">
        <h1>{languageName(lang)}</h1>
        {path && (
          <>
            <StreakBadge streak={path.streak} freezes={path.freezes} week={path.week} />
            <GoalRing xp={path.today_xp} goal={path.goal_xp} />
            {level && <p className="level">{t('path.level', level)}</p>}
          </>
        )}
        {(path?.next_skill_id || path?.story_next) && (
          <section className="next-card" aria-label={t('path.next_region')}>
            {path.story_next ? (
              <p>{t('path.next_story', { n: path.story_next.unit_n, title: path.story_next.unit_title })}</p>
            ) : (
              path.next && (
                <p>
                  {t('path.next', {
                    skill: path.next.skill_title,
                    n: path.next.lesson_n,
                    m: path.next.lessons_about,
                  })}
                </p>
              )
            )}
            <button type="button" className="primary" disabled={busy} onClick={() => continueOn(path)}>
              {t('path.continue')}
            </button>
          </section>
        )}
        {path?.voice === false && voiceNote && (
          <VoiceNote lang={lang} onHowTo={() => onSettings('audio')} onDismiss={dismissVoiceNote} />
        )}
        {narrow ? <BottomNav>{actions}</BottomNav> : <SideNav>{actions}</SideNav>}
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
      {path?.units.map((unit) => {
        const hereId = path.story_next ? null : path.next_skill_id
        // A unit whose every skill is locked is collapsed to its heading and a count.
        const locked = unit.skills.length > 0 && unit.skills.every((skill) => skill.state === 'locked')
        const collapsed = locked && !opened.includes(unit.id)
        const listId = `skills-${unit.id}`
        return (
          <section
            key={unit.id}
            className={locked ? 'unit locked' : 'unit'}
            aria-labelledby={`unit-title-${unit.id}`}
            aria-describedby={unit.banner ? `unit-banner-${unit.id}` : undefined}
          >
            <h2 id={`unit-title-${unit.id}`}>{t('path.unit', { n: unit.n, title: unit.title, cefr: unit.cefr })}</h2>
            {unit.banner && (
              <p className="unit-banner" id={`unit-banner-${unit.id}`}>
                {unit.banner}
              </p>
            )}
            {locked && (
              <p className="locked-unit">
                {unit.skills.length === 1
                  ? t('path.locked_unit_one')
                  : t('path.locked_unit', { k: unit.skills.length })}{' '}
                <button
                  type="button"
                  className="link"
                  aria-expanded={!collapsed}
                  aria-controls={listId}
                  onClick={() =>
                    setOpened((current) =>
                      current.includes(unit.id) ? current.filter((id) => id !== unit.id) : [...current, unit.id],
                    )
                  }
                >
                  {collapsed ? t('path.show_skills') : t('path.hide_skills')}
                </button>
              </p>
            )}
            {!collapsed && (
              <ul className="skills" id={listId}>
                {unit.skills.map((skill) => (
                  <li
                    key={skill.id}
                    ref={skill.id === hereId ? here : undefined}
                    className={`skill state-${skill.state}${skill.id === hereId ? ' here' : ''}`}
                  >
                    <button type="button" onClick={() => void openSkill(skill.id)}>
                      {skill.title}
                    </button>
                    {/* A skill the placement test passed over says so, not "Mastered": its cards
                        were reviewed once by placement, not learnt here (module 18). Once its
                        reviews show it slipping, its state shows again. A mastered skill shows the
                        badge in place of the word (module 15). */}
                    {skill.state === 'mastered' && !skill.tested_out ? (
                      <MasteredBadge />
                    ) : (
                      !(skill.tested_out && (skill.state === 'practised' || skill.state === 'mastered')) && (
                        <span className="state">{stateLabel(skill.state)}</span>
                      )
                  )}
                  {skill.tested_out && <span className="tested-out">{t('path.tested_out')}</span>}
                  {skill.id === hereId && <span className="you-are-here">{t('path.you_are_here')}</span>}
                </li>
              ))}
            </ul>
            )}
            {(unit.written_story || unit.story || unit.dialogue) && (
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
                {unit.dialogue && (
                  <button
                    type="button"
                    disabled={!unit.dialogue.available || busy}
                    onClick={() => unit.dialogue && void startDialogue(unit.dialogue.skill_id)}
                  >
                    {t('path.dialogue')}
                  </button>
                )}
                {unit.story && (
                  <button
                    type="button"
                    disabled={!unit.story.available || (story !== null && !story.error)}
                    onClick={() => unit.story && void startStory(unit.story.skill_id)}
                    aria-label={
                      aiReady ? undefined : aiLabel(unit.written_story ? t('story.fresh') : t('path.story'))
                    }
                  >
                    {unit.written_story ? t('story.fresh') : t('path.story')}
                    {!aiReady && <AiMark />}
                  </button>
                )}
                {!(unit.written_story ?? unit.story ?? unit.dialogue)?.available && (
                  <span className="hint">{t('path.story_locked')}</span>
                )}
              </div>
            )}
          </section>
        )
      })}
      {/* The dialog comes last on the page, after every skill and story button. */}
      {storyPanel && (
        <AiPanel
          feature="story"
          onSetUp={() => {
            setStoryPanel(false)
            setSetup(true)
          }}
          onNotNow={() => {
            setStoryPanel(false)
            afterSetup.current = null
          }}
        />
      )}
      {tabPanel && (
        <AiPanel
          feature={tabPanel}
          onSetUp={() => {
            setTabPanel(null)
            setSetup(true)
          }}
          onNotNow={() => {
            setTabPanel(null)
            afterSetup.current = null
          }}
        />
      )}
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
