import { useTranslation } from 'react-i18next';
import { useQuery } from '@tanstack/react-query';
import { AlertTriangle, CheckCircle2, Loader2 } from 'lucide-react';
import { parallelValidatePayrollRun } from '@/api/payroll';
import { formatMYR, getErrorMessage, translateServerMessage } from '@/lib/utils';
import { formatNumber } from '@/lib/format';
import { Modal } from '@/components/ui/Modal';
import { EmptyState } from '@/components/ui/EmptyState';

function DiffCell({ stored, preview }: { stored: number; preview: number }) {
  const diff = stored - preview;
  return (
    <div className="text-right tabular-nums whitespace-nowrap">
      <div className="text-gray-900 dark:text-slate-100">{formatMYR(stored)}</div>
      <div className="text-[11px] text-gray-500 dark:text-slate-400">
        {formatMYR(preview)}
        {diff !== 0 && (
          <span className="ml-1 text-amber-600 dark:text-amber-300 font-semibold">
            ({diff > 0 ? '+' : ''}
            {formatMYR(diff)})
          </span>
        )}
      </div>
    </div>
  );
}

export function ParallelValidateModal({
  runId,
  open,
  onClose,
}: {
  runId: string;
  open: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();

  const { data, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['parallelValidate', runId],
    queryFn: () => parallelValidatePayrollRun(runId),
    enabled: open && Boolean(runId),
  });

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t('payroll.parallelValidate.title')}
      maxWidth="max-w-5xl"
    >
      {isLoading ? (
        <div className="flex items-center justify-center py-12 text-sm text-gray-500 dark:text-slate-400 gap-2">
          <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          <span>{t('payroll.parallelValidate.running')}</span>
        </div>
      ) : isError ? (
        <EmptyState
          icon={AlertTriangle}
          title={t('payroll.parallelValidate.failed')}
          description={getErrorMessage(error, t('payroll.parallelValidate.failed'))}
          action={
            <button type="button" onClick={() => void refetch()} className="btn-primary">
              {t('common.retry')}
            </button>
          }
        />
      ) : data ? (
        <div className="space-y-4">
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            <div className="rounded-xl border border-gray-100 dark:border-slate-800 p-3">
              <span className="text-xs text-gray-500 dark:text-slate-400 block">
                {t('payroll.parallelValidate.matched')}
              </span>
              <span className="text-lg font-bold tabular-nums text-emerald-600 dark:text-emerald-400">
                {formatNumber(data.matched_employees)}
              </span>
            </div>
            <div className="rounded-xl border border-gray-100 dark:border-slate-800 p-3">
              <span className="text-xs text-gray-500 dark:text-slate-400 block">
                {t('payroll.parallelValidate.mismatched')}
              </span>
              <span
                className={`text-lg font-bold tabular-nums ${
                  data.mismatched_employees > 0
                    ? 'text-amber-600 dark:text-amber-400'
                    : 'text-gray-900 dark:text-slate-100'
                }`}
              >
                {formatNumber(data.mismatched_employees)}
              </span>
            </div>
            <div className="rounded-xl border border-gray-100 dark:border-slate-800 p-3">
              <span className="text-xs text-gray-500 dark:text-slate-400 block">
                {t('payroll.parallelValidate.netVariance')}
              </span>
              <span className="text-lg font-bold tabular-nums text-gray-900 dark:text-slate-100">
                {formatMYR(data.total_net_diff_sen)}
              </span>
            </div>
            <div className="rounded-xl border border-gray-100 dark:border-slate-800 p-3">
              <span className="text-xs text-gray-500 dark:text-slate-400 block">
                {t('payroll.parallelValidate.pcbVariance')}
              </span>
              <span className="text-lg font-bold tabular-nums text-gray-900 dark:text-slate-100">
                {formatMYR(data.total_pcb_diff_sen)}
              </span>
            </div>
          </div>

          {!data.can_compare && (
            <div
              className="rounded-xl border border-amber-200 dark:border-amber-800 bg-amber-50 dark:bg-amber-950/30 p-3 text-xs text-amber-800 dark:text-amber-200"
              role="alert"
            >
              {t('payroll.parallelValidate.cannotCompare')}
            </div>
          )}

          {data.blocking.length > 0 && (
            <div className="rounded-xl border border-red-200 dark:border-red-900/40 bg-red-50 dark:bg-red-950/30 p-3 space-y-1">
              <h3 className="text-xs font-bold uppercase text-red-700 dark:text-red-300">
                {t('payroll.preview.blockingTitle')}
              </h3>
              {data.blocking.map((d, i) => (
                <p key={i} className="text-xs text-red-700 dark:text-red-300">
                  {translateServerMessage(d.message)}
                </p>
              ))}
            </div>
          )}

          {data.warnings.length > 0 && (
            <div className="rounded-xl border border-amber-200 dark:border-amber-900/40 bg-amber-50 dark:bg-amber-950/30 p-3 space-y-1">
              <h3 className="text-xs font-bold uppercase text-amber-800 dark:text-amber-200">
                {t('payroll.preview.warningsTitle')}
              </h3>
              {data.warnings.map((d, i) => (
                <p key={i} className="text-xs text-amber-800 dark:text-amber-200">
                  {translateServerMessage(d.message)}
                </p>
              ))}
            </div>
          )}

          {data.diffs.length === 0 ? (
            <div className="flex items-center gap-2 text-sm text-emerald-700 dark:text-emerald-300 py-4">
              <CheckCircle2 className="w-4 h-4" aria-hidden="true" />
              <span>{t('payroll.parallelValidate.noRows')}</span>
            </div>
          ) : (
            <div className="overflow-x-auto rounded-xl border border-gray-100 dark:border-slate-800">
              <table className="w-full text-xs">
                <thead className="bg-gray-50 dark:bg-slate-800/70 text-gray-500 dark:text-slate-400 uppercase">
                  <tr>
                    <th className="text-left px-3 py-2.5">{t('common.employee')}</th>
                    <th className="text-right px-3 py-2.5">{t('payroll.cols.gross')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.epfEe')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.socsoEe')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.eis')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.lindung24h')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.pcb')}</th>
                    <th className="text-right px-3 py-2.5">{t('reports.cols.cp38')}</th>
                    <th className="text-right px-3 py-2.5">{t('payroll.cols.net')}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                  {data.diffs.map((row) => (
                    <tr
                      key={row.employee_id}
                      className={row.max_abs_diff_sen > 0 ? 'bg-amber-50/40 dark:bg-amber-950/15' : undefined}
                    >
                      <td className="px-3 py-2.5">
                        <div className="font-semibold text-gray-900 dark:text-slate-100">
                          {row.employee_name}
                        </div>
                        <div className="text-[11px] text-gray-500 dark:text-slate-400">
                          {row.employee_number}
                        </div>
                        {row.note && (
                          <div className="text-[11px] text-amber-700 dark:text-amber-300 mt-0.5">
                            {row.note}
                          </div>
                        )}
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_gross} preview={row.preview_gross} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_epf_employee} preview={row.preview_epf_employee} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_socso_employee} preview={row.preview_socso_employee} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_eis_employee} preview={row.preview_eis_employee} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell
                          stored={row.stored_lindung_24h_employee}
                          preview={row.preview_lindung_24h_employee}
                        />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_pcb} preview={row.preview_pcb} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_cp38} preview={row.preview_cp38} />
                      </td>
                      <td className="px-3 py-2.5">
                        <DiffCell stored={row.stored_net} preview={row.preview_net} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      ) : null}
    </Modal>
  );
}
