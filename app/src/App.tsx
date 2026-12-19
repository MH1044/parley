import { useEffect, useLayoutEffect, useState } from 'react'
import { appStart, asAppError, errorMessage } from './api/commands'
import {
  back,
  begin,
  dialogOpen,
  end,
  forward,
  historyButton,
  historyKey,
  isSecondary,
  open,
  outside,
  type Navigation,
} from './navigation'
import Chat from './screens/Conversation/Chat'
import ConversationList from './screens/Conversation/List'
import DataError from './screens/DataError/DataError'
import Lesson from './screens/Lesson/Lesson'
import Media from './screens/Media/Media'
import Onboarding from './screens/Onboarding/Onboarding'
import Photo from './screens/Photo/Photo'
import Path from './screens/Path/Path'
import Review from './screens/Review/Review'
import Settings from './screens/Settings/Settings'
import SignIn from './screens/SignIn/SignIn'
import Stats from './screens/Stats/Stats'
import Dialogue from './screens/Dialogue/Dialogue'
import Story from './screens/Story/Story'
import { t } from './strings'

export default function App() {
  const [navigation, setNavigation] = useState<Navigation>(() => outside({ name: 'loading' }))
  // Next lesson at a lesson end: the path takes its Continue step as soon as it has loaded.
  const [continueOnPath, setContinueOnPath] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  // Bumped to run app_start again: after a restore, after deleting everything, or on retry.
  const [launches, setLaunches] = useState(0)
  const screen = navigation.screen

  useEffect(() => {
    let cancelled = false
    appStart().then(
      (launch) => {
        if (cancelled) return
        setNotice(launch?.notice ?? null)
        const lang = launch?.onboarded && launch.active_course ? launch.active_course : null
        if (launch?.sign_in) {
          // Sign in with publik comes first (module 21); a launch without the field skips it.
          setNavigation(outside({ name: 'sign_in', lang }))
        } else if (lang) {
          setNavigation(open(outside({ name: 'loading' }), { name: 'path', lang }))
        } else {
          setNavigation(outside({ name: 'onboarding' }))
        }
      },
      (reason: unknown) => {
        if (cancelled) return
        const error = asAppError(reason)
        if (error?.code === 'storage') {
          const details = error.action?.details
          setNavigation(outside({ name: 'data_error', details: typeof details === 'string' ? details : '' }))
        } else {
          setNavigation(outside({ name: 'failed', message: errorMessage(reason) }))
        }
      },
    )
    return () => {
      cancelled = true
    }
  }, [launches])

  // Leaving a screen: Esc on a screen the path opened returns to the path; the mouse's back and
  // forward buttons and Alt+Left and Alt+Right walk the history. The web view's own history
  // navigation, which those buttons and keys would start, is always cancelled, so the page is
  // never left or reloaded. A lesson takes Esc itself (it asks to quit), a dialog takes Esc first
  // (it closes), and nothing leaves a screen while a dialog is open. The listeners follow the
  // screen as it is drawn (a layout effect), so a key pressed as soon as a screen shows is read
  // against that screen, never the one before it.
  useLayoutEffect(() => {
    function step(direction: 'back' | 'forward') {
      if (dialogOpen()) return
      setNavigation((current) => (direction === 'back' ? back(current) : forward(current)))
    }
    function onKey(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        if (event.defaultPrevented || dialogOpen() || !isSecondary(screen)) return
        event.preventDefault()
        const lang = screen.lang
        setNavigation((current) => open(current, { name: 'path', lang }))
        return
      }
      const direction = historyKey(event)
      if (!direction) return
      event.preventDefault()
      step(direction)
    }
    // A side button arrives as mousedown, mouseup and auxclick: all three are cancelled, and the
    // move happens once, on mouseup.
    function onMouse(event: MouseEvent) {
      const direction = historyButton(event)
      if (!direction) return
      event.preventDefault()
      if (event.type === 'mouseup') step(direction)
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('mousedown', onMouse)
    window.addEventListener('mouseup', onMouse)
    window.addEventListener('auxclick', onMouse)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('mousedown', onMouse)
      window.removeEventListener('mouseup', onMouse)
      window.removeEventListener('auxclick', onMouse)
    }
  }, [screen])

  const restart = () => {
    setNotice(null)
    setNavigation(outside({ name: 'loading' }))
    setLaunches((n) => n + 1)
  }

  const toPath = (lang: string) => () => setNavigation((current) => open(current, { name: 'path', lang }))
  // Back to the path from a lesson or story; a lesson quit part way says what it earned.
  const endActivity = (lang: string) => (message?: string) => {
    if (typeof message === 'string' && message.length > 0) setNotice(message)
    setNavigation((current) => end(current, lang))
  }
  // A new step of the history is a new screen, even when it shows the same screen as another.
  const step = navigation.at

  let body
  switch (screen.name) {
    case 'loading':
      body = (
        <main className="loading">
          <p>{t('app.loading')}</p>
        </main>
      )
      break
    case 'failed':
      body = (
        <main className="failed">
          <p role="alert">{t('app.error', { message: screen.message })}</p>
          <button type="button" onClick={restart}>
            {t('app.retry')}
          </button>
        </main>
      )
      break
    case 'data_error':
      body = <DataError details={screen.details} onRestart={restart} />
      break
    case 'sign_in': {
      const lang = screen.lang
      body = (
        <SignIn
          onDone={() =>
            setNavigation(
              lang ? open(outside({ name: 'loading' }), { name: 'path', lang }) : outside({ name: 'onboarding' }),
            )
          }
        />
      )
      break
    }
    case 'onboarding':
      body = <Onboarding onDone={(lang) => setNavigation((current) => open(current, { name: 'path', lang }))} />
      break
    case 'path': {
      const lang = screen.lang
      body = (
        <Path
          key={`${step}:${lang}`}
          lang={lang}
          continueAtOnce={continueOnPath}
          onContinued={() => setContinueOnPath(false)}
          onStart={(started) =>
            setNavigation((current) =>
              begin(
                current,
                started.kind === 'story' || started.kind === 'dialogue'
                  ? { name: 'story', lang, started }
                  : { name: 'lesson', lang, started },
              ),
            )
          }
          onNothingToReview={(text) =>
            setNavigation((current) => open(current, { name: 'review_empty', lang, notice: text }))
          }
          onStats={() => setNavigation((current) => open(current, { name: 'stats', lang }))}
          onConversations={() => setNavigation((current) => open(current, { name: 'conversations', lang }))}
          onPhoto={() => setNavigation((current) => open(current, { name: 'photo', lang }))}
          onMedia={() => setNavigation((current) => open(current, { name: 'media', lang }))}
          onSettings={(tab) => setNavigation((current) => open(current, { name: 'settings', lang, tab }))}
        />
      )
      break
    }
    case 'lesson':
      body = (
        <Lesson
          key={screen.started.session_id}
          started={screen.started}
          lang={screen.lang}
          practice={screen.practice}
          onExit={endActivity(screen.lang)}
          onNextLesson={() => {
            // Back on the path, which takes its next step at once (module 15).
            setContinueOnPath(true)
            const lang = screen.lang
            setNavigation((current) => end(current, lang))
          }}
          onPractice={(practice) => {
            const lang = screen.lang
            setNavigation((current) => begin(current, { name: 'lesson', lang, started: practice, practice: true }))
          }}
          onStory={(story) => {
            const lang = screen.lang
            setNavigation((current) => begin(current, { name: 'story', lang, started: story }))
          }}
        />
      )
      break
    case 'story':
      body =
        screen.started.kind === 'dialogue' ? (
          <Dialogue key={screen.started.session_id} started={screen.started} onExit={endActivity(screen.lang)} />
        ) : (
          <Story key={screen.started.session_id} started={screen.started} onExit={endActivity(screen.lang)} />
        )
      break
    case 'conversations': {
      const lang = screen.lang
      body = (
        <ConversationList
          key={step}
          lang={lang}
          onBack={toPath(lang)}
          onOpen={(conversationId) =>
            setNavigation((current) => begin(current, { name: 'conversation', lang, conversationId }))
          }
        />
      )
      break
    }
    case 'conversation': {
      const lang = screen.lang
      body = (
        <Chat
          key={screen.conversationId}
          conversationId={screen.conversationId}
          lang={lang}
          onExit={() => setNavigation((current) => open(current, { name: 'conversations', lang }))}
        />
      )
      break
    }
    case 'photo':
      body = <Photo key={step} lang={screen.lang} onBack={toPath(screen.lang)} />
      break
    case 'media':
      body = <Media key={step} lang={screen.lang} onBack={toPath(screen.lang)} />
      break
    case 'review_empty':
      body = <Review key={step} notice={screen.notice} onBack={toPath(screen.lang)} />
      break
    case 'stats':
      body = <Stats key={step} lang={screen.lang} onBack={toPath(screen.lang)} />
      break
    case 'settings':
      body = <Settings key={step} initialTab={screen.tab} onBack={toPath(screen.lang)} onRestart={restart} />
      break
  }

  return (
    <>
      {notice && (
        <div role="status" className="notice-banner">
          <p>{notice}</p>
          <button type="button" onClick={() => setNotice(null)}>
            {t('app.notice_dismiss')}
          </button>
        </div>
      )}
      {body}
    </>
  )
}
