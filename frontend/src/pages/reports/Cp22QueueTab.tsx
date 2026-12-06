import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, Download, FileCheck2, Loader2 } from 'lucide-react';
import { downloadCp22Form, downloadCp22aForm } from '@/api/reports';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { Cp22QueueItem } from '@/types';

export function Cp22QueueTab({
  data,
  isLoading,
  isError,
  error,
  onRetry,
  year,
}: {
  data: Cp22QueueItem[] | undefined;
  isLoading: boolean;
  isError?: boolean;
  error?: unknown;
  onRetry?: () => void;
  year: number;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const [downloadingKey, setDownloadingKey] = useState<string | null>(null);

  const handleDownload = async (item: Cp22QueueItem) => {
    const key = `${item.form_type}:${item.employee_id}`;
    setDownloadingKey(key);
    try {
      if (item.form_type === 'CP22A') {
        await downloadCp22aForm(item.employee_id, year);
      } else {
        await downloadCp22Form(item.employee_id);
      }
      toast.success(t('reports.cp22Queue.downloaded', { form: item.form_type }));
    } catch (err) {
      toast.error(getErrorMessage(err, t('reports.downloadFailed')));
    } finally {
      setDownloadingKey(null);
    }
  };

  if (isLoading) {
    return (
      <div role="status" aria-busy="true" aria-label={t('common.loading')} className="space-y-3">
        {[0, 1, 2].map((i) => (
          <Skeleton key={i} className="h-20 w-full rounded-xl" />
        ))}
      </div>
    );
  }

  if (isError) {
    return (
      <div className="card">
        <EmptyState
          icon={AlertTriangle}
          title={t('reports.loadFailed')}
          description={getErrorMessage(error, t('reports.loadFailed'))}
          action={
            onRetry ? (
              <button type="button" onClick={onRetry} className="btn-primary">
                {t('common.retry')}
              </button>
            ) : undefined
          }
        />
      </div>
    );
  }

  const rows = data ?? [];

  if (rows.length === 0) {
    return (
      <div className="card">
        <EmptyState
          icon={FileCheck2}
          title={t('reports.cp22Queue.emptyTitle', { year })}
          description={t('reports.cp22Queue.emptyDescription')}
        />
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
        <div>
          <h2 className="font-semibold text-gray-900 dark:text-slate-100">
            {t('reports.cp22Queue.title', { year })}
          </h2>
          <p className="text-xs text-gray-500 dark:text-slate-400">
            {t('reports.cp22Queue.subtitle')}
          </p>
        </div>
      </div>

      <div className="card overflow-hidden !p-0">
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="bg-[var(--surface-subtle)] border-b border-[var(--border)]">
              <tr className="text-left text-xs font-medium text-[var(--muted-foreground)] uppercase">
                <th className="px-4 py-3 whitespace-nowrap">{t('common.employee')}</th>
                <th className="px-4 py-3 whitespace-nowrap">{t('reports.cp22Queue.formType')}</th>
                <th className="px-4 py-3 whitespace-nowrap">{t('reports.cp22Queue.eventDate')}</th>
                <th className="px-4 py-3 whitespace-nowrap">{t('reports.cp22Queue.deadline')}</th>
                <th className="px-4 py-3 whitespace-nowrap">{t('common.status')}</th>
                <th className="px-4 py-3 text-right whitespace-nowrap">{t('common.actions')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
              {rows.map((item) => {
                const key = `${item.form_type}:${item.employee_id}`;
                return (
                  <tr key={key} className="hover:bg-gray-50 dark:hover:bg-slate-800/50">
                    <td className="px-4 py-3">
                      <div className="font-medium text-gray-900 dark:text-slate-100">
                        {item.full_name}
                      </div>
                      <div className="text-xs text-gray-500 dark:text-slate-400">
                        {[item.employee_number, item.department].filter(Boolean).join(' · ')}
                      </div>
                    </td>
                    <td className="px-4 py-3 whitespace-nowrap">
                      <span
                        className={`inline-flex rounded-full px-2 py-0.5 text-xs font-semibold ${
                          item.form_type === 'CP22A'
                            ? 'bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300'
                            : 'bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300'
                        }`}
                      >
                        {item.form_type}
                      </span>
                    </td>
                    <td className="px-4 py-3 tabular-nums whitespace-nowrap text-gray-700 dark:text-slate-300">
                      {formatDate(item.event_date)}
                    </td>
                    <td className="px-4 py-3 tabular-nums whitespace-nowrap text-gray-700 dark:text-slate-300">
                      {formatDate(item.filing_deadline)}
                    </td>
                    <td className="px-4 py-3 whitespace-nowrap">
                      <span
                        className={`inline-flex rounded-full px-2 py-0.5 text-xs font-medium ${
                          item.overdue
                            ? 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300'
                            : 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                        }`}
                      >
                        {item.overdue
                          ? t('reports.cp22Queue.overdueDays', { days: Math.abs(item.days_remaining) })
                          : t('reports.cp22Queue.dueInDays', { days: item.days_remaining })}
                      </span>
                    </td>
                    <td className="px-4 py-3 text-right whitespace-nowrap">
                      <button
                        type="button"
                        disabled={downloadingKey !== null}
                        onClick={() => void handleDownload(item)}
                        className="btn-secondary min-h-9 !py-1 !px-2.5 !text-xs disabled:opacity-50"
                      >
                        {downloadingKey === key ? (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                        ) : (
                          <Download className="w-3.5 h-3.5" aria-hidden="true" />
                        )}
                        {t('common.download')}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
