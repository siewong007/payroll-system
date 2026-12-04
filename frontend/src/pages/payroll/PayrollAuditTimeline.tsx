import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, Clock } from 'lucide-react';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { getPayrollRunAuditLogs } from '@/api/payroll';
import { getErrorMessage } from '@/lib/utils';
import { formatDateTime, formatNumber } from '@/lib/format';
import { Skeleton } from '@/components/ui/Skeleton';
import type { TFunction } from 'i18next';
import i18n from '@/i18n';

export function PayrollAuditTimeline({
  logs,
  isLoading,
  isError,
  error,
  onRetry,
}: {
  logs: Awaited<ReturnType<typeof getPayrollRunAuditLogs>>;
  isLoading: boolean;
  isError: boolean;
  error: unknown;
  onRetry: () => void;
}) {
  const { t } = useTranslation();
  const isSmUp = useMediaQuery('(min-width: 640px)', true);
  const [showAllLogs, setShowAllLogs] = useState(false);
  const visibleLogs = showAllLogs ? logs : logs.slice(0, 6);

  return (
    <details open={isSmUp} className="card !p-4 mb-6 group">
      <summary className="min-h-11 sm:min-h-0 flex flex-wrap items-center justify-between gap-2 cursor-pointer list-none [&::-webkit-details-marker]:hidden">
        <div className="flex flex-wrap items-center gap-2 min-w-0">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('payroll.detail.auditTitle')}</h2>
          {!isLoading && !isError && (
            <span className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">
              {t('payroll.detail.auditRecords', { count: logs.length })}
            </span>
          )}
        </div>
        <ChevronDown className="w-4 h-4 shrink-0 text-[var(--muted-foreground)] transition-transform group-open:rotate-180 sm:hidden" aria-hidden="true" />
      </summary>
      <div className="mt-3">
        {!isLoading && !isError && logs.length > 6 && (
          <div className="mb-3 flex justify-end">
            <button
              type="button"
              onClick={() => setShowAllLogs((prev) => !prev)}
              className="no-print text-xs font-medium text-[var(--accent-1)] hover:underline min-h-11 sm:min-h-9 px-1 rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              {showAllLogs ? t('payroll.detail.showFewerLogs') : t('payroll.detail.showAllLogs', { count: formatNumber(logs.length) })}
            </button>
          </div>
        )}
      {isLoading ? (
        <div role="status" aria-busy="true" aria-label={t('common.loading')} className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-20 w-full rounded-xl" />
          ))}
        </div>
      ) : isError ? (
        <div
          role="alert"
          className="rounded-xl border border-amber-200 dark:border-amber-900/50 bg-amber-50 dark:bg-amber-950/30 px-4 py-3 text-sm text-amber-800 dark:text-amber-200 flex flex-wrap items-center justify-between gap-2"
        >
          <span>{getErrorMessage(error, t('payroll.detail.loadFailed'))}</span>
          <button
            type="button"
            onClick={onRetry}
            className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 text-xs shrink-0"
          >
            {t('common.retry')}
          </button>
        </div>
      ) : visibleLogs.length === 0 ? (
        <p className="text-sm text-gray-500 dark:text-slate-400">{t('payroll.detail.auditEmpty')}</p>
      ) : (
        <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
          {visibleLogs.map((log) => (
            <div key={log.id} className="rounded-xl border border-gray-100 dark:border-slate-800 px-3 py-2.5 bg-gray-50/40 dark:bg-slate-950/40">
              <div className="mb-1 flex items-center justify-between gap-2">
                <span className={`inline-flex rounded-full px-2 py-0.5 text-xs font-medium ${getAuditActionClass(log.action)}`}>
                  {formatAuditAction(log.action, t)}
                </span>
                <span className="inline-flex items-center gap-1 text-xs text-gray-500 dark:text-slate-400">
                  <Clock className="h-3 w-3" aria-hidden="true" />
                  {formatDateTime(log.created_at)}
                </span>
              </div>
              <p className="text-sm text-gray-700 dark:text-slate-200 break-words">{log.description || t('payroll.detail.auditEventFallback')}</p>
              <p className="mt-0.5 truncate text-xs text-gray-500 dark:text-slate-400">{log.user_full_name || log.user_email || t('payroll.detail.system')}</p>
            </div>
          ))}
        </div>
      )}
      </div>
    </details>
  );
}

function getAuditActionClass(action: string) {
  const classes: Record<string, string> = {
    process: 'bg-[var(--surface-subtle)] text-[var(--foreground)] border border-[var(--border)]',
    approve: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300',
    self_approval_override: 'bg-amber-50 text-amber-800 dark:bg-amber-950/50 dark:text-amber-300',
    submit_approval: 'bg-blue-50 text-blue-700 dark:bg-blue-950/50 dark:text-blue-300',
    return: 'bg-amber-50 text-amber-700 dark:bg-amber-950/50 dark:text-amber-300',
    return_changes: 'bg-amber-50 text-amber-700 dark:bg-amber-950/50 dark:text-amber-300',
    lock: 'bg-gray-900 text-white dark:bg-slate-700 dark:text-slate-100',
    update: 'bg-blue-50 text-blue-700 dark:bg-blue-950/50 dark:text-blue-300',
    cancel: 'bg-red-50 text-red-700 dark:bg-red-950/50 dark:text-red-300',
    reverse: 'bg-red-50 text-red-700 dark:bg-red-950/50 dark:text-red-300',
    delete: 'bg-red-50 text-red-700 dark:bg-red-950/50 dark:text-red-300',
  };
  return classes[action] ?? 'bg-gray-100 text-gray-700 dark:bg-slate-800 dark:text-slate-300';
}

function formatAuditAction(action: string, t: TFunction) {
  const key = `payroll.detail.auditActions.${action}`;
  return i18n.exists(key) ? t(key) : action.replace(/_/g, ' ').replace(/^\w/, (char) => char.toUpperCase());
}
