import { CheckCircle2, Download, Loader2, RefreshCw, Smartphone } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { usePwa } from '@/context/PwaContext';
import { formatShortRevision } from '@/lib/appVersion';

export function AppInstallCard() {
  const { t } = useTranslation();
  const {
    platform,
    isIos,
    isStandalone,
    canPromptInstall,
    triggerInstall,
    appVersion,
    appRevision,
    updateAvailable,
    updateLatestVersion,
    updateChecking,
    updateApplying,
    checkForUpdate,
    applyUpdate,
  } = usePwa();

  const hintKey = isIos
    ? 'pwa.installCard.iosDesc'
    : platform === 'android'
      ? 'pwa.installCard.androidDesc'
      : 'pwa.installCard.desktopDesc';

  const shortRevision = formatShortRevision(appRevision);
  const hasDistinctSemver =
    Boolean(updateLatestVersion) && updateLatestVersion !== appVersion;

  return (
    <section className="card @container">
      <div className="flex flex-col @lg:flex-row @lg:items-center justify-between gap-4">
        <div className="flex items-start gap-3.5 min-w-0">
          <img
            src="/icons/icon-192.png"
            alt=""
            width={36}
            height={36}
            className="w-9 h-9 rounded-lg border border-[var(--border)] shrink-0"
          />
          <div className="min-w-0 space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="section-title">{t('pwa.installCard.title')}</h2>
              {isStandalone && (
                <span className="badge badge-approved gap-1">
                  <CheckCircle2 className="h-3 w-3" aria-hidden="true" />
                  {t('pwa.installCard.installedBadge')}
                </span>
              )}
            </div>
            <p className="text-[13px] text-[var(--muted-foreground)]">
              {isStandalone
                ? t('pwa.installCard.installedDesc')
                : t(hintKey)}
            </p>
          </div>
        </div>

        {!isStandalone && (
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => void triggerInstall()}
              className="btn-primary w-full @lg:w-auto"
            >
              {canPromptInstall ? (
                <Download className="h-4 w-4 shrink-0" aria-hidden="true" />
              ) : (
                <Smartphone className="h-4 w-4 shrink-0" aria-hidden="true" />
              )}
              {canPromptInstall
                ? t('pwa.actions.installApp')
                : t('pwa.actions.addToHomeScreen')}
            </button>
          </div>
        )}
      </div>

      <div className="mt-3.5 pt-3 border-t border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
        <p
          title={shortRevision !== 'dev' ? shortRevision : undefined}
          className="text-xs text-[var(--muted-foreground)] tabular-nums"
        >
          {t('pwa.update.currentVersion', { version: appVersion })}
        </p>

        {updateAvailable ? (
          <button
            type="button"
            onClick={() => void applyUpdate()}
            disabled={updateApplying}
            className="btn-primary min-h-11 sm:min-h-8 sm:!py-1 !px-3 text-xs inline-flex items-center gap-1.5"
          >
            {updateApplying ? (
              <>
                <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                {t('pwa.update.updating')}
              </>
            ) : (
              <>
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                {hasDistinctSemver && updateLatestVersion
                  ? t('pwa.update.updateToVersion', { version: updateLatestVersion })
                  : t('pwa.update.updateNow')}
              </>
            )}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => void checkForUpdate({ manual: true })}
            disabled={updateChecking}
            className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 !px-3 text-xs inline-flex items-center gap-1.5"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${updateChecking ? 'animate-spin' : ''}`}
              aria-hidden="true"
            />
            {updateChecking ? t('pwa.update.checking') : t('pwa.update.checkForUpdates')}
          </button>
        )}
      </div>
    </section>
  );
}
