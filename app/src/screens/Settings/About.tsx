import { useEffect, useState } from 'react'
import {
  aiOpenLink,
  appInfo,
  settingsGet,
  settingsSet,
  updateCheck,
  type AppInfo,
} from '../../api/commands'
import { t } from '../../strings'

/**
 * The version, where the data lives, the newer version when there is one, the units still awaiting
 * review by a native speaker, and the credits for the open data the course uses.
 */
export default function About() {
  const [info, setInfo] = useState<AppInfo | null>(null)
  const [checking, setChecking] = useState<boolean | null>(null)
  const [newer, setNewer] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    appInfo().then(
      (found) => {
        if (!cancelled && found) setInfo(found)
      },
      () => {},
    )
    settingsGet().then(
      (found) => {
        if (!cancelled && found) setChecking(found.update_check)
      },
      () => {},
    )
    // The command makes no request in a development build or with the switch off.
    updateCheck().then(
      (found) => {
        if (!cancelled && found?.available) setNewer(found.available)
      },
      () => {},
    )
    return () => {
      cancelled = true
    }
  }, [])

  const toggle = (on: boolean) => {
    setChecking(on)
    if (!on) setNewer(null)
    settingsSet({ update_check: on }).then(
      (saved) => {
        if (saved) setChecking(saved.update_check)
      },
      () => setChecking(!on),
    )
  }

  const unreviewed = info?.unreviewed ?? []

  return (
    <section className="about" aria-label={t('settings.about')}>
      {info && (
        <dl>
          <dt>{t('settings.version')}</dt>
          <dd>{info.version}</dd>
          <dt>{t('settings.data_dir')}</dt>
          <dd>
            <code>{info.data_dir}</code>
          </dd>
        </dl>
      )}
      {newer && (
        <p role="status">
          {t('settings.update_available', { version: newer })}{' '}
          <button type="button" onClick={() => void aiOpenLink('releases').catch(() => {})}>
            {t('settings.update_open')}
          </button>
        </p>
      )}
      {checking !== null && (
        <p>
          <label>
            <input
              type="checkbox"
              checked={checking}
              onChange={(event) => toggle(event.target.checked)}
            />{' '}
            {t('settings.update_check')}
          </label>
          <br />
          <small>{t('settings.update_hint')}</small>
        </p>
      )}
      {unreviewed.length > 0 && (
        <>
          <h2>{t('settings.unreviewed_title')}</h2>
          <p>{t('settings.unreviewed_hint')}</p>
          <ul aria-label={t('settings.unreviewed_title')}>
            {unreviewed.map((unit) => (
              <li key={unit}>
                <code>{unit}</code>
              </li>
            ))}
          </ul>
        </>
      )}
      <p>{t('settings.tatoeba')}</p>
      <p>{t('settings.wiktionary')}</p>
      <p>{t('settings.licence')}</p>
    </section>
  )
}
