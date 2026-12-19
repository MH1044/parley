import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { BackGuard } from '../../layout/BackGuard'
import {
  aiStatus,
  asAppError,
  errorMessage,
  exerciseCheck,
  exerciseDontKnow,
  exerciseIWasRight,
  exerciseRightThisOnce,
  exerciseSubmit,
  explainAnswer,
  explainNotes,
  lessonFinish,
  lessonQuit,
  practiceStart,
  speakSelfCheck,
  lessonStart,
  onAiStatus,
  sessionSkip,
  settingsGet,
  skillGet,
  settingsSet,
  speakCheck,
  speakingStatus,
  ttsPrefetch,
  type AppError,
  type Exercise,
  type Grade,
  type LessonStarted,
  type LessonSummary,
  type SkillDetail,
  type Recording,
  type SpeakResult,
} from '../../api/commands'
import AiBanner from '../../components/AiBanner'
import SkillNotes from '../../components/SkillNotes'
import AiSetupDialog from '../../components/AiSetupDialog'
import AiPanel, { type AiFeature } from '../../components/AiPanel'
import PlayButton from '../../components/PlayButton'
import { VoiceContext } from '../../components/voice'
import { playSamples } from '../../sound/play'
import { chime, goalChime, tick, tone } from '../../sound/tones'
import ResultSheet, { type ExplainView } from '../../components/ResultSheet'
import QuickRound from '../../components/QuickRound'
import { languageName, t } from '../../strings'
import ExerciseView from './ExerciseView'
import Summary from './Summary'
import {
  EMPTY_DRAFT,
  firstLetter,
  answerOf,
  choosePair,
  meaningOrder,
  pairKey,
  rowLetter,
  tilesFor,
  usesWordBank,
  type Draft,
} from './draft'

interface Props {
  started: LessonStarted
  /** The course language's code. */
  lang: string
  /** Back to the path, after the summary or on quitting; with what quitting earned, to show. */
  onExit: (message?: string) => void
  /** Next lesson at the lesson end (module 15): back to the path, which takes its next step. */
  onNextLesson?: () => void
  /** Practise these now started a practice session. */
  onPractice?: (started: LessonStarted) => void
  /** This session is a practice of the words to watch (its end says Practice complete). */
  practice?: boolean
  /** A written story started from the lesson end (module 19): the story screen takes over. */
  onStory?: (started: LessonStarted) => void
}

/** The correct answer of an exercise when it is in the course language, to be heard on the sheet. */
function answerInTarget(exercise: Exercise): string | null {
  switch (exercise.type) {
    case 'translate_to_target':
      return exercise.target
    case 'fill_gap':
      return exercise.full_sentence
    case 'listen_type':
      return exercise.text
    default:
      return null
  }
}

/**
 * The first accepted answer of a free translation, which a Not checked sheet shows so the learner
 * can compare it with their own; the same answer the AI judge names under a wrong verdict.
 */
function firstAccepted(exercise: Exercise): string | null {
  switch (exercise.type) {
    case 'translate_to_target':
      return exercise.accepted[0] ?? exercise.target
    case 'translate_to_en':
      return exercise.accepted[0] ?? null
    default:
      return null
  }
}

/**
 * The lesson player, for lessons and reviews: one exercise at a time, its result sheet, then the
 * summary. The answer's main button, Check and then Continue, sits in an action bar at the foot of
 * the lesson, in the same place on every exercise; the result sheet above it holds the verdict and
 * its other buttons. Keyboard: Enter checks an answer and continues from the result sheet, keys 1
 * to 4 choose an option of a pick-the-meaning exercise, Esc asks to quit.
 *
 * A free translation the offline grader cannot decide goes to the AI judge when a provider is set
 * up: the sheet says "Checking…" meanwhile. An unchecked answer shows the exercise's first
 * accepted answer and offers Check with AI; Enter still continues from it, and the summary counts
 * it as not checked, never as wrong. An answer that was almost right or wrong offers Explain;
 * Check with AI and Explain open the AI setup dialog when AI is not set up yet, and run again
 * after its Continue.
 *
 * Listening (module 09): every exercise shown asks for the next one's sentence to be prefetched;
 * with Play prompts aloud on, a prompt in the course language plays once when shown, and the
 * correct answer once on the result sheet when it is in the course language. Can't listen now
 * skips this and every later listening exercise of the lesson, with no grade.
 *
 * Speaking (module 10): a speaking exercise is answered with a take; Check sends it to be
 * transcribed and scored, and the result sheet shows its grade. Can't speak now skips this and
 * every later speaking exercise of the lesson with no grade, and so does a lesson opened while
 * speaking exercises are off, skipped for the hour, or without a microphone.
 */
