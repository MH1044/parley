import { t } from '../../strings'
import AiBanner from '../../components/AiBanner'
import type { ConversationSummary } from '../../api/commands'

interface Props {
  summary: ConversationSummary
  lang: string
  /** Summarise again: one more request for the same conversation. */
  onAgain: () => void
  busy: boolean
  onDone: () => void
}

/**
 * The end of a conversation (docs/modules/11-conversation-roleplay.md): the summary, the
 * mistakes with their corrections and the items saved as new cards of the reviews. When the AI
 * summary could not be had, the corrections of the conversation stand in for it, the reason shows
 * as any AI error does, and **Summarise again** makes exactly one more request. Without mistakes
 * the page says so.
 */
export default function ConversationSummaryView({ summary, lang, onAgain, busy, onDone }: Props) {
  return (
    <main className="conversation-summary">
      <h1>{t('conversation.summary_title')}</h1>
      {busy && <p role="status">{t('conversation.summarising')}</p>}
      {summary.summary_en ? (
        <p className="summary-text">{summary.summary_en}</p>
      ) : (
        summary.fallback && <p role="status">{t('conversation.offline_summary')}</p>
      )}
      {summary.error && <AiBanner error={summary.error} />}
      <ul className="goals" aria-label={t('conversations.goals')}>
        {summary.goals.map((goal) => (
          <li key={goal.id}>
            <span aria-hidden="true">{goal.done ? '✓' : '○'}</span>{' '}
            {goal.done
              ? t('conversation.goal_done', { goal: goal.text_en })
              : t('conversation.goal_open', { goal: goal.text_en })}
          </li>
        ))}
      </ul>
      <section>
        <h2>{t('conversation.mistakes')}</h2>
        {summary.mistakes.length === 0 ? (
          <p>{t('conversation.no_mistakes')}</p>
        ) : (
          <ul>
            {summary.mistakes.map((mistake, i) => (
              <li key={i}>
                <del lang={lang}>{mistake.original}</del> <ins lang={lang}>{mistake.corrected}</ins>
                <br />
                {mistake.explanation_en}
              </li>
            ))}
          </ul>
        )}
      </section>
      {summary.items.length > 0 && (
        <section>
          <h2>{t('conversation.items')}</h2>
          <ul>
            {summary.items.map((item) => (
              <li key={item.id}>
                <span lang={lang}>{item.target}</span>: {item.en}
              </li>
            ))}
          </ul>
        </section>
      )}
      <p>{t('conversation.xp', { xp: summary.xp })}</p>
      <p>{summary.cost_line}</p>
      <div className="actions">
        {summary.fallback && (
          <button type="button" disabled={busy} onClick={onAgain}>
            {t('conversation.summarise_again')}
          </button>
        )}
        <button type="button" className="primary" onClick={onDone}>
          {t('conversation.done')}
        </button>
      </div>
    </main>
  )
}
