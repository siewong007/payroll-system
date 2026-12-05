import { useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, ArrowRight, Ban, ChevronDown, FileSpreadsheet, Info, Upload } from 'lucide-react';
import { ROUTES } from '@/lib/routes';
import { ImportExternalPayrollModal } from './ImportExternalPayrollModal';
import { getPayrollOverview } from '@/api/payroll';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { usePermissions } from '@/hooks/usePermissions';
import { formatMYR, getErrorMessage } from '@/lib/utils';
import { formatNumber, formatPeriod } from '@/lib/format';
import { PAYROLL_STATUS_STYLES, payrollStatusLabel } from './statusMeta';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { KpiSkeletonGrid } from '@/components/ui/Skeleton';
import type { PayrollActionItem } from '@/types';

const SEVERITY_STYLES: Record<string, { badge: string; icon: typeof AlertTriangle }> = {
  blocking: { badge: 'bg-red-50 text-red-700 border-red-100 dark:bg-red-500/10 dark:text-red-200 dark:border-red-500/25', icon: Ban },
  warning: { badge: 'bg-amber-50 text-amber-700 border-amber-100 dark:bg-amber-500/10 dark:text-amber-200 dark:border-amber-500/25', icon: AlertTriangle },
  info: { badge: 'bg-blue-50 text-blue-700 border-blue-100 dark:bg-blue-500/10 dark:text-blue-200 dark:border-blue-500/25', icon: Info },
};

