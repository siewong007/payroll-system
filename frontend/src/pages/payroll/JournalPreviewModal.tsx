import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, Loader2 } from 'lucide-react';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatMYR, translateServerMessage } from '@/lib/utils';
import { formatPeriod } from '@/lib/format';
import { Modal } from '@/components/ui/Modal';
import type { GlExportFormat, JournalPreview } from '@/types';

export function JournalPreviewModal({
  journal,
  onClose,
  onExportGl,
  exportingGl = false,
}: {
  journal: JournalPreview | null;
  onClose: () => void;
  onExportGl?: (format: GlExportFormat) => Promise<void> | void;
  exportingGl?: boolean;
}) {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const [glFormat, setGlFormat] = useState<GlExportFormat>('csv');
  return (
      <Modal
        open={journal !== null}
        onClose={() => {
          if (!exportingGl) onClose();
        }}
        title={t('payroll.detail.journalTitle', {
          period: journal ? formatPeriod(journal.period_year, journal.period_month) : '',
        })}
        maxWidth="max-w-3xl"
        footer={
          journal ? (
            <div className="flex flex-col-reverse sm:flex-row sm:items-center sm:justify-between gap-2">
              <button
                type="button"
                disabled={exportingGl}
                onClick={onClose}
                className="btn-secondary w-full sm:w-auto disabled:opacity-50"
              >
                {t('common.close')}
              </button>
              {onExportGl && (
                <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2">
                  <select
                    value={glFormat}
                    onChange={(e) => setGlFormat(e.target.value as GlExportFormat)}
                    aria-label={t('payroll.detail.glFormatLabel')}
                    className="form-input sm:!w-auto"
                  >
                    <option value="csv">{t('payroll.detail.glFormats.csv')}</option>
                    <option value="autocount">{t('payroll.detail.glFormats.autocount')}</option>
                    <option value="sql_accounting">{t('payroll.detail.glFormats.sql_accounting')}</option>
                    <option value="xero">{t('payroll.detail.glFormats.xero')}</option>
                  </select>
                  <button
                    type="button"
                    disabled={exportingGl}
                    onClick={() => void onExportGl(glFormat)}
                    className="btn-primary w-full sm:w-auto disabled:opacity-50"
                  >
                    {exportingGl ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Download className="w-4 h-4" aria-hidden="true" />
                    )}
                    {exportingGl ? t('common.downloading') : t('payroll.detail.exportGl')}
                  </button>
                </div>
              )}
            </div>
          ) : undefined
        }
      >
        {journal && (
          <div>
            {!journal.balanced && (
              <div
                className="mb-4 rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
                role="alert"
              >
                {t('payroll.detail.journalUnbalanced', {
                  debits: formatMYR(journal.total_debits),
                  credits: formatMYR(journal.total_credits),
                })}
              </div>
            )}
            {isDesktop ? (
              <div className="overflow-x-auto surface-panel">
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>{t('payroll.detail.journalCols.account')}</th>
                      <th>{t('payroll.detail.journalCols.department')}</th>
                      <th className="text-right">{t('payroll.detail.journalCols.debit')}</th>
                      <th className="text-right">{t('payroll.detail.journalCols.credit')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {journal.lines.map((line, i) => (
                      <tr key={i}>
                        <td>
                          <span className="font-medium text-[var(--foreground)]">{line.account_code}</span>{' '}
                          <span className="text-[var(--muted-foreground)]">{line.account_name}</span>
                          {line.memo && <div className="text-xs text-[var(--muted-foreground)]">{line.memo}</div>}
                        </td>
                        <td className="text-[var(--muted-foreground)]">{line.department ?? '—'}</td>
                        <td className="text-right tabular-nums whitespace-nowrap">
                          {line.side === 'debit' ? formatMYR(line.amount) : ''}
                        </td>
                        <td className="text-right tabular-nums whitespace-nowrap">
                          {line.side === 'credit' ? formatMYR(line.amount) : ''}
                        </td>
                      </tr>
                    ))}
                    <tr className="border-t-2 border-[var(--border)] font-semibold bg-[var(--surface-subtle)]/50">
                      <td colSpan={2}>{t('payroll.detail.journalTotals')}</td>
                      <td className="text-right tabular-nums whitespace-nowrap">{formatMYR(journal.total_debits)}</td>
                      <td className="text-right tabular-nums whitespace-nowrap">{formatMYR(journal.total_credits)}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            ) : (
              <div className="space-y-3">
                <div className="surface-panel divide-y divide-[var(--border)]">
                  {journal.lines.map((line, i) => (
                    <div key={i} className="p-3 space-y-1">
                      <div className="flex items-start justify-between gap-2 text-sm">
                        <div className="min-w-0">
                          <span className="font-medium text-[var(--foreground)]">{line.account_code}</span>{' '}
                          <span className="text-[var(--foreground)]/90 break-words">{line.account_name}</span>
                        </div>
                        <span className="shrink-0 font-semibold tabular-nums text-[var(--foreground)]">
                          {formatMYR(line.amount)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2 text-xs text-[var(--muted-foreground)]">
                        <span className="truncate">{line.department ?? '—'}</span>
                        <span className="uppercase font-medium shrink-0">
                          {line.side === 'debit' ? t('payroll.detail.journalCols.debit') : t('payroll.detail.journalCols.credit')}
                        </span>
                      </div>
                      {line.memo && <p className="text-xs text-[var(--muted-foreground)] break-words">{line.memo}</p>}
                    </div>
                  ))}
                </div>
                <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)] p-3 flex items-center justify-between gap-3 text-xs font-semibold tabular-nums">
                  <span className="text-[var(--foreground)]">{t('payroll.detail.journalTotals')}</span>
                  <div className="text-right space-y-0.5 text-[var(--foreground)]">
                    <div>{t('payroll.detail.journalCols.debit')}: {formatMYR(journal.total_debits)}</div>
                    <div>{t('payroll.detail.journalCols.credit')}: {formatMYR(journal.total_credits)}</div>
                  </div>
                </div>
              </div>
            )}
            {journal.notes.length > 0 && (
              <ul className="mt-4 list-disc pl-5 text-xs text-[var(--muted-foreground)] space-y-1">
                {journal.notes.map((note, i) => (
                  <li key={i}>{translateServerMessage(note)}</li>
                ))}
              </ul>
            )}
          </div>
        )}
      </Modal>
  );
}
