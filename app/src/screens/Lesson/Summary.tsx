import type { LessonSummary } from '../../api/commands'
import MasteredBadge from '../../components/MasteredBadge'
import StreakBadge from '../../components/StreakBadge'
import { t } from '../../strings'

interface Props {
  summary: LessonSummary
  onContinue: () => void
  /** Read the story of the unit this lesson completed (module 19). */
  onReadStory?: (skillId: string) => void
}

/**
 * What a finished lesson or review earned. The correct answers are counted over the checked ones;
 * an answer left Not checked is counted apart, on its own line, never as a wrong one. The session
 * that takes the day across the daily goal says so once, and a lesson that masters its skill or
 * completes its unit says so (module 15).
 */
export default function Summary({ summary, onContinue, onReadStory }: Props) {
  const story =
    summary.unit_complete?.written_story && onReadStory ? summary.unit_complete.story_skill_id : null
  return (
    <main className="summary">
      <h1>{t('summary.title')}</h1>
      <p className="xp">{t('summary.xp', { xp: summary.xp })}</p>
      <p>{t('summary.correct', { correct: summary.correct, checked: summary.checked })}</p>
      {summary.unchecked > 0 && (
        <p className="unchecked">{t('summary.unchecked', { unchecked: summary.unchecked })}</p>
      )}
      <StreakBadge streak={summary.streak} freezes={summary.freezes} />
      {summary.unit_complete && (
        <section className="moment unit-complete">
          <h2>{t('summary.unit_complete', { n: summary.unit_complete.n, title: summary.unit_complete.title })}</h2>
          {story && onReadStory && (
            <button type="button" className="primary" autoFocus onClick={() => onReadStory(story)}>
              {t('summary.read_story')}
            </button>
          )}
        </section>
      )}
      {summary.skill?.mastered_now && (
        <section className="moment skill-mastered">
          <MasteredBadge />
          <p>{t('summary.skill_mastered', { skill: summary.skill.title })}</p>
          <p className="can-now">{summary.skill.can_now}</p>
        </section>
      )}
      {summary.goal_reached_now && (
        <p className="moment goal-reached">
          {t('summary.goal_reached', { goal: summary.goal_xp })}
          {summary.streak >= 2 && <> {t('summary.days_in_a_row', { n: summary.streak })}</>}
        </p>
      )}
      {summary.message && <p className="record">{summary.message}</p>}
      <div className="actions">
        <button type="button" className={story ? undefined : 'primary'} autoFocus={!story} onClick={onContinue}>
          {t('summary.continue')}
        </button>
      </div>
    </main>
  )
}
