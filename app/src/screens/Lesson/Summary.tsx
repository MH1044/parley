import { useLayoutEffect } from 'react'
import type { LessonSummary, WordLine } from '../../api/commands'
import MasteredBadge from '../../components/MasteredBadge'
import StreakBadge from '../../components/StreakBadge'
import { dialogOpen } from '../../navigation'
import { t } from '../../strings'

interface Props {
  summary: LessonSummary
  /** Which session ended: a lesson, a review, or a practice of the words to watch. */
  kind?: 'lesson' | 'review' | 'practice'
  /** Back to my path (also Esc). */
  onContinue: () => void
  /** Next lesson (module 15): the path's next step, the skill's page first for a new skill. */
  onNextLesson?: () => void
  /** Practise these now: a short session over the words to watch. */
  onPractise?: (itemIds: string[]) => void
  /** Read the story of the unit this lesson completed (module 19). */
  onReadStory?: (skillId: string) => void
  busy?: boolean
}

function Words({ title, lines }: { title: string; lines: WordLine[] }) {
  return (
    <section className="words" aria-label={title}>
      <h2>{title}</h2>
      <ul>
        {lines.map((line) => (
          <li key={line.item_id}>{t('summary.word', { target: line.target, meaning: line.meaning })}</li>
        ))}
      </ul>
    </section>
  )
}

/**
 * What a finished lesson, review or practice earned (module 15): the XP, the correct answers over
 * the checked ones (an answer left Not checked is counted apart, never as a wrong one), the words
 * the lesson taught and the ones to watch with **Practise these now**, the moments (unit complete,
 * skill mastered, goal reached), then **Next lesson** (focused, so Enter starts it) and **Back to
 * my path** (Esc).
 */
export default function Summary({
  summary,
  kind = 'lesson',
  onContinue,
  onNextLesson,
  onPractise,
  onReadStory,
  busy = false,
}: Props) {
  const story =
    summary.unit_complete?.written_story && onReadStory ? summary.unit_complete.story_skill_id : null
  const learned = summary.learned ?? []
  const toWatch = summary.to_watch ?? []
  const perfect =
    summary.total > 0 && summary.unchecked === 0 && summary.checked === summary.total && summary.correct === summary.checked

  // Esc is Back to my path, unless a dialog has it. Attached at commit, so an Esc pressed as the
  // summary appears is never missed.
  useLayoutEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented || dialogOpen()) return
      event.preventDefault()
      onContinue()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onContinue])

  const title =
    kind === 'practice' ? t('summary.title_practice') : kind === 'review' ? t('summary.title_review') : t('summary.title')
  return (
    <main className="summary">
      <h1>{title}</h1>
      <p className="xp">{t('summary.xp', { xp: summary.xp })}</p>
      {(summary.perfect_bonus ?? 0) > 0 && (
        <p className="bonus">
          <span aria-hidden="true">✨ </span>
          {t('summary.perfect_bonus', { n: summary.perfect_bonus ?? 0 })}
        </p>
      )}
      {summary.quick_round && (
        <p className="quick-result">
          {summary.quick_round.matched === summary.quick_round.pairs
            ? t('summary.quick_all', { pairs: summary.quick_round.pairs })
            : t('summary.quick_some', {
                matched: summary.quick_round.matched,
                pairs: summary.quick_round.pairs,
              })}
        </p>
      )}
      <p>
        {perfect
          ? t('summary.perfect', { correct: summary.correct, checked: summary.checked })
          : t('summary.correct', { correct: summary.correct, checked: summary.checked })}
      </p>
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
      {summary.freeze_earned && <p className="moment freeze-earned">{t('summary.freeze_earned')}</p>}
      {summary.message && <p className="record">{summary.message}</p>}
      {learned.length > 0 && <Words title={t('summary.learned')} lines={learned} />}
      {toWatch.length > 0 && (
        <>
          <Words title={t('summary.to_watch')} lines={toWatch} />
          {onPractise && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onPractise(toWatch.map((line) => line.item_id))}
            >
              {t('summary.practise', { m: summary.practice_minutes ?? 1 })}
            </button>
          )}
        </>
      )}
      {summary.skill?.one_more_to_master && !summary.skill.mastered_now && (
        <p className="one-more">{t('summary.one_more', { skill: summary.skill.title })}</p>
      )}
      <div className="action-bar">
        <button type="button" disabled={busy} onClick={onContinue}>
          {t('summary.back')}
        </button>
        {onNextLesson ? (
          <button
            type="button"
            className={story ? undefined : 'primary'}
            autoFocus={!story}
            disabled={busy}
            onClick={onNextLesson}
          >
            {t('summary.next_lesson')}
          </button>
        ) : (
          <button type="button" className={story ? undefined : 'primary'} autoFocus={!story} onClick={onContinue}>
            {t('summary.continue')}
          </button>
        )}
      </div>
    </main>
  )
}
