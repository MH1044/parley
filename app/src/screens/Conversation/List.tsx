import { useEffect, useState } from 'react'
import {
  asAppError,
  conversationStart,
  errorMessage,
  scenarioList,
  type ScenarioList,
} from '../../api/commands'
import AiPanel from '../../components/AiPanel'
import AiSetupDialog from '../../components/AiSetupDialog'
import { t } from '../../strings'

interface Props {
  lang: string
  /** A conversation was started or resumed: open it. */
  onOpen: (conversationId: string) => void
  onBack: () => void
}

/**
 * The Conversation tab (docs/modules/11-conversation-roleplay.md): the scenarios of the course,
 * each with its goals and **Start**, or **Continue: {scenario}, turn {n}** while one is
 * unfinished. While AI is not set up the short panel opens first, before the consent dialog
 * (module 16, Scope 5); with no connection and no local model the page says so and offers no
 * Start. Starting a conversation makes no AI call.
 */
export default function ConversationList({ lang, onOpen, onBack }: Props) {
  const [list, setList] = useState<ScenarioList | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [setup, setSetup] = useState(false)
  const [reload, setReload] = useState(0)

  useEffect(() => {
    let cancelled = false
    scenarioList(lang).then(
      (found) => {
        if (!cancelled && found) setList(found)
      },
      (reason: unknown) => {
        if (!cancelled) setError(errorMessage(reason))
      },
    )
    return () => {
      cancelled = true
    }
  }, [lang, reload])

  async function start(scenarioId: string) {
    setBusy(true)
    setError(null)
    try {
      const started = await conversationStart(lang, scenarioId)
      if (started) onOpen(started.id)
    } catch (reason) {
      if (asAppError(reason)?.code === 'needs_consent') setReload((n) => n + 1)
      else setError(errorMessage(reason))
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="conversations">
      <header>
        <h1>{t('conversations.title')}</h1>
        <button type="button" onClick={onBack}>
          {t('conversations.back')}
        </button>
      </header>
      <p>{t('conversations.intro')}</p>
      {error && <p role="alert">{error}</p>}
      {list?.message && <p role="status">{list.message}</p>}
      {!list && !error && <p>{t('conversations.loading')}</p>}
      {list && !list.needs_setup && (
        <ul className="scenarios">
          {list.scenarios.map((scenario) => (
            <li key={scenario.id} className="scenario">
              <h2>{scenario.title_en}</h2>
              <p>
                {scenario.setting_en} ({scenario.cefr}) {t('conversations.turns_up_to', { cap: scenario.turn_cap })}
              </p>
              <h3>{t('conversations.goals')}</h3>
              <ul>
                {scenario.goals.map((goal) => (
                  <li key={goal.id}>{goal.text_en}</li>
                ))}
              </ul>
              <div className="actions">
                {scenario.unfinished && list.ready && (
                  <button
                    type="button"
                    className="primary"
                    disabled={busy}
                    onClick={() => scenario.unfinished && onOpen(scenario.unfinished.conversation_id)}
                  >
                    {t('conversations.continue', {
                      scenario: scenario.title_en,
                      n: scenario.unfinished.turn,
                    })}
                  </button>
                )}
                {list.ready && (
                  <button type="button" disabled={busy} onClick={() => void start(scenario.id)}>
                    {t('conversations.start')}
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
      {list?.needs_setup && !setup && (
        <AiPanel feature="conversation" onSetUp={() => setSetup(true)} onNotNow={onBack} />
      )}
      {setup && (
        <AiSetupDialog
          onStatus={() => undefined}
          onClose={() => {
            setSetup(false)
            setReload((n) => n + 1)
          }}
          onChooseOther={() => {
            setSetup(false)
            onBack()
          }}
        />
      )}
    </main>
  )
}