function KpiCard({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="kpi-card !p-3.5 sm:!p-5 min-w-0">
      <p className="text-xs text-[var(--muted-foreground)] break-words">{label}</p>
      <p
        title={value}
        className="text-base sm:text-lg font-bold mt-1 break-words tabular-nums text-gray-900 dark:text-slate-100"
      >
        {value}
      </p>
      {sub && <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 break-words">{sub}</p>}
    </div>
  );
}

function ActionRow({ item, canManageDraft }: { item: PayrollActionItem; canManageDraft: boolean }) {
  const { t } = useTranslation();
  const style = SEVERITY_STYLES[item.severity] ?? SEVERITY_STYLES.info;
  const Icon = style.icon;
  const canFollowLink =
    Boolean(item.link) && (!item.link?.startsWith('/payroll/process') || canManageDraft);
  const inner = (
    <div className={`flex items-start gap-3 rounded-xl border px-4 py-3 ${style.badge}`}>
      <Icon className="w-4 h-4 mt-0.5 shrink-0" aria-hidden="true" />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 flex-wrap">
          <span className="text-sm font-medium">
            {t(`payroll.actions.${item.code}`, { detail: item.detail, defaultValue: item.message })}
          </span>
          <span className="text-xs font-semibold rounded-full bg-white/70 dark:bg-slate-900/60 px-2 py-0.5 tabular-nums">
            {formatNumber(item.count)}
          </span>
        </div>
        {item.employees.length > 0 && (
          <p className="text-xs mt-1 opacity-80 truncate">
            {item.employees.map((e) => `${e.employee_name} (${e.employee_number})`).join(', ')}
            {item.count > item.employees.length && `, ${t('payroll.overview.moreEmployees', { count: item.count - item.employees.length })}`}
          </p>
        )}
      </div>
      {canFollowLink && <ArrowRight className="w-4 h-4 mt-0.5 shrink-0 opacity-60" aria-hidden="true" />}
    </div>
  );
  return canFollowLink && item.link ? (
    <Link
      to={item.link}
      className="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-1)]"
    >
      {inner}
    </Link>
  ) : (
    inner
  );
}

export function PayrollOverview() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const { can } = usePermissions();
  const canManageDraft = can('manage_payroll_draft');
  const [showExternalImport, setShowExternalImport] = useState(false);
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['payrollOverview'],
    queryFn: getPayrollOverview,
  });

  if (isLoading) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('payroll.overview.title')} />
        <KpiSkeletonGrid count={4} />
      </div>
    );
  }

  if (error || !data) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('payroll.overview.title')} />
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('payroll.overview.loadFailed')}
            description={getErrorMessage(error, t('payroll.overview.loadFailed'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      </div>
    );
  }

  const current = data.current_period;
  const variance = data.variance;

  return (
    <div>
      <PageHeader
        title={t('payroll.overview.title')}
        subtitle={
          current
            ? current.run_count > 1
              ? t('payroll.overview.latestPeriodRuns', { period: formatPeriod(current.period_year, current.period_month), count: current.run_count })
              : t('payroll.overview.latestPeriod', { period: formatPeriod(current.period_year, current.period_month) })
            : undefined
        }
        actions={
          <div className="flex flex-wrap items-center gap-2 w-full sm:w-auto">
            <Link to={ROUTES.PAYROLL_OPENING_BALANCES} className="btn-secondary w-full sm:w-auto">
              <FileSpreadsheet className="w-4 h-4" aria-hidden="true" />
              {t('payroll.openingBalances.title')}
            </Link>
            {canManageDraft && (
              <button
                type="button"
                onClick={() => setShowExternalImport(true)}
                className="btn-secondary w-full sm:w-auto"
              >
                <Upload className="w-4 h-4" aria-hidden="true" />
                {t('payroll.externalImport.button')}
              </button>
            )}
            <Link to="/payroll/runs" className="btn-primary w-full sm:w-auto">
              {t('payroll.overview.allRuns')} <ArrowRight className="w-4 h-4" aria-hidden="true" />
            </Link>
          </div>
        }
      />

      {!current ? (
        <div className="card p-8 text-center mb-6">
          <p className="text-gray-700 dark:text-slate-200 font-medium">{t('payroll.overview.emptyTitle')}</p>
          <p className="text-gray-500 dark:text-slate-400 text-sm mt-1">
            {canManageDraft ? t('payroll.overview.emptyBody') : t('payroll.overview.emptyBodyReadOnly')}
          </p>
          <Link
            to={canManageDraft ? '/payroll/process' : '/payroll/runs'}
            className="inline-flex items-center gap-2 mt-4 btn-secondary"
          >
            {canManageDraft ? t('payroll.overview.processFirstRun') : t('payroll.overview.goToRuns')}{' '}
            <ArrowRight className="w-4 h-4" aria-hidden="true" />
          </Link>
        </div>
      ) : (
        <>
          {/* KPI cards — all figures committed, never estimated */}
          <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4 mb-3 sm:mb-4">
            <KpiCard
              label={t('payroll.overview.kpi.employeesPaid')}
              value={formatNumber(current.employee_count)}
              sub={variance && variance.headcount_delta !== 0
                ? t('payroll.overview.vsPrior', {
                    delta: `${variance.headcount_delta > 0 ? '+' : ''}${variance.headcount_delta}`,
                    period: formatPeriod(variance.previous_period_year, variance.previous_period_month),
                  })
                : undefined}
            />
            <KpiCard
              label={t('payroll.overview.kpi.grossPayroll')}
              value={formatMYR(current.total_gross)}
              sub={variance?.gross_change_pct
                ? t('payroll.overview.pctVsPrior', { pct: `${Number(variance.gross_change_pct) > 0 ? '+' : ''}${variance.gross_change_pct}` })
                : undefined}
            />
            <KpiCard
              label={t('payroll.overview.kpi.netPayroll')}
              value={formatMYR(current.total_net)}
              sub={variance?.net_change_pct
                ? t('payroll.overview.pctVsPrior', { pct: `${Number(variance.net_change_pct) > 0 ? '+' : ''}${variance.net_change_pct}` })
                : undefined}
            />
            <KpiCard label={t('payroll.overview.kpi.totalLabourCost')} value={formatMYR(current.total_employer_cost)} />
          </div>
          <details open={isDesktop} className="mb-6 group">
            <summary className="md:hidden min-h-11 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent-1)] cursor-pointer list-none [&::-webkit-details-marker]:hidden mb-1">
              <span>{t('common.view')} (+4)</span>
              <ChevronDown className="w-4 h-4 transition-transform group-open:rotate-180" aria-hidden="true" />
            </summary>
            <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4">
              <KpiCard label={t('payroll.overview.kpi.overtime')} value={formatMYR(current.total_overtime)} />
              <KpiCard label={t('payroll.overview.kpi.employeeDeductions')} value={formatMYR(current.total_deductions)} />
              <KpiCard
                label={t('payroll.overview.kpi.employerStatutory')}
                value={formatMYR(
                  current.total_epf_employer + current.total_socso_employer + current.total_eis_employer,
                )}
              />
              <KpiCard label={t('payroll.overview.kpi.pcbWithheld')} value={formatMYR(current.total_pcb)} />
            </div>
          </details>
        </>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 mb-6">
        {/* Pipeline */}
        <div className="card !p-5">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">
            {t('payroll.overview.pipelineTitle')}
          </h2>
          {data.pipeline.length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">{t('payroll.overview.pipelineEmpty')}</p>
          ) : (
            <div className="flex flex-wrap gap-2">
              {data.pipeline.map((row) => (
                <Link
                  key={row.status}
                  to={`/payroll/runs?status=${encodeURIComponent(row.status)}`}
                  className={`inline-flex items-center gap-1.5 min-h-11 sm:min-h-9 px-3 py-1.5 rounded-full text-sm font-medium transition-opacity hover:opacity-85 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${PAYROLL_STATUS_STYLES[row.status] ?? 'bg-gray-100 text-gray-700 dark:bg-slate-800 dark:text-slate-300'}`}
                >
                  {payrollStatusLabel(row.status)}
                  <span className="font-bold tabular-nums">{formatNumber(row.count)}</span>
                </Link>
              ))}
            </div>
          )}
          {data.recent_runs.length > 0 && (
            <ul className="mt-4 divide-y divide-gray-100 dark:divide-slate-800">
              {data.recent_runs.map((run) => (
                <li key={run.id}>
                  <Link
                    to={`/payroll/${run.id}`}
                    className="flex min-h-11 items-center justify-between gap-3 py-2 text-sm text-gray-900 dark:text-slate-100 hover:bg-gray-50 dark:hover:bg-slate-800/60 -mx-2 px-2 rounded-lg transition-colors"
                  >
                    <span className="font-medium truncate">
                      {formatPeriod(run.period_year, run.period_month)}
                    </span>
                    <span className="text-gray-500 dark:text-slate-400 tabular-nums shrink-0">
                      {formatMYR(run.total_net)}
                    </span>
                    <span className={`inline-flex shrink-0 px-2 py-0.5 rounded-full text-xs font-medium ${PAYROLL_STATUS_STYLES[run.status] ?? ''}`}>
                      {payrollStatusLabel(run.status)}
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </div>

        {/* Action queue (surfaced first on mobile) */}
        <div className="card !p-5 order-first lg:order-last">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">
            {t('payroll.overview.attentionTitle')}
          </h2>
          {data.action_queue.length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('payroll.overview.attentionEmpty')}
            </p>
          ) : (
            <div className="space-y-2">
              {data.action_queue.map((item) => (
                <ActionRow key={item.code} item={item} canManageDraft={canManageDraft} />
              ))}
            </div>
          )}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        {/* Trend */}
        <div className="card !p-5 min-w-0">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">
            {t('payroll.overview.trendTitle')}
          </h2>
          {data.trend.length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">{t('payroll.overview.trendEmpty')}</p>
          ) : isDesktop ? (
            <div className="overflow-x-auto">
              <table className="w-full text-sm text-gray-900 dark:text-slate-100">
                <thead>
                  <tr className="text-left text-xs text-gray-500 dark:text-slate-400 border-b border-gray-100 dark:border-slate-800">
                    <th className="py-2 pr-3 font-medium whitespace-nowrap">{t('payroll.columns.period')}</th>
                    <th className="py-2 px-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.employees')}</th>
                    <th className="py-2 px-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.gross')}</th>
                    <th className="py-2 px-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.net')}</th>
                    <th className="py-2 pl-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.employerCost')}</th>
                  </tr>
                </thead>
                <tbody>
                  {data.trend.map((period) => (
                    <tr
                      key={`${period.period_year}-${period.period_month}`}
                      className="border-b border-gray-50 dark:border-slate-800/60 last:border-0"
                    >
                      <td className="py-2 pr-3 font-medium whitespace-nowrap">
                        {formatPeriod(period.period_year, period.period_month)}
                      </td>
                      <td className="py-2 px-2 text-right tabular-nums">{formatNumber(period.employee_count)}</td>
                      <td className="py-2 px-2 text-right tabular-nums whitespace-nowrap">{formatMYR(period.total_gross)}</td>
                      <td className="py-2 px-2 text-right tabular-nums whitespace-nowrap">{formatMYR(period.total_net)}</td>
                      <td className="py-2 pl-2 text-right tabular-nums whitespace-nowrap">{formatMYR(period.total_employer_cost)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {data.trend.map((period) => (
                <div key={`${period.period_year}-${period.period_month}`} className="py-3 first:pt-0 last:pb-0 space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-medium text-gray-900 dark:text-slate-100">
                      {formatPeriod(period.period_year, period.period_month)}
                    </span>
                    <span className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">
                      {formatNumber(period.employee_count)} {t('payroll.columns.employees')}
                    </span>
                  </div>
                  <div className="grid grid-cols-3 gap-2 text-xs tabular-nums">
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.columns.gross')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(period.total_gross)}</span>
                    </div>
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.columns.net')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(period.total_net)}</span>
                    </div>
                    <div className="text-right">
                      <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.columns.employerCost')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(period.total_employer_cost)}</span>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Department split */}
        <div className="card !p-5 min-w-0">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">
            {t('payroll.overview.deptTitle')}
            {current && (
              <span className="text-gray-500 dark:text-slate-400 font-normal">
                {' '}— {formatPeriod(current.period_year, current.period_month)}
              </span>
            )}
          </h2>
          {data.departments.length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">{t('payroll.overview.deptEmpty')}</p>
          ) : isDesktop ? (
            <div className="overflow-x-auto">
              <table className="w-full text-sm text-gray-900 dark:text-slate-100">
                <thead>
                  <tr className="text-left text-xs text-gray-500 dark:text-slate-400 border-b border-gray-100 dark:border-slate-800">
                    <th className="py-2 pr-3 font-medium whitespace-nowrap">{t('employees.fields.department')}</th>
                    <th className="py-2 px-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.employees')}</th>
                    <th className="py-2 px-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.gross')}</th>
                    <th className="py-2 pl-2 font-medium text-right whitespace-nowrap">{t('payroll.columns.employerCost')}</th>
                  </tr>
                </thead>
                <tbody>
                  {data.departments.map((row) => (
                    <tr key={row.department ?? '—'} className="border-b border-gray-50 dark:border-slate-800/60 last:border-0">
                      <td className="py-2 pr-3 font-medium">{row.department ?? t('payroll.overview.unassigned')}</td>
                      <td className="py-2 px-2 text-right tabular-nums">{formatNumber(row.employee_count)}</td>
                      <td className="py-2 px-2 text-right tabular-nums whitespace-nowrap">{formatMYR(row.total_gross)}</td>
                      <td className="py-2 pl-2 text-right tabular-nums whitespace-nowrap">{formatMYR(row.total_employer_cost)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {data.departments.map((row) => (
                <div key={row.department ?? '—'} className="py-3 first:pt-0 last:pb-0 space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">
                      {row.department ?? t('payroll.overview.unassigned')}
                    </span>
                    <span className="text-xs text-gray-500 dark:text-slate-400 tabular-nums shrink-0">
                      {formatNumber(row.employee_count)} {t('payroll.columns.employees')}
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-4 text-xs tabular-nums">
                    <span className="text-gray-500 dark:text-slate-400">
                      {t('payroll.columns.gross')}: <strong className="text-gray-900 dark:text-slate-100 font-medium">{formatMYR(row.total_gross)}</strong>
                    </span>
                    <span className="text-gray-500 dark:text-slate-400">
                      {t('payroll.columns.employerCost')}: <strong className="text-gray-900 dark:text-slate-100 font-medium">{formatMYR(row.total_employer_cost)}</strong>
                    </span>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
      <ImportExternalPayrollModal
        open={showExternalImport}
        onClose={() => setShowExternalImport(false)}
        onImported={(run) => {
          void queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
          void queryClient.invalidateQueries({ queryKey: ['payrollRuns'] });
          navigate(`/payroll/${run.payroll_run.id}`);
        }}
      />
    </div>
  );
}