export default function Lesson({
  started,
  lang,
  onExit,
  onStory,
  onNextLesson,
  onPractice,
  practice = false,
}: Props) {
  const exercises = started.exercises
  const [index, setIndex] = useState(0)
  const [draft, setDraft] = useState<Draft>(EMPTY_DRAFT)
  const [grade, setGrade] = useState<Grade | null>(null)
  const [error, setError] = useState<string | null>(null)
  // The first letter shown after Check on an empty box: "Starts with v" (added after testing); the
  // answer then counts as helped by a hint.
  const [letter, setLetter] = useState<string | null>(null)
  // Show the first letter was pressed on a fill-the-gap exercise (module 17), as opposed to Check
  // on an empty box; and Show a hint, on a gap with no English sentence. Either marks a hint used.
  const [letterAsked, setLetterAsked] = useState(false)
  const [hintShown, setHintShown] = useState(false)
  // I was right was pressed: "Accept this answer from now on?" is asked (added after testing).
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [quitting, setQuitting] = useState(false)
  // Notes: the skill's page as a dialog over the lesson (module 15), and what had the focus.
  const [notes, setNotes] = useState<SkillDetail | null>(null)
  const beforeNotes = useRef<HTMLElement | null>(null)
  // What had the focus when "Quit this lesson?" opened, given it back by Keep going.
  const beforeQuit = useRef<HTMLElement | null>(null)
  const [summary, setSummary] = useState<LessonSummary | null>(null)
  // Answer sounds (module 20), on unless the settings say otherwise, and the grade whose sound has
  // ended, so the answer's autoplay starts after it.
  const [answerSounds, setAnswerSounds] = useState(true)
  const [soundEnded, setSoundEnded] = useState<Grade | null>(null)
  const [wordBank, setWordBank] = useState(false)
  // Type or Tiles changed in this lesson; until then the saved setting decides.
  const chosenInput = useRef(false)
  // Play prompts aloud (audio.autoplay), read when the lesson opens.
  const [autoplay, setAutoplay] = useState(false)
  // Can't listen now was chosen: listening exercises are skipped for the rest of the lesson.
  const [listenOff, setListenOff] = useState(false)
  // Speaking exercises are skipped for the rest of the lesson (Can't speak now, speaking off, no
  // microphone).
  const [speakOff, setSpeakOff] = useState(false)
  // The take of the speaking exercise on screen, its checked result, and what went wrong.
  const [take, setTake] = useState<Recording | null>(null)
  const [speakResult, setSpeakResult] = useState<SpeakResult | null>(null)
  const [speakError, setSpeakError] = useState<AppError | null>(null)
  // `speaking.pass_threshold`, for the score line.
  const [passMark, setPassMark] = useState(0.8)
  // The exercise shown, the skips and the grade, for the callbacks of commands that answer later.
  const latest = useRef({ index: 0, listenOff: false, graded: false })
  // The AI judge is deciding the answer (a translation's submission, or Check with AI).
  const [checking, setChecking] = useState(false)
  const [explain, setExplain] = useState<ExplainView | null>(null)
  // A provider is chosen and agreed to; until ai_status answers, Explain uses the notes.
  const [aiReady, setAiReady] = useState(false)
  // The short panel an AI control opens while AI is not set up (module 16).
  const [panel, setPanel] = useState<AiFeature | null>(null)
  const [setup, setSetup] = useState(false)
  // The AI action that opened the setup dialog, run again after its Continue.
  const afterSetup = useRef<(() => void) | null>(null)
  // The exercise on screen, so a late explanation never lands on the next one.
  const onScreen = useRef<string | null>(null)
  const [claimState, setClaimState] = useState<string | null>(null)
  const shownAt = useRef(0)
  const quitTitle = useId()

  const exercise = exercises[index]
  // The lesson's quick round, a timed match the pairs with its own screen (module 22).
  const quick = exercise?.type === 'match_pairs' && exercise.timed_seconds !== undefined
  // A new verb's forms, above its first exercise of the lesson (added after testing).
  const formCard = exercise
    ? (started.form_cards ?? []).find(
        (card) =>
          card.item_id === exercise.item_id &&
          exercises.findIndex((shown) => shown.item_id === card.item_id) === index,
      )
    : undefined
  // The tiles of the exercise shown, when it has a typed answer (module 17).
  const tiles = useMemo(() => (exercise ? tilesFor(exercise, exercises) : null), [exercise, exercises])

  // What the learner typed, for the result sheet to set against the correct answer (module 20).
  const givenText =
    exercise && grade && exercise.type !== 'pick_meaning' && exercise.type !== 'match_pairs'
      ? (answerOf(exercise, draft, wordBank, tiles) as { text?: string } | null)?.text ?? null
      : null

  /** Type or Tiles: used from now on, and saved for the next lessons. */
  function answerWith(useTiles: boolean) {
    chosenInput.current = true
    setWordBank(useTiles)
    setDraft((current) => ({ ...current, text: '', tiles: [] }))
    settingsSet({ answer_input: useTiles ? 'word_bank' : 'typing' }).catch(() => {})
  }

  useEffect(() => {
    shownAt.current = Date.now()
    onScreen.current = exercises[index]?.id ?? null
  }, [index, exercises])

  useEffect(() => {
    latest.current = { index, listenOff, graded: grade !== null || speakResult !== null }
  })

  // The status arrives after every AI call; the 402 link's label follows its claim state, and
  // Explain asks the AI only while a provider is chosen and agreed to.
  useEffect(() => {
    let cancelled = false
    aiStatus(false).then(
      (status) => {
        if (!cancelled && status) setAiReady(status.provider !== 'unset' && !status.needs_consent)
      },
      () => {},
    )
    const unlisten = onAiStatus((status) => {
      if (cancelled) return
      setClaimState(status.claim_state)
      setAiReady(status.provider !== 'unset' && !status.needs_consent)
    })
    return () => {
      cancelled = true
      void unlisten.then((stop) => stop())
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    const speaking = exercises.some((shown) => shown.type === 'speak')
    settingsGet().then(
      (settings) => {
        if (cancelled) return
        if (settings?.answer_input === 'word_bank' && !chosenInput.current) setWordBank(true)
        if (settings?.audio?.autoplay) setAutoplay(true)
        if (settings?.audio?.answer_sounds === false) setAnswerSounds(false)
        if (typeof settings?.speaking?.pass_threshold === 'number') {
          setPassMark(settings.speaking.pass_threshold)
        }
        if (speaking && settings?.speaking?.enabled === false) speakingOff()
      },
      () => {},
    )
    // Only a lesson with speaking exercises asks whether they can be done now.
    if (speaking) {
      speakingStatus().then(
        (status) => {
          if (cancelled || !status) return
          const skipped = status.speak_off_until !== null && status.speak_off_until > Date.now()
          if (skipped || !status.microphone) speakingOff()
        },
        () => {},
      )
    }
    return () => {
      cancelled = true
    }
    // The lesson's exercises never change while it runs; speakingOff reads the latest state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // A tick for a right answer (correct, almost or typo), a low tone for a wrong one, nothing for an
  // unchecked one (module 20).
  const gradeSound = grade && answerSounds && grade.verdict !== 'unchecked'
  useEffect(() => {
    if (!grade || !answerSounds || grade.verdict === 'unchecked') return
    let live = true
    void playSamples(grade.verdict === 'wrong' ? tone() : tick()).then(() => {
      if (live) setSoundEnded(grade)
    })
    return () => {
      live = false
    }
    // Each grade sounds once; a change of the setting does not replay it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [grade])

  // The lesson end: a chime, or a brighter one when the session reached the goal or mastered a
  // skill (module 20).
  useEffect(() => {
    if (!summary || !answerSounds) return
    void playSamples(summary.goal_reached_now || summary.skill?.mastered_now ? goalChime() : chime())
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [summary])

  // Without a voice for the course language there is no Play, Slow, autoplay or prefetch
  // (module 16).
  const voice = started.voice !== false

  // Each exercise shown asks for the next one's sentence to be fetched ahead; a failure is
  // nobody's business but the cache's.
  useEffect(() => {
    const shown = exercises[index]
    if (!shown || !started.session_id || !voice) return
    ttsPrefetch(started.session_id, shown.id).catch(() => {})
  }, [index, exercises, started.session_id, voice])

  async function check() {
    if (busy || grade || !exercise) return
    if (exercise.type === 'speak') {
      await checkSpeech(false)
      return
    }
    const answer = answerOf(exercise, draft, wordBank, tiles)
    // An empty box gives the first letter rather than a refusal: in testing, a beginner with
    // nothing to type had to type rubbish to move on.
    const first = answer ? null : firstLetter(exercise)
    if (first) {
      setError(null)
      setLetter(first)
      return
    }
    if (!answer) {
      setError(
        exercise.type === 'pick_meaning'
          ? t('exercise.empty_choice')
          : exercise.type === 'match_pairs'
            ? t('exercise.empty_pairs')
            : t('exercise.empty_text'),
      )
      return
    }
    setBusy(true)
    setError(null)
    // Only a free translation can go to the AI judge, which takes a few seconds.
    setChecking(exercise.type === 'translate_to_target' || exercise.type === 'translate_to_en')
    try {
      const result = await exerciseSubmit(
        started.session_id,
        exercise.id,
        answer,
        Math.max(0, Date.now() - shownAt.current),
        letter !== null || hintShown,
      )
      if (result) setGrade(result)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
      setChecking(false)
    }
  }

  /**
   * I don't know: the answer is marked wrong and shown on the result sheet, and the card comes
   * back soon (added after testing, 2026-12-03).
   */
  async function dontKnow() {
    if (busy || grade || !exercise || exercise.type === 'speak') return
    setBusy(true)
    setError(null)
    try {
      const result = await exerciseDontKnow(
        started.session_id,
        exercise.id,
        Math.max(0, Date.now() - shownAt.current),
      )
      if (result) setGrade(result)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  /**
   * Check on a speaking exercise: the take is transcribed (by the provider, or by the local model
   * with `local`) and scored, and the grade shows on the result sheet. No consent yet opens the
   * AI setup dialog and checks again after its Continue.
   */
  async function checkSpeech(local: boolean) {
    if (busy || !exercise || exercise.type !== 'speak') return
    if (!take) {
      setSpeakError({ code: '', message: t('speak.record_first'), action: null })
      return
    }
    const exerciseId = exercise.id
    setBusy(true)
    setChecking(true)
    setSpeakError(null)
    try {
      const result = await speakCheck(started.session_id, exerciseId, take.id, local)
      if (onScreen.current !== exerciseId || !result) return
      setSpeakResult(result)
      setGrade(result.grade)
    } catch (reason) {
      if (onScreen.current !== exerciseId) return
      const failed = asAppError(reason) ?? { code: '', message: errorMessage(reason), action: null }
      if (failed.code === 'needs_consent') {
        askFirst('speaking', () => void checkSpeech(local))
      } else {
        setSpeakError(failed)
      }
    } finally {
      setBusy(false)
      setChecking(false)
    }
  }

  /** I said it right: the take was checked by ear, with no AI (added after testing). */
  async function saidItRight() {
    if (busy || !exercise || exercise.type !== 'speak') return
    setBusy(true)
    setSpeakError(null)
    try {
      const result = await speakSelfCheck(started.session_id, exercise.id)
      if (result) setGrade(result)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  /** Try again after a result: the take and the result go, and a new take is checked again. */
  function trySpeakingAgain() {
    setTake(null)
    setSpeakResult(null)
    setSpeakError(null)
    setGrade(null)
  }

  /**
   * Speaking exercises are off for the rest of the lesson; the one on screen, unanswered, is
   * skipped at once. Called when the lesson learns it from the settings or the speaking status.
   */
  function speakingOff() {
    setSpeakOff(true)
    const { index: current, listenOff: listening, graded } = latest.current
    if (exercises[current]?.type === 'speak' && !graded) goTo(after(current, listening, true))
  }

  /** Can't speak now: off for an hour, and this lesson goes on without its speaking exercises. */
  async function cantSpeak() {
    if (busy || speakResult) return
    try {
      await sessionSkip('speak')
    } catch {
      // The lesson skips them all the same.
    }
    setSpeakOff(true)
    goTo(after(index, listenOff, true))
  }

  /**
   * Quit: the answers already checked earn their XP (added after testing, 2026-12-03), and the
   * path says so ("Lesson paused: +3 XP for 3 correct answers."). The lesson is not finished.
   */
  async function quit() {
    let message: string | undefined
    try {
      const paused = await lessonQuit(started.session_id)
      if (paused && paused.xp > 0) {
        const review = started.kind === 'review'
        message =
          paused.correct === 1
            ? t(review ? 'review.paused_one' : 'lesson.paused_one', { xp: paused.xp })
            : t(review ? 'review.paused' : 'lesson.paused', { xp: paused.xp, n: paused.correct })
      }
    } catch {
      // The checked answers are kept either way; only the message is lost.
    }
    onExit(message)
  }

  /** Practise these now: a short session over the words to watch, which replaces this one. */
  async function practise(itemIds: string[]) {
    if (busy || !onPractice) return
    setBusy(true)
    try {
      const next = await practiceStart(itemIds)
      if (next) onPractice(next)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  /** "Quit this lesson?", remembering what had the focus. */
  function askToQuit() {
    beforeQuit.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    setQuitting(true)
  }

  /**
   * Keep going (or Esc): the dialog closes and the focus goes back where it was, normally the
   * answer box, so typing carries on (added after testing, 2026-12-03); failing that, to the
   * exercise's answer box.
   */
  function keepGoing() {
    setQuitting(false)
    const was = beforeQuit.current
    beforeQuit.current = null
    requestAnimationFrame(() => {
      if (was && was.isConnected && !(was as HTMLButtonElement).disabled && was !== document.body) {
        was.focus()
        return
      }
      const box = document.querySelector<HTMLInputElement>('main input[type="text"]:not([disabled])')
      box?.focus()
    })
  }

  /** Notes: opens the page of the shown exercise's skill over the lesson, which carries on. */
  async function openNotes() {
    if (!exercise) return
    const skillId = started.kind === 'lesson' && started.skill_id ? started.skill_id : exercise.item_id.split('#')[0]
    beforeNotes.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    try {
      setNotes(await skillGet(skillId))
    } catch (reason) {
      setError(errorMessage(reason))
    }
  }

  /**
   * Close (or Esc): the dialog closes and the focus goes to the answer box, where the learner
   * was working (module 15, acceptance test 5), or back to what had it when there is no box.
   */
  function closeNotes() {
    setNotes(null)
    const was = beforeNotes.current
    beforeNotes.current = null
    requestAnimationFrame(() => {
      const box = document.querySelector<HTMLInputElement>('main input[type="text"]:not([disabled])')
      if (box) {
        box.focus()
        return
      }
      if (was && was.isConnected && !(was as HTMLButtonElement).disabled && was !== document.body) was.focus()
    })
  }

  /** Opens the AI setup dialog; its Continue runs `action`, Not now leaves things as they are. */
  function askForSetup(action: () => void) {
    afterSetup.current = action
    setSetup(true)
  }

  /**
   * Opens the short panel for `feature` (module 16); Set it up or Details opens the setup dialog,
   * whose Continue runs `action`; Not now cancels it and sends nothing.
   */
  function askFirst(feature: AiFeature, action: () => void) {
    afterSetup.current = action
    setPanel(feature)
  }

  /**
   * Check with AI, and Try again after the judge's call failed. While AI is not set up it opens
   * the short panel and calls nothing; `ready` is set when the setup dialog's Continue runs it.
   */
  async function checkWithAi(ready = false) {
    if (!exercise) return
    if (!ready && !aiReady) {
      askFirst('check', () => void checkWithAi(true))
      return
    }
    const exerciseId = exercise.id
    setBusy(true)
    setChecking(true)
    setError(null)
    try {
      const result = await exerciseCheck(started.session_id, exerciseId)
      if (result) setGrade(result)
    } catch (reason) {
      if (asAppError(reason)?.code === 'needs_consent') {
        askFirst('check', () => void checkWithAi(true))
      } else {
        setError(errorMessage(reason))
      }
    } finally {
      setBusy(false)
      setChecking(false)
    }
  }

  /**
   * Explain. Without AI it explains from the course's own notes, with no call and no dialog
   * (module 16); with a provider it asks the AI, and when that fails the notes show under the
   * error.
   */
  async function explainThis() {
    if (!exercise) return
    const exerciseId = exercise.id
    if (!aiReady) {
      await explainFromNotes(exerciseId, null)
      return
    }
    setExplain({ state: 'loading' })
    try {
      const result = await explainAnswer(started.session_id, exerciseId)
      if (onScreen.current !== exerciseId) return
      setExplain(result ? { state: 'done', text: result.text, tip: result.tip ?? null } : null)
    } catch (reason) {
      if (onScreen.current !== exerciseId) return
      const appError = asAppError(reason)
      await explainFromNotes(
        exerciseId,
        appError?.code === 'needs_consent'
          ? null
          : (appError ?? { code: '', message: errorMessage(reason), action: null }),
      )
    }
  }

  /** The notes explanation, under `error` when the AI's explanation failed. */
  async function explainFromNotes(exerciseId: string, error: AppError | null) {
    try {
      const notes = await explainNotes(started.session_id, exerciseId)
      if (onScreen.current !== exerciseId) return
      setExplain(notes ? { state: 'notes', notes, error } : null)
    } catch (reason) {
      if (onScreen.current !== exerciseId) return
      setExplain({
        state: 'error',
        error: error ?? asAppError(reason) ?? { code: '', message: errorMessage(reason), action: null },
      })
    }
  }

  /** The completed unit's written story, from the lesson end (module 19). */
  async function readStory(skillId: string) {
    if (!onStory) return
    try {
      const story = await lessonStart(skillId, 'written_story')
      if (story) onStory(story)
    } catch {
      // The path still offers the story; Continue goes back to it.
      onExit()
    }
  }

  /**
   * I was right, after "Accept this answer from now on?": Yes remembers it (accepted from now on),
   * Just this time counts it as right now only.
   */
  async function iWasRight(remember: boolean) {
    if (busy || !exercise) return
    setBusy(true)
    setAsking(false)
    try {
      const result = remember
        ? await exerciseIWasRight(started.session_id, exercise.id)
        : await exerciseRightThisOnce(started.session_id, exercise.id)
      if (result) setGrade(result)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  /**
   * The quick round is over: the pairs made are sent (none made, nothing is sent) and the lesson
   * goes on to its end (module 22).
   */
  async function finishQuickRound(made: number[]) {
    if (busy || !exercise) return
    if (made.length > 0) {
      setBusy(true)
      try {
        await exerciseSubmit(
          started.session_id,
          exercise.id,
          { pairs: made.map((word): [number, number] => [word, word]) },
          Math.max(0, Date.now() - shownAt.current),
          false,
        )
      } catch {
        // The round is a game: a pair count that could not be kept changes nothing.
      } finally {
        setBusy(false)
      }
    }
    goTo(after(index, listenOff, speakOff))
  }

  async function finish() {
    setBusy(true)
    setError(null)
    try {
      const result = await lessonFinish(started.session_id)
      if (result) setSummary(result)
      else onExit()
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  /** The exercise after `from`, past the listening and speaking ones while they are skipped. */
  function after(from: number, skipListening: boolean, skipSpeaking: boolean): number {
    let to = from + 1
    while (
      to < exercises.length &&
      ((skipListening && exercises[to].type === 'listen_type') ||
        (skipSpeaking && exercises[to].type === 'speak'))
    ) {
      to += 1
    }
    return to
  }

  /** Shows exercise `to`, or finishes when there is none. */
  function goTo(to: number) {
    if (to < exercises.length) {
      onScreen.current = null
      setIndex(to)
      setDraft(EMPTY_DRAFT)
      setGrade(null)
      setError(null)
      setLetter(null)
      setLetterAsked(false)
      setHintShown(false)
      setAsking(false)
      setExplain(null)
      setTake(null)
      setSpeakResult(null)
      setSpeakError(null)
    } else {
      void finish()
    }
  }

  function next() {
    if (busy) return
    goTo(after(index, listenOff, speakOff))
  }

  /** Can't listen now: off for an hour, and this lesson goes on without its listening exercises. */
  async function cantListen() {
    if (busy || grade) return
    try {
      await sessionSkip('listen')
    } catch {
      // The lesson skips them all the same.
    }
    setListenOff(true)
    goTo(after(index, true, speakOff))
  }

  // The keyboard, while an exercise is on screen. Enter is taken from any focused element, and
  // its default action prevented, so a focused button is never pressed twice. The listener follows
  // the screen as it is drawn (a layout effect), so a key pressed as soon as an exercise or its
  // result shows is read against what is shown, never against the screen before it.
  useLayoutEffect(() => {
    if (summary) return
    function onKey(event: KeyboardEvent) {
      // The AI setup dialog takes the keyboard while it is open.
      if (setup) return
      if (notes) {
        if (event.key === 'Escape') {
          event.preventDefault()
          closeNotes()
        }
        return
      }
      if (quitting) {
        if (event.key === 'Escape') {
          event.preventDefault()
          keepGoing()
        }
        return
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        // A half-made pair is let go first; Esc with none asks to quit.
        if (!grade && draft.half) {
          setDraft({ ...draft, half: null })
        } else {
          askToQuit()
        }
        return
      }
      // The quick round reads its own keys.
      if (busy || !exercise || quick) return
      const target = event.target
      const typing =
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement && target.type === 'text')
      const plain = !event.ctrlKey && !event.metaKey && !event.altKey
      // Tiles: 1 to 9 add the tile with that number, Backspace removes the last one added.
      if (!grade && !typing && plain && tiles && usesWordBank(exercise, wordBank, tiles)) {
        if (event.key === 'Backspace') {
          if (draft.tiles.length > 0) {
            event.preventDefault()
            setDraft({ ...draft, tiles: draft.tiles.slice(0, -1) })
          }
          return
        }
        if (/^[1-9]$/.test(event.key)) {
          const tile = Number(event.key) - 1
          if (tile < tiles.length && !draft.tiles.includes(tile)) {
            event.preventDefault()
            setDraft({ ...draft, tiles: [...draft.tiles, tile] })
          }
          return
        }
      }
      if (!grade && !typing && plain && exercise.type === 'match_pairs') {
        if (event.key === 'Backspace') {
          if (draft.half) {
            event.preventDefault()
            setDraft({ ...draft, half: null })
          }
          return
        }
        const count = exercise.pairs.length
        const choice = pairKey(event.key, count, meaningOrder(count, exercise.english_order))
        if (choice) {
          event.preventDefault()
          setDraft(choosePair(draft, choice))
          return
        }
      }
      if (event.key === 'Enter') {
        if (grade) {
          event.preventDefault()
          next()
        } else if (exercise.type === 'speak') {
          if (take) {
            event.preventDefault()
            void checkSpeech(false)
          }
        } else {
          // An empty answer is checked too: a typed one shows its first letter, any other says
          // what is missing.
          event.preventDefault()
          void check()
        }
        return
      }
      if (
        !grade &&
        !typing &&
        plain &&
        exercise.type === 'pick_meaning' &&
        /^[1-4]$/.test(event.key)
      ) {
        const choice = Number(event.key) - 1
        if (choice < exercise.options.length) {
          event.preventDefault()
          setDraft({ ...draft, choice })
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  if (summary) {
    return (
      <Summary
        summary={summary}
        kind={practice ? 'practice' : started.kind === 'review' ? 'review' : 'lesson'}
        onContinue={() => onExit()}
        onNextLesson={onNextLesson}
        onPractise={onPractice ? (ids) => void practise(ids) : undefined}
        busy={busy}
        onReadStory={onStory ? (skillId) => void readStory(skillId) : undefined}
      />
    )
  }

  const author = exercise
    ? started.attributions?.find((a) => a.exercise_id === exercise.id)?.author
    : undefined

  const progressName = t('exercise.counter', { i: index + 1, n: exercises.length })
  const headerKey = practice
    ? 'lesson.header_practice'
    : started.kind === 'review'
      ? 'lesson.header_review'
      : started.skill_title
        ? 'lesson.header'
        : 'lesson.header_plain'
  const headerText = t(headerKey, { skill: started.skill_title ?? '', i: index + 1, n: exercises.length })

  return (
    <VoiceContext.Provider value={voice}>
    <main className="lesson">
      {exercise && (
        <header className="lesson-header">
          <p className="counter">{headerText}</p>
          <div
            className="lesson-progress"
            role="progressbar"
            aria-label={progressName}
            aria-valuemin={1}
            aria-valuemax={exercises.length}
            aria-valuenow={index + 1}
          >
            <div className="lesson-progress-fill" style={{ width: `${((index + 1) / exercises.length) * 100}%` }} />
            <span className="visually-hidden">{progressName}</span>
          </div>
          <button type="button" className="notes-button" onClick={() => void openNotes()}>
            {t('lesson.notes')}
          </button>
        </header>
      )}
      {index === 0 && started.notice && <p className="notice">{started.notice}</p>}
      {formCard && (
        <aside className="form-card" aria-label={t('exercise.form_card')}>
          <p lang={lang}>
            {t('exercise.form_card_text', {
              lemma: formCard.lemma.charAt(0).toUpperCase() + formCard.lemma.slice(1),
              meaning: formCard.meaning,
              forms: formCard.forms.join(', '),
            })}
          </p>
        </aside>
      )}
      {index === 0 && started.ai_error && <AiBanner error={started.ai_error} />}
      {exercise && quick && exercise.type === 'match_pairs' ? (
        <QuickRound
          key={exercise.id}
          pairs={exercise.pairs}
          order={exercise.english_order}
          seconds={exercise.timed_seconds ?? 30}
          paused={quitting || notes !== null || setup}
          onDone={(made) => void finishQuickRound(made)}
        />
      ) : exercise ? (
        <ExerciseView
          key={exercise.id}
          exercise={exercise}
          lang={lang}
          language={languageName(lang)}
          wordBank={wordBank}
          tiles={tiles}
          onAnswerWith={answerWith}
          help={{
            hint: hintShown,
            letter,
            letterAsked,
            onHint: () => setHintShown(true),
            onLetter: () => {
              const first = firstLetter(exercise)
              if (first) {
                setLetter(first)
                setLetterAsked(true)
              }
            },
          }}
          draft={draft}
          checked={grade !== null}
          onDraft={setDraft}
          sessionId={started.session_id || null}
          autoPlay={autoplay}
          onCantListen={() => void cantListen()}
          speak={{
            take,
            onTake: setTake,
            result: speakResult,
            passMark,
            error: speakError,
            onError: setSpeakError,
            busy,
            keyboard: !quitting && !setup && !summary,
            claimState,
            onUseLocal: () => void checkSpeech(true),
            onRetry: () => void checkSpeech(false),
            onTryAgain: trySpeakingAgain,
            onCantSpeak: () => void cantSpeak(),
            selfCheck: !aiReady,
            onSaidItRight: () => void saidItRight(),
            onStatus: (status) => setClaimState(status.claim_state),
          }}
        />
      ) : null}
      {letter && !grade && !letterAsked && (
        <p role="status" className="hint starts-with">
          {t('exercise.starts_with', { letter })}
        </p>
      )}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {!quick && (checking || grade) ? (
        // One sheet throughout: "Checking…" turns into the verdict in place.
        <ResultSheet
          grade={grade}
          checking={checking}
          exerciseType={exercise?.type}
          author={author}
          busy={busy}
          claimState={claimState}
          explain={explain}
          onIWasRight={() => setAsking(true)}
          asking={asking}
          onAccept={(remember) => void iWasRight(remember)}
          onCheckWithAi={() => void checkWithAi()}
          aiMarked={!aiReady}
          onExplain={exercise?.type === 'speak' ? undefined : () => void explainThis()}
          onSetUpAi={() => askForSetup(() => void explainThis())}
          onStatus={(status) => setClaimState(status.claim_state)}
          modelAnswer={exercise ? firstAccepted(exercise) : null}
          pairs={exercise?.type === 'match_pairs' ? exercise.pairs : null}
          given={givenText}
          answerPlay={
            exercise && grade && answerInTarget(exercise) ? (
              <PlayButton
                key={`answer-${exercise.id}`}
                text={answerInTarget(exercise) ?? ''}
                lang={lang}
                sessionId={started.session_id || null}
                autoPlay={autoplay && (!gradeSound || soundEnded === grade)}
              />
            ) : undefined
          }
        />
      ) : null}
      {/* The action bar, one element for the whole lesson and the last before any dialog: the
          line naming the keys, then the answer's main button, Check until the answer is graded
          and Continue after, always in the same place. The two are separate elements (keyed), so
          a Check pressed with the mouse never leaves Continue focused. */}
      {!quick && (
      <div className="action-bar">
        <p className="keys">
          {exercise?.type === 'match_pairs'
            ? t('exercise.keys_match', {
                n: exercise.pairs.length,
                last: rowLetter(exercise.pairs.length - 1),
              })
            : t('exercise.keys')}
        </p>
        {exercise && !grade && exercise.type !== 'speak' && (
          <button key="dont-know" type="button" onClick={() => void dontKnow()} disabled={busy}>
            {t('exercise.dont_know')}
          </button>
        )}
        {exercise && !grade ? (
          <button
            key="check"
            type="button"
            className="primary"
            onClick={() => void check()}
            disabled={busy}
          >
            {t('exercise.check')}
          </button>
        ) : (
          <button
            key="continue"
            type="button"
            className="primary"
            onClick={exercise ? next : () => void finish()}
            disabled={busy}
          >
            {t('result.continue')}
          </button>
        )}
      </div>
      )}
      {panel && (
        <AiPanel
          feature={panel}
          onSetUp={() => {
            setPanel(null)
            setSetup(true)
          }}
          onNotNow={() => {
            setPanel(null)
            afterSetup.current = null
          }}
        />
      )}
      {setup && (
        <AiSetupDialog
          onStatus={(status) => {
            setClaimState(status.claim_state)
            setAiReady(status.provider !== 'unset' && !status.needs_consent)
          }}
          onClose={(proceed) => {
            setSetup(false)
            const action = afterSetup.current
            afterSetup.current = null
            if (proceed && action) action()
          }}
          onChooseOther={() => {
            // The answer stays as it is; the provider is chosen in Settings > AI after the lesson.
            setSetup(false)
            afterSetup.current = null
          }}
        />
      )}
      {notes && <SkillNotes detail={notes} onClose={closeNotes} />}
      {quitting && (
        <div className="dialog-backdrop">
          <div role="dialog" aria-modal="true" aria-labelledby={quitTitle} className="dialog">
            <h2 id={quitTitle}>
              {started.kind === 'review' ? t('exercise.quit_review_title') : t('exercise.quit_title')}
            </h2>
            <p>{t('exercise.quit_text')}</p>
            <div className="actions">
              <button type="button" onClick={() => void quit()}>
                {t('exercise.quit')}
              </button>
              <button type="button" className="primary" autoFocus onClick={keepGoing}>
                {t('exercise.keep_going')}
              </button>
            </div>
          </div>
        </div>
      )}
      <BackGuard active={!summary} onLeave={() => void quit()} />
    </main>
    </VoiceContext.Provider>
  )
}
