import { Loader2, RefreshCw, X } from 'lucide-react';
import { useInRouterContext, useLocation } from 'react-router';
import { useTranslation } from 'react-i18next';
import { usePwa } from '@/context/PwaContext';

function AppUpdatePromptContent({ pathname }: { pathname: string }) {
  const { t } = useTranslation();
  const {
    appVersion,
    updateAvailable,
    updateLatestVersion,
    updateDismissed,
    updateApplying,
    applyUpdate,
    dismissUpdatePrompt,
  } = usePwa();

  if (pathname.startsWith('/kiosk') || !updateAvailable || updateDismissed) {
    return null;
  }

  const hasDistinctSemver =
    Boolean(updateLatestVersion) && updateLatestVersion !== appVersion;

  return (
    <div
      role="status"
      aria-live="polite"
      aria-label={t('pwa.update.regionLabel')}
      className="no-print animate-slide-up-sm sm:animate-drop-in fixed inset-x-4 bottom-[calc(4.75rem+env(safe-area-inset-bottom))] z-[75] sm:inset-x-auto sm:right-4 sm:bottom-4 sm:w-full sm:max-w-sm rounded-xl border border-[var(--border)] bg-[var(--card)] p-3.5 shadow-lg"
    >
      <div className="flex items-start gap-3">
        <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-soft)] text-[var(--accent-1)]">
          <RefreshCw
            className={`h-4 w-4 ${updateApplying ? 'animate-spin' : ''}`}
            aria-hidden="true"
          />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2 flex-wrap">
            <p className="text-[13px] font-semibold text-[var(--foreground)]">
              {t('pwa.update.title')}
            </p>
            {hasDistinctSemver && updateLatestVersion && (
              <span className="inline-flex items-center rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent-1)] tabular-nums">
                {`v${updateLatestVersion}`}
              </span>
            )}
          </div>
          <p className="mt-0.5 text-xs text-[var(--muted-foreground)]">
            {hasDistinctSemver && updateLatestVersion
              ? t('pwa.update.newVersionBody', { version: updateLatestVersion })
              : t('pwa.update.newBuildBody')}
          </p>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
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
                t('pwa.update.updateNow')
              )}
            </button>
            <button
              type="button"
              onClick={dismissUpdatePrompt}
              disabled={updateApplying}
              className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 !px-3 text-xs"
            >
              {t('pwa.update.later')}
            </button>
          </div>
        </div>
        <button
          type="button"
          onClick={dismissUpdatePrompt}
          disabled={updateApplying}
          aria-label={t('pwa.update.dismiss')}
          className="min-h-11 min-w-11 sm:min-h-7 sm:min-w-7 -mr-1.5 -mt-1 inline-flex items-center justify-center rounded-md text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-colors shrink-0"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

function AppUpdatePromptRouterAware() {
  const { pathname } = useLocation();
  return <AppUpdatePromptContent pathname={pathname} />;
}

export function AppUpdatePrompt() {
  const inRouter = useInRouterContext();
  if (inRouter) {
    return <AppUpdatePromptRouterAware />;
  }
  const pathname = typeof window !== 'undefined' ? window.location.pathname : '';
  return <AppUpdatePromptContent pathname={pathname} />;
}
