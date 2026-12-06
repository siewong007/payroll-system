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
        onClose={onClose}
        title={t('payroll.detail.journalTitle', {
          period: journal ? formatPeriod(journal.period_year, journal.period_month) : '',
        })}
        maxWidth="max-w-3xl"
        footer={
          journal && onExportGl ? (
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <select
                  value={glFormat}
                  onChange={(e) => setGlFormat(e.target.value as GlExportFormat)}
                  aria-label={t('payroll.detail.glFormatLabel')}
                  className="form-input !w-auto min-h-10 text-sm"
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
                  className="btn-primary min-h-10 disabled:opacity-50"
                >
                  {exportingGl ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Download className="w-4 h-4" aria-hidden="true" />
                  )}
                  {exportingGl ? t('common.downloading') : t('payroll.detail.exportGl')}
                </button>
              </div>
              <button type="button" onClick={onClose} className="btn-secondary min-h-10">
                {t('common.close')}
              </button>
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
              <div className="overflow-x-auto">
                <table className="w-full text-sm text-gray-900 dark:text-slate-100">
                  <thead>
                    <tr className="text-left text-xs text-gray-500 dark:text-slate-400 border-b border-gray-100 dark:border-slate-800">
                      <th className="py-2 pr-4 font-medium whitespace-nowrap">{t('payroll.detail.journalCols.account')}</th>
                      <th className="py-2 pr-4 font-medium whitespace-nowrap">{t('payroll.detail.journalCols.department')}</th>
                      <th className="py-2 font-medium text-right whitespace-nowrap">{t('payroll.detail.journalCols.debit')}</th>
                      <th className="py-2 pl-4 font-medium text-right whitespace-nowrap">{t('payroll.detail.journalCols.credit')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {journal.lines.map((line, i) => (
                      <tr key={i} className="border-b border-gray-50 dark:border-slate-800/60 last:border-0">
                        <td className="py-2 pr-4">
                          <span className="font-medium">{line.account_code}</span>{' '}
                          <span className="text-gray-600 dark:text-slate-300">{line.account_name}</span>
                          {line.memo && <div className="text-xs text-gray-500 dark:text-slate-400">{line.memo}</div>}
                        </td>
                        <td className="py-2 pr-4 text-gray-600 dark:text-slate-400">{line.department ?? '—'}</td>
                        <td className="py-2 text-right tabular-nums whitespace-nowrap">
                          {line.side === 'debit' ? formatMYR(line.amount) : ''}
                        </td>
                        <td className="py-2 pl-4 text-right tabular-nums whitespace-nowrap">
                          {line.side === 'credit' ? formatMYR(line.amount) : ''}
                        </td>
                      </tr>
                    ))}
                    <tr className="border-t border-gray-200 dark:border-slate-700 font-semibold">
                      <td className="py-2 pr-4" colSpan={2}>{t('payroll.detail.journalTotals')}</td>
                      <td className="py-2 text-right tabular-nums whitespace-nowrap">{formatMYR(journal.total_debits)}</td>
                      <td className="py-2 pl-4 text-right tabular-nums whitespace-nowrap">{formatMYR(journal.total_credits)}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            ) : (
              <div className="space-y-3">
                <div className="divide-y divide-gray-100 dark:divide-slate-800 rounded-xl border border-gray-200 dark:border-slate-800">
                  {journal.lines.map((line, i) => (
                    <div key={i} className="p-3 space-y-1">
                      <div className="flex items-start justify-between gap-2 text-sm">
                        <div className="min-w-0">
                          <span className="font-medium text-gray-900 dark:text-slate-100">{line.account_code}</span>{' '}
                          <span className="text-gray-700 dark:text-slate-200 break-words">{line.account_name}</span>
                        </div>
                        <span className="shrink-0 font-semibold tabular-nums text-gray-900 dark:text-slate-100">
                          {formatMYR(line.amount)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2 text-xs text-gray-500 dark:text-slate-400">
                        <span className="truncate">{line.department ?? '—'}</span>
                        <span className="uppercase font-medium shrink-0">
                          {line.side === 'debit' ? t('payroll.detail.journalCols.debit') : t('payroll.detail.journalCols.credit')}
                        </span>
                      </div>
                      {line.memo && <p className="text-xs text-gray-500 dark:text-slate-400 break-words">{line.memo}</p>}
                    </div>
                  ))}
                </div>
                <div className="rounded-xl border border-gray-200 dark:border-slate-800 bg-[var(--surface-subtle)] p-3 flex items-center justify-between gap-3 text-xs font-semibold tabular-nums">
                  <span className="text-gray-900 dark:text-slate-100">{t('payroll.detail.journalTotals')}</span>
                  <div className="text-right space-y-0.5">
                    <div>{t('payroll.detail.journalCols.debit')}: {formatMYR(journal.total_debits)}</div>
                    <div>{t('payroll.detail.journalCols.credit')}: {formatMYR(journal.total_credits)}</div>
                  </div>
                </div>
              </div>
            )}
            <ul className="mt-4 list-disc pl-5 text-xs text-gray-500 dark:text-slate-400 space-y-1">
              {journal.notes.map((note, i) => (
                <li key={i}>{translateServerMessage(note)}</li>
              ))}
            </ul>
          </div>
        )}
      </Modal>
  );
}
