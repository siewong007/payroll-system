import { useTranslation } from 'react-i18next';
import { useQuery } from '@tanstack/react-query';
import { AlertTriangle, CheckCircle2, Info, TrendingDown, TrendingUp } from 'lucide-react';
import { getPayrollRunVariance } from '@/api/payroll';
import { formatMYR, getErrorMessage } from '@/lib/utils';
import { formatNumber, formatPeriod } from '@/lib/format';
import { Modal } from '@/components/ui/Modal';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';

function formatSignedMYR(sen: number): string {
  if (sen > 0) return `+${formatMYR(sen)}`;
  if (sen < 0) return `-${formatMYR(Math.abs(sen))}`;
  return formatMYR(0);
}

function formatBps(bps: number | null | undefined): string {
  if (bps === null || bps === undefined) return '—';
  const pct = (bps / 100).toFixed(2);
  return `${bps > 0 ? '+' : ''}${pct}%`;
}

export function PayrollVarianceModal({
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
    queryKey: ['payrollRunVariance', runId],
    queryFn: () => getPayrollRunVariance(runId),
    enabled: open && Boolean(runId),
  });

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t('payroll.intelligence.varianceTitle')}
      maxWidth="max-w-5xl"
      footer={
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.close')}
          </button>
        </div>
      }
    >
      {isLoading ? (
        <div className="space-y-3 py-4">
          <p className="text-sm text-[var(--muted-foreground)]">
            {t('payroll.intelligence.varianceLoading')}
          </p>
          <Skeleton className="h-24 w-full" />
          <Skeleton className="h-48 w-full" />
        </div>
      ) : isError ? (
        <div className="py-4">
          <EmptyState
            icon={AlertTriangle}
            title={t('payroll.intelligence.varianceFailed')}
            description={getErrorMessage(error, t('payroll.intelligence.varianceFailed'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : !data ? null : (
        <div className="space-y-5">
          {data.baseline_run ? (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] px-3.5 py-2.5 text-sm">
              <span className="font-medium text-[var(--foreground)]">
                {t('payroll.intelligence.comparingAgainst', {
                  period: formatPeriod(
                    data.baseline_run.period_year,
                    data.baseline_run.period_month,
                  ),
                  runType: t(`payroll.runTypes.${data.baseline_run.run_type}`, {
                    defaultValue: data.baseline_run.run_type,
                  }),
                  seq: data.baseline_run.run_sequence,
                })}
              </span>
              {data.headcount_bridge.reconciles_gross && data.headcount_bridge.reconciles_net && (
                <span className="inline-flex items-center gap-1.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                  <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('payroll.intelligence.reconciled')}
                </span>
              )}
            </div>
          ) : (
            <div className="flex items-start gap-2.5 rounded-lg border border-blue-200 bg-blue-50 px-3.5 py-2.5 text-sm text-blue-900 dark:border-blue-500/30 dark:bg-blue-500/10 dark:text-blue-100">
              <Info className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
              <span>{t('payroll.intelligence.noBaseline')}</span>
            </div>
          )}

          {/* Top KPI Deltas */}
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
              <div className="text-xs text-[var(--muted-foreground)]">
                {t('payroll.intelligence.grossDelta')}
              </div>
              <div className="mt-1 text-base font-bold tabular-nums text-[var(--foreground)]">
                {formatSignedMYR(data.totals_delta.gross_delta_sen)}
              </div>
              <div className="text-[11px] tabular-nums text-[var(--muted-foreground)]">
                {formatBps(data.totals_delta.gross_delta_bps)}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
              <div className="text-xs text-[var(--muted-foreground)]">
                {t('payroll.intelligence.netDelta')}
              </div>
              <div className="mt-1 text-base font-bold tabular-nums text-[var(--foreground)]">
                {formatSignedMYR(data.totals_delta.net_delta_sen)}
              </div>
              <div className="text-[11px] tabular-nums text-[var(--muted-foreground)]">
                {formatBps(data.totals_delta.net_delta_bps)}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
              <div className="text-xs text-[var(--muted-foreground)]">
                {t('payroll.intelligence.employerCostDelta')}
              </div>
              <div className="mt-1 text-base font-bold tabular-nums text-[var(--foreground)]">
                {formatSignedMYR(data.totals_delta.employer_cost_delta_sen)}
              </div>
              <div className="text-[11px] tabular-nums text-[var(--muted-foreground)]">
                {formatBps(data.totals_delta.employer_cost_delta_bps)}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
              <div className="text-xs text-[var(--muted-foreground)]">
                {t('payroll.intelligence.headcountDelta')}
              </div>
              <div className="mt-1 text-base font-bold tabular-nums text-[var(--foreground)]">
                {data.totals_delta.headcount_delta > 0
                  ? `+${formatNumber(data.totals_delta.headcount_delta)}`
                  : formatNumber(data.totals_delta.headcount_delta)}
              </div>
              <div className="text-[11px] tabular-nums text-[var(--muted-foreground)]">
                {t('payroll.intelligence.hrdfDelta')}: {formatSignedMYR(data.totals_delta.hrdf_delta_sen)}
              </div>
            </div>
          </div>

          {/* Headcount Bridge */}
          <div className="rounded-lg border border-[var(--border)] p-4">
            <h3 className="text-sm font-semibold text-[var(--foreground)] mb-3">
              {t('payroll.intelligence.bridgeTitle')}
            </h3>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-sm">
              <div className="rounded-md bg-[var(--surface-subtle)] p-3">
                <div className="text-xs text-[var(--muted-foreground)]">
                  {t('payroll.intelligence.retained', { count: data.headcount_bridge.retained_count })}
                </div>
                <div className="mt-1 font-semibold tabular-nums">
                  {formatSignedMYR(data.headcount_bridge.retained_gross_delta_sen)}
                </div>
              </div>
              <div className="rounded-md bg-emerald-50/70 dark:bg-emerald-500/10 p-3">
                <div className="text-xs text-emerald-800 dark:text-emerald-200">
                  {t('payroll.intelligence.joiners', { count: data.headcount_bridge.joiner_count })}
                </div>
                <div className="mt-1 font-semibold tabular-nums text-emerald-700 dark:text-emerald-300">
                  {formatSignedMYR(data.headcount_bridge.joiner_gross_impact_sen)}
                </div>
              </div>
              <div className="rounded-md bg-rose-50/70 dark:bg-rose-500/10 p-3">
                <div className="text-xs text-rose-800 dark:text-rose-200">
                  {t('payroll.intelligence.leavers', { count: data.headcount_bridge.leaver_count })}
                </div>
                <div className="mt-1 font-semibold tabular-nums text-rose-700 dark:text-rose-300">
                  {formatSignedMYR(-data.headcount_bridge.leaver_gross_impact_sen)}
                </div>
              </div>
            </div>
          </div>

          {/* Anomalies */}
          <div>
            <h3 className="text-sm font-semibold text-[var(--foreground)] mb-2">
              {t('payroll.intelligence.anomaliesTitle', { count: data.anomalies.length })}
            </h3>
            {data.anomalies.length === 0 ? (
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('payroll.intelligence.noAnomalies')}
              </p>
            ) : (
              <div className="space-y-2 max-h-56 overflow-y-auto pr-1">
                {data.anomalies.map((a, idx) => (
                  <div
                    key={`${a.employee_id}-${a.kind}-${idx}`}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] px-3 py-2 text-xs"
                  >
                    <div className="flex items-center gap-2 min-w-0">
                      {a.delta_sen >= 0 ? (
                        <TrendingUp className="w-3.5 h-3.5 text-amber-600 shrink-0" aria-hidden="true" />
                      ) : (
                        <TrendingDown className="w-3.5 h-3.5 text-rose-600 shrink-0" aria-hidden="true" />
                      )}
                      <span className="font-medium text-[var(--foreground)] truncate">
                        {a.employee_name} ({a.employee_number})
                      </span>
                      <span className="badge badge-neutral">
                        {t(`payroll.intelligence.anomalyKinds.${a.kind}`, { defaultValue: a.kind })}
                      </span>
                      <span className="badge badge-neutral">
                        {t(`payroll.intelligence.severities.${a.severity}`, { defaultValue: a.severity })}
                      </span>
                    </div>
                    <div className="tabular-nums font-medium text-[var(--foreground)]">
                      {formatSignedMYR(a.delta_sen)} ({formatBps(a.delta_bps)})
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Component Drivers */}
          <div>
            <h3 className="text-sm font-semibold text-[var(--foreground)] mb-2">
              {t('payroll.intelligence.driversTitle')}
            </h3>
            <div className="overflow-x-auto rounded-lg border border-[var(--border)]">
              <table className="w-full text-xs">
                <thead className="bg-[var(--surface-subtle)] text-[var(--muted-foreground)]">
                  <tr>
                    <th className="text-left px-3 py-2 font-medium">{t('payroll.intelligence.driversTitle')}</th>
                    <th className="text-left px-3 py-2 font-medium">{t('payroll.intelligence.driverCategory')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.baseline')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.current')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.delta')}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border)]">
                  {data.drivers.map((d) => (
                    <tr key={d.key}>
                      <td className="px-3 py-2 font-medium text-[var(--foreground)]">
                        {t(`payroll.intelligence.driverLabels.${d.key}`, { defaultValue: d.label })}
                      </td>
                      <td className="px-3 py-2 text-[var(--muted-foreground)]">
                        {t(`payroll.intelligence.categories.${d.category}`, { defaultValue: d.category })}
                      </td>
                      <td className="px-3 py-2 text-right tabular-nums">{formatMYR(d.baseline_sen)}</td>
                      <td className="px-3 py-2 text-right tabular-nums">{formatMYR(d.current_sen)}</td>
                      <td className="px-3 py-2 text-right tabular-nums font-semibold">
                        {formatSignedMYR(d.delta_sen)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>

          {/* Per-Employee Breakdown */}
          <div>
            <h3 className="text-sm font-semibold text-[var(--foreground)] mb-2">
              {t('payroll.intelligence.employeeVariancesTitle')}
            </h3>
            <div className="overflow-x-auto max-h-64 rounded-lg border border-[var(--border)]">
              <table className="w-full text-xs">
                <thead className="bg-[var(--surface-subtle)] text-[var(--muted-foreground)] sticky top-0">
                  <tr>
                    <th className="text-left px-3 py-2 font-medium">{t('payroll.intelligence.employeeCol')}</th>
                    <th className="text-left px-3 py-2 font-medium">{t('payroll.intelligence.statusCol')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.grossDelta')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.netDelta')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.pcbDelta')}</th>
                    <th className="text-right px-3 py-2 font-medium">{t('payroll.intelligence.costDelta')}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border)]">
                  {data.employee_variances.map((row) => (
                    <tr key={row.employee_id}>
                      <td className="px-3 py-2 font-medium text-[var(--foreground)] whitespace-nowrap">
                        {row.employee_name} ({row.employee_number})
                      </td>
                      <td className="px-3 py-2 whitespace-nowrap">
                        <span className="badge badge-neutral">
                          {t(`payroll.intelligence.statusLabels.${row.status}`, { defaultValue: row.status })}
                        </span>
                      </td>
                      <td className="px-3 py-2 text-right tabular-nums">{formatSignedMYR(row.gross_delta_sen)}</td>
                      <td className="px-3 py-2 text-right tabular-nums font-medium">
                        {formatSignedMYR(row.net_delta_sen)}
                      </td>
                      <td className="px-3 py-2 text-right tabular-nums">{formatSignedMYR(row.pcb_delta_sen)}</td>
                      <td className="px-3 py-2 text-right tabular-nums">
                        {formatSignedMYR(row.employer_cost_delta_sen)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}
    </Modal>
  );
}
