import { useEffect, useRef, useState, type FormEvent } from 'react'
import {
  asAppError,
  conversationAddWord,
  conversationEnd,
  conversationGet,
  conversationTranscribe,
  conversationTurn,
  errorMessage,
  micStart,
  micStop,
  onConversationDelta,
  onConversationWithdrawn,
  type AppError,
  type ConversationState,
  type ConversationSummary,
  type TurnView,
} from '../../api/commands'
import AiBanner from '../../components/AiBanner'
import PlayButton from '../../components/PlayButton'
import { t } from '../../strings'
import ConversationSummaryView from './Summary'

interface Props {
  conversationId: string
  lang: string
  /** Back to the path (or the list), once the conversation is left or done. */
  onExit: () => void
}

/** An error a command rejected with, as an AppError. */
function toAppError(reason: unknown): AppError {
  return asAppError(reason) ?? { code: '', message: errorMessage(reason), action: null }
}

/** The longest take of a role-play turn, in seconds. */
const MAX_TAKE_S = 30

/**
 * The words of a partner's turn, those outside the learner's words and the syllabus underlined
 * (module 11): pressing one shows the turn's English and **Add to reviews**.
 */
function Words({
  turn,
  lang,
  onPick,
}: {
  turn: TurnView
  lang: string
  onPick: (word: string) => void
}) {
  const fresh = new Set(turn.new_words.map((word) => word.toLowerCase()))
  const parts = turn.text.split(/([\p{L}\p{M}][\p{L}\p{M}'’-]*)/u)
  return (
    <span lang={lang}>
      {parts.map((part, i) =>
        fresh.has(part.toLowerCase()) ? (
          <button key={i} type="button" className="new-word" onClick={() => onPick(part)}>
            {part}
          </button>
        ) : (
          <span key={i}>{part}</span>
        ),
      )}
    </span>
  )
}

/**
 * A role-play (docs/modules/11-conversation-roleplay.md): the turns, the goals ticked as they are
 * reached, "Turn {n} of {cap}" and the running cost; the learner writes or speaks, the reply
 * streams in greyed and becomes the turn only when it has passed its checks, and is spoken then.
 * A turn that fails stays in the input with the error and its one way out. End conversation
 * leads to the summary.
 */
export default function Chat({ conversationId, lang, onExit }: Props) {
  const [state, setState] = useState<ConversationState | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [input, setInput] = useState('')
  const [spoken, setSpoken] = useState(false)
  const [sending, setSending] = useState(false)
  const [provisional, setProvisional] = useState<string | null>(null)
  const [error, setError] = useState<AppError | null>(null)
  const [recording, setRecording] = useState(false)
  const [transcribing, setTranscribing] = useState(false)
  const [picked, setPicked] = useState<{ turn: TurnView; word: string } | null>(null)
  const [added, setAdded] = useState<string | null>(null)
  const [summary, setSummary] = useState<ConversationSummary | null>(null)
  const [summarising, setSummarising] = useState(false)
  // Turns made in this view are read aloud as they appear (after validation); earlier ones wait
  // for Play. The opening of a conversation just begun is read aloud too.
  const [aloud, setAloud] = useState<number | null>(null)
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    conversationGet(conversationId).then(
      (found) => {
        if (cancelled || !found) return
        setState(found)
        if (found.turn === 0 && !found.ended) setAloud(0)
      },
      (reason: unknown) => {
        if (!cancelled) setLoadError(errorMessage(reason))
      },
    )
    return () => {
      cancelled = true
    }
  }, [conversationId])

  useEffect(() => {
    const stops = [
      onConversationDelta((delta) => {
        if (delta.conversation_id === conversationId && mounted.current) setProvisional(delta.text)
      }),
      onConversationWithdrawn((id) => {
        if (id === conversationId && mounted.current) setProvisional(null)
      }),
    ]
    return () => {
      for (const stop of stops) void stop.then((fn) => fn())
    }
  }, [conversationId])

  async function send(event?: FormEvent) {
    event?.preventDefault()
    const text = input.trim()
    if (!text || sending || !state || state.closed) return
    setSending(true)
    setError(null)
    setProvisional(null)
    setPicked(null)
    try {
      const result = await conversationTurn(conversationId, text, spoken)
      const next = await conversationGet(conversationId)
      if (!mounted.current) return
      if (next) {
        setState(next)
        setAloud(next.turns.length > 0 ? next.turns[next.turns.length - 1].n : null)
      }
      if (result || next) {
        setInput('')
        setSpoken(false)
      }
    } catch (reason) {
      // The turn is not stored: its text stays in the input and the streamed text goes.
      if (mounted.current) setError(toAppError(reason))
    } finally {
      if (mounted.current) {
        setSending(false)
        setProvisional(null)
      }
    }
  }

  async function speak() {
    setError(null)
    if (recording) {
      setRecording(false)
      setTranscribing(true)
      try {
        const take = await micStop()
        if (!take) return
        const heard = await conversationTranscribe(conversationId, take.id, false)
        if (heard && mounted.current) {
          setInput(heard.text)
          setSpoken(true)
        }
      } catch (reason) {
        if (mounted.current) setError(toAppError(reason))
      } finally {
        if (mounted.current) setTranscribing(false)
      }
      return
    }
    try {
      await micStart(MAX_TAKE_S)
      setRecording(true)
    } catch (reason) {
      setError(toAppError(reason))
    }
  }

  async function addReview() {
    if (!picked) return
    try {
      const done = await conversationAddWord(conversationId, picked.turn.n, picked.word)
      setAdded(done?.added === false ? t('conversation.already_added') : t('conversation.added'))
    } catch (reason) {
      setAdded(errorMessage(reason))
    }
  }

  async function end() {
    setSummarising(true)
    setError(null)
    try {
      const made = await conversationEnd(conversationId)
      if (made && mounted.current) setSummary(made)
    } catch (reason) {
      if (mounted.current) setError(toAppError(reason))
    } finally {
      if (mounted.current) setSummarising(false)
    }
  }

  if (summary) {
    return (
      <ConversationSummaryView
        summary={summary}
        lang={lang}
        busy={summarising}
        onAgain={() => void end()}
        onDone={onExit}
      />
    )
  }
  if (loadError) {
    return (
      <main className="conversation">
        <p role="alert">{loadError}</p>
        <button type="button" onClick={onExit}>
          {t('conversations.back')}
        </button>
      </main>
    )
  }
  if (!state) {
    return (
      <main className="conversation">
        <p>{t('conversations.loading')}</p>
      </main>
    )
  }

  const capReached = error?.code === 'turn_cap_reached'
  const closed = state.closed || capReached
  return (
    <main className="conversation">
      <header>
        <h1>{state.title_en}</h1>
        <p>{state.setting_en}</p>
        <p aria-live="polite">{state.turn_label}</p>
        <p>{state.cost_line}</p>
      </header>
      <ul className="goals" aria-label={t('conversations.goals')}>
        {state.goals.map((goal) => (
          <li key={goal.id}>
            <span aria-hidden="true">{goal.done ? '✓' : '○'}</span>{' '}
            {goal.done
              ? t('conversation.goal_done', { goal: goal.text_en })
              : t('conversation.goal_open', { goal: goal.text_en })}
          </li>
        ))}
      </ul>
      <ol className="turns">
        {state.turns.map((turn) => (
          <li key={turn.n} className={turn.role}>
            {turn.role === 'partner' ? (
              <>
                <p>
                  <Words
                    turn={turn}
                    lang={lang}
                    onPick={(word) => {
                      setPicked({ turn, word })
                      setAdded(null)
                    }}
                  />
                </p>
                <PlayButton
                  text={turn.text}
                  lang={lang}
                  sessionId={conversationId}
                  autoPlay={aloud === turn.n}
                />
              </>
            ) : (
              <>
                <p>
                  <strong>{t('conversation.you')}: </strong>
                  <span lang={lang}>{turn.text}</span>
                </p>
                {turn.correction && (
                  <p className="correction">
                    <span lang={lang}>{t('conversation.better', { corrected: turn.correction.corrected })}</span>
                    <br />
                    {turn.correction.explanation_en}
                  </p>
                )}
              </>
            )}
          </li>
        ))}
        {provisional !== null && (
          <li className="partner provisional" aria-busy="true">
            <p style={{ opacity: 0.6 }} lang={lang}>
              {provisional}
            </p>
          </li>
        )}
      </ol>
      {picked && (
        <section className="word-card" role="group" aria-label={t('conversation.words_title')}>
          <p>
            <strong lang={lang}>{picked.word}</strong>
          </p>
          <p>{picked.turn.text_en}</p>
          <button type="button" onClick={() => void addReview()}>
            {t('conversation.add_review')}
          </button>
          {added && <p role="status">{added}</p>}
        </section>
      )}
      {error && !capReached && <AiBanner error={error} onRetry={() => void send()} />}
      {capReached && <p role="alert">{t('conversation.cap_reached')}</p>}
      {closed ? (
        !capReached && <p role="status">{t('conversation.ended')}</p>
      ) : (
        <form onSubmit={(event) => void send(event)}>
          <label htmlFor="conversation-input">{t('conversation.input_label')}</label>
          <textarea
            id="conversation-input"
            lang={lang}
            value={input}
            placeholder={t('conversation.placeholder')}
            disabled={sending}
            onChange={(event) => {
              setInput(event.target.value)
              setSpoken(false)
            }}
          />
          <div className="actions">
            <button type="submit" className="primary" disabled={sending || input.trim() === ''}>
              {sending ? t('conversation.sending') : t('conversation.send')}
            </button>
            <button type="button" disabled={sending || transcribing} onClick={() => void speak()}>
              {recording ? t('conversation.stop') : t('conversation.speak')}
            </button>
          </div>
          {transcribing && <p role="status">{t('conversation.transcribing')}</p>}
        </form>
      )}
      <div className="actions">
        <button type="button" className={closed ? 'primary' : undefined} disabled={sending || summarising} onClick={() => void end()}>
          {summarising ? t('conversation.summarising') : t('conversation.end')}
        </button>
        <button type="button" disabled={sending} onClick={onExit}>
          {t('conversation.leave')}
        </button>
      </div>
    </main>
  )
}
