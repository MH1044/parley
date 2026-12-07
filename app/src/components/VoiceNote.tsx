import { languageName, t } from '../strings'

interface Props {
  /** The course language's code. */
  lang: string
  /** Opens Settings > Audio, which has the full help for each platform. */
  onHowTo: () => void
  /** Hides the note for this language from now on. */
  onDismiss: () => void
}

/**
 * The path's one note while the course language has no voice (module 16): "No French voice yet,
 * so listening exercises are off.", with How to add a voice and Don't show again.
 */
export default function VoiceNote({ lang, onHowTo, onDismiss }: Props) {
  return (
    <section className="voice-note" aria-label={t('voice_note.region')}>
      <p>{t('voice_note.text', { language: languageName(lang) })}</p>
      <div className="actions">
        <button type="button" onClick={onHowTo}>
          {t('voice_note.how')}
        </button>
        <button type="button" onClick={onDismiss}>
          {t('voice_note.dismiss')}
        </button>
      </div>
    </section>
  )
}
