import { useState } from 'react'
import {
  asAppError,
  errorMessage,
  filePick,
  photoSave,
  photoVocab,
  type AppError,
  type PhotoResult,
} from '../../api/commands'
import AiBanner from '../../components/AiBanner'
import AiPanel from '../../components/AiPanel'
import AiSetupDialog from '../../components/AiSetupDialog'
import { t } from '../../strings'

interface Props {
  lang: string
  onBack: () => void
}

/** The file name of a path, for the line that says which photo is chosen. */
function baseName(path: string): string {
  const parts = path.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

/**
 * The Photo tab (docs/modules/12-photo-vocabulary-and-your-media.md): choose a photo, **Find
 * words**, tick the words worth keeping (the ones the model was at least half sure of are ticked
 * already, each with its article in the colour of its gender) and **Save to my words**. The photo
 * is sent only when Find words is pressed, shrunk and with no metadata, and is never kept. While AI
 * is not set up the Path button opens the short panel first (module 16), and the first request asks
 * for consent (I12).
 */
export default function Photo({ lang, onBack }: Props) {
  const [path, setPath] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<PhotoResult | null>(null)
  const [ticked, setTicked] = useState<boolean[]>([])
  const [error, setError] = useState<AppError | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [consent, setConsent] = useState(false)
  const [setup, setSetup] = useState(false)

  async function choose() {
    setError(null)
    setMessage(null)
    try {
      const picked = await filePick('photo')
      if (picked) {
        setPath(picked)
        setResult(null)
        setTicked([])
      }
    } catch (reason) {
      setError(asAppError(reason) ?? { code: 'storage', message: errorMessage(reason), action: null })
    }
  }

  async function find() {
    if (!path) return
    setBusy(true)
    setError(null)
    setMessage(null)
    try {
      const found = await photoVocab(lang, path)
      if (found) {
        setResult(found)
        setTicked(found.words.map((word) => word.ticked))
      }
    } catch (reason) {
      const failure = asAppError(reason)
      if (failure?.code === 'needs_consent') setConsent(true)
      else setError(failure ?? { code: 'storage', message: errorMessage(reason), action: null })
    } finally {
      setBusy(false)
    }
  }

  async function save() {
    if (!result) return
    const chosen = result.words.filter((_, index) => ticked[index])
    if (chosen.length === 0) {
      setMessage(t('photo.none_ticked'))
      return
    }
    setBusy(true)
    setError(null)
    try {
      const saved = await photoSave(
        lang,
        chosen.map(({ en, target, article, gender, plural }) => ({ en, target, article, gender, plural })),
      )
      if (saved) {
        setMessage(
          saved.already > 0
            ? `${t('photo.saved', { added: saved.added })} ${t('photo.already', { already: saved.already })}`
            : t('photo.saved', { added: saved.added }),
        )
      }
    } catch (reason) {
      setError(asAppError(reason) ?? { code: 'storage', message: errorMessage(reason), action: null })
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="photo">
      <header>
        <h1>{t('photo.title')}</h1>
        <button type="button" onClick={onBack}>
          {t('photo.back')}
        </button>
      </header>
      <p>{t('photo.intro')}</p>
      <div className="actions">
        <button type="button" disabled={busy} onClick={() => void choose()}>
          {path ? t('photo.choose_another') : t('photo.choose')}
        </button>
        {path && (
          <>
            <span>{t('photo.chosen', { name: baseName(path) })}</span>
            <button type="button" className="primary" disabled={busy} onClick={() => void find()}>
              {t('photo.find')}
            </button>
          </>
        )}
      </div>
      {busy && !result && <p role="status">{t('photo.finding')}</p>}
      {error && <AiBanner error={error} onRetry={() => void find()} />}
      {result && (
        <section aria-label={t('photo.title')}>
          {result.cached && <p role="status">{t('photo.cached')}</p>}
          <ul className="photo-words">
            {result.words.map((word, index) => (
              <li key={word.target} className={`gender-${word.gender}`}>
                <label>
                  <input
                    type="checkbox"
                    checked={ticked[index] ?? false}
                    onChange={() =>
                      setTicked((current) => current.map((on, i) => (i === index ? !on : on)))
                    }
                  />{' '}
                  <strong className={`gender-${word.gender}`}>{word.target}</strong> · {word.en}
                  {word.plural && <> · {t('photo.plural', { plural: word.plural })}</>}
                  {' · '}
                  <span className="gender-name">{t(`photo.gender.${word.gender as 'm' | 'f' | 'n'}`)}</span>
                  {!word.ticked && <em> ({t('photo.unsure')})</em>}
                </label>
              </li>
            ))}
          </ul>
          <button type="button" className="primary" disabled={busy} onClick={() => void save()}>
            {t('photo.save')}
          </button>
        </section>
      )}
      {message && <p role="status">{message}</p>}
      {consent && !setup && (
        <AiPanel feature="photo" onSetUp={() => setSetup(true)} onNotNow={() => setConsent(false)} />
      )}
      {setup && (
        <AiSetupDialog
          onStatus={() => undefined}
          onClose={(proceed) => {
            setSetup(false)
            setConsent(false)
            if (proceed) void find()
          }}
          onChooseOther={() => {
            setSetup(false)
            setConsent(false)
            onBack()
          }}
        />
      )}
    </main>
  )
}
