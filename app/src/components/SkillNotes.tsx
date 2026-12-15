import { useId } from 'react'
import type { SkillDetail } from '../api/commands'
import { t } from '../strings'

interface Props {
  detail: SkillDetail
  onClose: () => void
}

/**
 * The skill's page as a dialog over a lesson (module 15): what it teaches, its grammar note under
 * Notes and its words. It never ends or pauses the lesson; the lesson closes it on Esc and gives
 * the focus back.
 */
export default function SkillNotes({ detail, onClose }: Props) {
  const titleId = useId()
  return (
    <div className="dialog-backdrop">
      <div role="dialog" aria-modal="true" aria-labelledby={titleId} className="dialog skill-notes">
        <h2 id={titleId}>{detail.title}</h2>
        <p className="can-do">{detail.can_do}</p>
        {detail.grammar_note && (
          <section>
            <h3>{t('skill.grammar')}</h3>
            <p>{detail.grammar_note}</p>
          </section>
        )}
        {detail.words.length > 0 && (
          <section>
            <h3>{t('skill.words')}</h3>
            <ul className="words">
              {detail.words.map((word) => (
                <li key={`${word.target}-${word.en}`}>
                  <span className="target">{word.target}</span>{' '}
                  <span className="en" lang="en">
                    {word.en}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}
        <div className="actions">
          <button type="button" className="primary" autoFocus onClick={onClose}>
            {t('skill.close')}
          </button>
        </div>
      </div>
    </div>
  )
}
