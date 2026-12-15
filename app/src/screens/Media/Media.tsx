import { useCallback, useEffect, useState } from 'react'
import {
  asAppError,
  errorMessage,
  filePick,
  mediaGet,
  mediaImport,
  mediaList,
  mediaPlay,
  mediaSaveSentence,
  mediaTranscribe,
  mediaTranslate,
  mediaTranslateAll,
  onMediaProgress,
  type AppError,
  type MediaPlan,
  type MediaProgress,
  type MediaSummary,
  type Transcript,
} from '../../api/commands'
import AiBanner from '../../components/AiBanner'
import AiPanel from '../../components/AiPanel'
import AiSetupDialog from '../../components/AiSetupDialog'
import { t } from '../../strings'

interface Props {
  lang: string
  onBack: () => void
}

function failure(reason: unknown): AppError {
  return asAppError(reason) ?? { code: 'storage', message: errorMessage(reason), action: null }
}

/** Whole minutes of a length in milliseconds, at least one. */
function minutes(ms: number): number {
  return Math.max(1, Math.round(ms / 60000))
}

/**
 * The Your media tab (docs/modules/12-photo-vocabulary-and-your-media.md): the files you imported,
 * **Choose a file**, and a file's transcript. A file with more than ten parts to transcribe with a
 * metered provider shows its number of calls and estimated cost first and waits for
 * **Transcribe**, **Use the local model** or **Cancel**; the sound goes out in pieces, one at a
 * time, only after that. A transcription that stops (a payment problem, no connection) keeps its
 * finished parts and **Continue** resumes it. Tapping a sentence translates it once; **Play from
 * here** plays the original file; **Save to reviews** makes the sentence an item of your own.
 */
export default function Media({ lang, onBack }: Props) {
  const [files, setFiles] = useState<MediaSummary[] | null>(null)
  const [openId, setOpenId] = useState<string | null>(null)
  const [plan, setPlan] = useState<MediaPlan | null>(null)
  const [transcript, setTranscript] = useState<Transcript | null>(null)
  const [progress, setProgress] = useState<MediaProgress | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<AppError | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [confirmAll, setConfirmAll] = useState(false)
  const [consent, setConsent] = useState(false)
  const [setup, setSetup] = useState(false)
  const [reload, setReload] = useState(0)

  useEffect(() => {
    let cancelled = false
    let stop: (() => void) | null = null
    void onMediaProgress((next) => {
      if (!cancelled) setProgress(next)
    }).then((unlisten) => {
      if (cancelled) unlisten()
      else stop = unlisten
    })
    return () => {
      cancelled = true
      stop?.()
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    mediaList(lang).then(
      (found) => {
        if (!cancelled && found) setFiles(found)
      },
      (reason: unknown) => {
        if (!cancelled) setError(failure(reason))
      },
    )
    return () => {
      cancelled = true
    }
  }, [lang, reload])

  const refresh = useCallback(async (id: string) => {
    try {
      const found = await mediaGet(id)
      if (found) setTranscript(found)
    } catch (reason) {
      setError(failure(reason))
    }
  }, [])

  async function openFile(id: string) {
    setOpenId(id)
    await refresh(id)
  }

  async function choose() {
    setError(null)
    setMessage(null)
    try {
      const picked = await filePick('media')
      if (!picked) return
      setBusy(true)
      const imported = await mediaImport(lang, picked)
      if (!imported) return
      setReload((n) => n + 1)
      if (imported.chunks_done >= imported.chunks_total) {
        await openFile(imported.media_id)
      } else {
        setPlan(imported)
      }
    } catch (reason) {
      setError(failure(reason))
    } finally {
      setBusy(false)
    }
  }

  async function transcribe(mediaId: string, confirmed: boolean, local: boolean) {
    setBusy(true)
    setError(null)
    setProgress(null)
    try {
      await mediaTranscribe(mediaId, confirmed, local)
      setPlan(null)
      setReload((n) => n + 1)
      setOpenId(mediaId)
      await refresh(mediaId)
    } catch (reason) {
      const problem = failure(reason)
      if (problem.code === 'needs_consent') setConsent(true)
      else setError(problem)
      setReload((n) => n + 1)
      if (openId) await refresh(openId)
    } finally {
      setBusy(false)
    }
  }

  async function translate(mediaId: string, n: number) {
    setBusy(true)
    setError(null)
    try {
      await mediaTranslate(mediaId, n)
      await refresh(mediaId)
    } catch (reason) {
      const problem = failure(reason)
      if (problem.code === 'needs_consent') setConsent(true)
      else setError(problem)
    } finally {
      setBusy(false)
    }
  }

  async function translateAll(mediaId: string, confirmed: boolean) {
    setBusy(true)
    setError(null)
    setConfirmAll(false)
    try {
      await mediaTranslateAll(mediaId, confirmed)
      await refresh(mediaId)
    } catch (reason) {
      const problem = failure(reason)
      if (problem.code === 'needs_consent') setConsent(true)
      else setError(problem)
      await refresh(mediaId)
    } finally {
      setBusy(false)
    }
  }

  async function play(mediaId: string, n: number) {
    setError(null)
    try {
      await mediaPlay(mediaId, n)
    } catch (reason) {
      setError(failure(reason))
    }
  }

  async function save(mediaId: string, n: number) {
    setBusy(true)
    setError(null)
    setMessage(null)
    try {
      await mediaSaveSentence(mediaId, n)
      setMessage(t('media.saved'))
      await refresh(mediaId)
    } catch (reason) {
      const problem = failure(reason)
      if (problem.code === 'needs_consent') setConsent(true)
      else setError(problem)
    } finally {
      setBusy(false)
    }
  }

  const header = (
    <header>
      <h1>{t('media.title')}</h1>
      {openId ? (
        <button
          type="button"
          onClick={() => {
            setOpenId(null)
            setTranscript(null)
            setError(null)
            setMessage(null)
            setReload((n) => n + 1)
          }}
        >
          {t('media.back_to_files')}
        </button>
      ) : (
        <button type="button" onClick={onBack}>
          {t('media.back')}
        </button>
      )}
    </header>
  )

  const dialogs = (
    <>
      {consent && !setup && (
        <AiPanel feature="media" onSetUp={() => setSetup(true)} onNotNow={() => setConsent(false)} />
      )}
      {setup && (
        <AiSetupDialog
          onStatus={() => undefined}
          onClose={() => {
            setSetup(false)
            setConsent(false)
          }}
          onChooseOther={() => {
            setSetup(false)
            setConsent(false)
            onBack()
          }}
        />
      )}
    </>
  )

  if (openId) {
    const open = transcript
    return (
      <main className="media">
        {header}
        {open && (
          <>
            <h2>{open.title}</h2>
            <p>
              {t('media.length', { n: minutes(open.duration_ms) })} ·{' '}
              {t('media.parts', { done: open.chunks_done, total: open.chunks_total })}
              {open.timing_label && <> · {open.timing_label}</>}
            </p>
            {busy && progress && progress.kind === 'transcribe' && (
              <p role="status">
                {t('media.progress', { done: progress.done, total: progress.total })}
                {progress.cost_line && <> · {progress.cost_line}</>}
              </p>
            )}
            {error && (
              <AiBanner error={error}>
                {open.chunks_done < open.chunks_total && (
                  <button type="button" disabled={busy} onClick={() => void transcribe(open.media_id, true, false)}>
                    {t('media.continue')}
                  </button>
                )}
              </AiBanner>
            )}
            {!error && open.chunks_done < open.chunks_total && (
              <button type="button" disabled={busy} onClick={() => void transcribe(open.media_id, true, false)}>
                {t('media.continue')}
              </button>
            )}
            {open.untranslated > 0 && (
              <div className="actions">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() =>
                    open.translate_all_message ? setConfirmAll(true) : void translateAll(open.media_id, false)
                  }
                >
                  {t('media.translate_all')}
                </button>
              </div>
            )}
            {confirmAll && open.translate_all_message && (
              <div role="alertdialog" aria-label={t('media.translate_all')} className="confirm">
                <p>{open.translate_all_message}</p>
                <button type="button" className="primary" onClick={() => void translateAll(open.media_id, true)}>
                  {t('media.translate_all')}
                </button>
                <button type="button" onClick={() => setConfirmAll(false)}>
                  {t('media.cancel')}
                </button>
              </div>
            )}
            {busy && progress && progress.kind === 'translate' && (
              <p role="status">
                {t('media.translating')} {progress.done}/{progress.total}
              </p>
            )}
            {message && <p role="status">{message}</p>}
            <h3>{t('media.sentences')}</h3>
            <ol className="transcript">
              {open.sentences.map((sentence) => (
                <li key={sentence.n}>
                  <p>{sentence.text}</p>
                  {sentence.translation && <p className="translation">{sentence.translation}</p>}
                  <div className="actions">
                    {!sentence.translation && (
                      <button type="button" disabled={busy} onClick={() => void translate(open.media_id, sentence.n)}>
                        {t('media.translate')}
                      </button>
                    )}
                    <button type="button" onClick={() => void play(open.media_id, sentence.n)}>
                      {t('media.play')}
                    </button>
                    <button
                      type="button"
                      disabled={busy || sentence.saved}
                      onClick={() => void save(open.media_id, sentence.n)}
                    >
                      {sentence.saved ? t('media.saved') : t('media.save')}
                    </button>
                  </div>
                </li>
              ))}
            </ol>
          </>
        )}
        {dialogs}
      </main>
    )
  }

  return (
    <main className="media">
      {header}
      <p>{t('media.intro')}</p>
      <div className="actions">
        <button type="button" disabled={busy} onClick={() => void choose()}>
          {t('media.choose')}
        </button>
      </div>
      {busy && !plan && <p role="status">{t('media.opening')}</p>}
      {error && <AiBanner error={error} />}
      {plan && (
        <section aria-label={plan.title} className="plan">
          <h2>{plan.title}</h2>
          <p>{plan.message ?? t('media.parts', { done: plan.chunks_done, total: plan.chunks_total })}</p>
          {busy && progress && (
            <p role="status">
              {t('media.progress', { done: progress.done, total: progress.total })}
              {progress.cost_line && <> · {progress.cost_line}</>}
            </p>
          )}
          <div className="actions">
            <button
              type="button"
              className="primary"
              disabled={busy}
              onClick={() => void transcribe(plan.media_id, true, false)}
            >
              {t('media.transcribe')}
            </button>
            {plan.can_use_local && (
              <button type="button" disabled={busy} onClick={() => void transcribe(plan.media_id, true, true)}>
                {t('media.use_local')}
              </button>
            )}
            <button type="button" disabled={busy} onClick={() => setPlan(null)}>
              {t('media.cancel')}
            </button>
          </div>
        </section>
      )}
      {!files && !error && <p>{t('media.loading')}</p>}
      {files && files.length === 0 && !plan && <p>{t('media.empty')}</p>}
      {files && files.length > 0 && (
        <ul className="media-files">
          {files.map((file) => (
            <li key={file.media_id}>
              <strong>{file.title}</strong> · {t('media.length', { n: minutes(file.duration_ms) })} ·{' '}
              {t('media.parts', { done: file.chunks_done, total: file.chunks_total })}{' '}
              <button type="button" onClick={() => void openFile(file.media_id)}>
                {t('media.open')}
              </button>
            </li>
          ))}
        </ul>
      )}
      {dialogs}
    </main>
  )
}
