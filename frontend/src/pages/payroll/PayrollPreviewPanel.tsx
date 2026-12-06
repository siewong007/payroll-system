import { AlertTriangle, CheckCircle2, Info, Loader2, XCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatMYR } from '@/lib/utils';
import { formatDate, formatNumber } from '@/lib/format';
import { payrollDiagnosticText } from './statusMeta';
import { translateServerMessage } from '@/lib/utils';
import type { PayrollDiagnostic, PayrollPreview } from '@/types';

/**
 * Review step for a payroll run: who is included, what they would be paid, and
 * everything wrong with the run — before anything is written.
 *
 * Processing used to be a single button with no way to see the outcome first,
 * and a failure reported only the first employee that could not be calculated.
 */
export function PayrollPreviewPanel({
  preview,
  onProcess,
  onBack,
  isProcessing,
  processingNote,
}: {
  preview: PayrollPreview;
  onProcess: () => void;
  onBack: () => void;
  isProcessing: boolean;
  processingNote?: string;
}) {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const failedCount = preview.employee_count - preview.payable_count;

  return (
    <div className="space-y-6">
      <div
        className={`rounded-xl border p-4 ${
          preview.can_process
            ? 'border-emerald-200 bg-emerald-50 dark:border-emerald-900/50 dark:bg-emerald-950/30'
            : 'border-red-200 bg-red-50 dark:border-red-900/50 dark:bg-red-950/30'
        }`}
      >
        <div className="flex items-start gap-3">
          {preview.can_process ? (
            <CheckCircle2 className="mt-0.5 h-5 w-5 shrink-0 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
          ) : (
            <XCircle className="mt-0.5 h-5 w-5 shrink-0 text-red-600 dark:text-red-400" aria-hidden="true" />
          )}
          <div>
            <p className={`font-medium ${preview.can_process ? 'text-emerald-900 dark:text-emerald-200' : 'text-red-900 dark:text-red-200'}`}>
              {preview.can_process
                ? t('payroll.preview.ready', { count: preview.payable_count })
                : t('payroll.preview.cannotProcess')}
            </p>
            <p className={`text-sm ${preview.can_process ? 'text-emerald-700 dark:text-emerald-300' : 'text-red-700 dark:text-red-300'}`}>
              {t('payroll.preview.range', {
                start: formatDate(preview.period_start),
                end: formatDate(preview.period_end),
                payDate: formatDate(preview.pay_date),
              })}
              {failedCount > 0 &&
                ` ${t('payroll.preview.failedCount', { count: failedCount, total: preview.employee_count })}`}
            </p>
          </div>
        </div>
      </div>

      <DiagnosticList
        title={t('payroll.preview.blockingTitle')}
        diagnostics={preview.blocking}
        tone="error"
      />
      <DiagnosticList title={t('payroll.preview.warningsTitle')} diagnostics={preview.warnings} tone="warning" />

      <div className="grid grid-cols-2 gap-3 sm:gap-4 md:grid-cols-4">
        <TotalCard label={t('payroll.preview.employees')} value={formatNumber(preview.employee_count)} />
        <TotalCard label={t('payroll.totals.gross')} value={formatMYR(preview.total_gross)} />
        <TotalCard label={t('payroll.totals.net')} value={formatMYR(preview.total_net)} emphasis />
        <TotalCard label={t('payroll.totals.employerCost')} value={formatMYR(preview.total_employer_cost)} />
        <TotalCard
          label={t('payroll.preview.epfSplit')}
          value={`${formatMYR(preview.total_epf_employee)} + ${formatMYR(preview.total_epf_employer)}`}
          small
        />
        <TotalCard
          label={t('payroll.preview.socsoSplit')}
          value={`${formatMYR(preview.total_socso_employee)} + ${formatMYR(preview.total_socso_employer)}`}
          small
        />
        <TotalCard
          label={t('payroll.preview.eisSplit')}
          value={`${formatMYR(preview.total_eis_employee)} + ${formatMYR(preview.total_eis_employer)}`}
          small
        />
        <TotalCard label="PCB" value={formatMYR(preview.total_pcb)} small />
        {preview.total_lindung_24h_employee > 0 && (
          <TotalCard
            label={t('payroll.fields.lindung24hShort')}
            value={formatMYR(preview.total_lindung_24h_employee)}
            small
          />
        )}
        {preview.total_cp38 > 0 && (
          <TotalCard label="CP38" value={formatMYR(preview.total_cp38)} small />
        )}
        {preview.total_zakat > 0 && (
          <TotalCard label={t('payroll.fields.zakat')} value={formatMYR(preview.total_zakat)} small />
        )}
      </div>

      <div className="card overflow-hidden !p-0">
        <div className="border-b border-gray-100 dark:border-slate-800 px-4 sm:px-6 py-4">
          <h2 className="font-semibold text-gray-900 dark:text-slate-100">{t('payroll.preview.projectedTitle')}</h2>
          <p className="text-sm text-gray-500 dark:text-slate-400">
            {t('payroll.preview.projectedBody')}
          </p>
        </div>
        {isDesktop ? (
        <div className="overflow-x-auto">
          <table className="w-full">
            <thead className="bg-[var(--surface-subtle)] text-left">
              <tr>
                <th className="sticky left-0 z-10 bg-[var(--surface-subtle)] px-4 py-3 text-xs font-medium uppercase tracking-wide text-[var(--muted-foreground)] whitespace-nowrap">
                  {t('employees.columns.employee')}
                </th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.basic')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.allowances')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.ot')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.gross')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.claims')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">EPF</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">SOCSO</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">EIS</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.fields.lindung24hShort')}</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">PCB</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">CP38</th>
                <th className="px-4 py-3 text-right text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-slate-400 whitespace-nowrap">{t('payroll.cols.net')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
              {preview.employees.map((employee) => (
                <tr
                  key={employee.employee_id}
                  className={
                    employee.error
                      ? 'bg-red-50/70 dark:bg-[#2a1216]'
                      : 'group hover:bg-gray-50 dark:hover:bg-slate-800/50'
                  }
                >
                  <td
                    className={`sticky left-0 z-10 px-4 py-3 max-w-[160px] sm:max-w-xs whitespace-nowrap transition-colors ${
                      employee.error
                        ? 'bg-red-50 dark:bg-[#2a1216]'
                        : 'bg-[var(--card)] group-hover:bg-[var(--surface-subtle)]'
                    }`}
                  >
                    <div className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">
                      {employee.employee_name}
                    </div>
                    <div className="text-xs text-gray-500 dark:text-slate-400 truncate">
                      {employee.employee_number}
                    </div>
                    {employee.is_prorated && !employee.error && (
                      <div className="mt-1 inline-flex rounded-full bg-amber-50 dark:bg-amber-950/50 px-2 py-0.5 text-xs text-amber-700 dark:text-amber-300">
                        {t('payroll.preview.prorated', { worked: employee.days_worked, total: employee.working_days })}
                      </div>
                    )}
                    {employee.error && (
                      <div className="mt-1 text-xs text-red-700 dark:text-red-300 whitespace-normal">
                        {translateServerMessage(employee.error)}
                      </div>
                    )}
                  </td>
                  {employee.error ? (
                    <td colSpan={12} className="px-4 py-3 text-right text-sm text-red-600 dark:text-red-400 whitespace-nowrap">
                      {t('payroll.preview.notCalculable')}
                    </td>
                  ) : (
                    <>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.basic_salary)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                        {employee.total_allowances > 0 ? formatMYR(employee.total_allowances) : '\u2014'}
                      </td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                        {employee.total_overtime > 0 ? formatMYR(employee.total_overtime) : '\u2014'}
                      </td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.gross_salary)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                        {employee.total_claims > 0 ? formatMYR(employee.total_claims) : '\u2014'}
                      </td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.epf_employee)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.socso_employee)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.eis_employee)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                        {employee.lindung_24h_employee > 0 ? formatMYR(employee.lindung_24h_employee) : '\u2014'}
                      </td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(employee.pcb_amount)}</td>
                      <td className="px-4 py-3 text-right text-sm tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                        {employee.cp38_amount > 0 ? formatMYR(employee.cp38_amount) : '\u2014'}
                      </td>
                      <td className="px-4 py-3 text-right text-sm font-bold tabular-nums whitespace-nowrap text-emerald-700 dark:text-emerald-400">
                        {formatMYR(employee.net_salary)}
                      </td>
                    </>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        ) : (
        <div className="divide-y divide-gray-100 dark:divide-slate-800">
          {preview.employees.map((employee) => (
            <div
              key={employee.employee_id}
              className={`p-4 space-y-2 ${employee.error ? 'bg-red-50/70 dark:bg-[#2a1216]' : ''}`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">
                    {employee.employee_name}
                  </div>
                  <div className="text-xs text-gray-500 dark:text-slate-400 truncate">
                    {employee.employee_number}
                  </div>
                </div>
                {!employee.error && (
                  <span className="text-sm font-bold tabular-nums shrink-0 text-emerald-700 dark:text-emerald-400">
                    {formatMYR(employee.net_salary)}
                  </span>
                )}
              </div>
              {employee.is_prorated && !employee.error && (
                <div className="inline-flex rounded-full bg-amber-50 dark:bg-amber-950/50 px-2 py-0.5 text-xs text-amber-700 dark:text-amber-300">
                  {t('payroll.preview.prorated', { worked: employee.days_worked, total: employee.working_days })}
                </div>
              )}
              {employee.error ? (
                <p className="text-xs text-red-700 dark:text-red-300 break-words">
                  {translateServerMessage(employee.error)}
                </p>
              ) : (
                <div className="grid grid-cols-3 gap-2 text-xs tabular-nums">
                  <div>
                    <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.cols.gross')}</span>
                    <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(employee.gross_salary)}</span>
                  </div>
                  <div>
                    <span className="text-gray-500 dark:text-slate-400 block">EPF/SOCSO/EIS</span>
                    <span className="font-medium text-gray-900 dark:text-slate-100">
                      {formatMYR(
                        employee.epf_employee +
                          employee.socso_employee +
                          employee.eis_employee +
                          employee.lindung_24h_employee,
                      )}
                    </span>
                  </div>
                  <div className="text-right">
                    <span className="text-gray-500 dark:text-slate-400 block">PCB{employee.cp38_amount > 0 ? ' + CP38' : ''}</span>
                    <span className="font-medium text-gray-900 dark:text-slate-100">
                      {formatMYR(employee.pcb_amount + employee.cp38_amount)}
                    </span>
                  </div>
                </div>
              )}
            </div>
          ))}
        </div>
        )}
      </div>

      <div className="sticky bottom-0 z-20 -mx-4 px-4 py-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] bg-[var(--background)]/95 backdrop-blur-xs border-t border-[var(--border)] sm:static sm:mx-0 sm:px-0 sm:py-0 sm:bg-transparent sm:border-0 grid grid-cols-2 sm:flex sm:flex-row gap-3">
        <button
          type="button"
          onClick={onBack}
          disabled={isProcessing}
          className="btn-secondary min-h-11 justify-center px-4 sm:px-6 w-full sm:w-auto sm:order-2"
        >
          {t('payroll.preview.backToAdjustments')}
        </button>
        <button
          type="button"
          onClick={onProcess}
          disabled={!preview.can_process || isProcessing}
          className="btn-primary min-h-11 justify-center px-4 sm:px-6 w-full sm:w-auto sm:order-1"
        >
          {isProcessing ? (
            <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
          ) : (
            <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
          )}
          {isProcessing ? t('payroll.preview.processing') : t('payroll.preview.confirmButton')}
        </button>
        {isProcessing && processingNote && (
          <p className="col-span-2 sm:col-span-1 sm:order-3 self-center text-sm text-gray-500 dark:text-slate-400">{processingNote}</p>
        )}
      </div>
    </div>
  );
}

function DiagnosticList({
  title,
  diagnostics,
  tone,
}: {
  title: string;
  diagnostics: PayrollDiagnostic[];
  tone: 'error' | 'warning';
}) {
  if (diagnostics.length === 0) return null;

  const styles =
    tone === 'error'
      ? {
          box: 'border-red-200 bg-red-50 dark:border-red-900/50 dark:bg-red-950/30',
          heading: 'text-red-900 dark:text-red-200',
          body: 'text-red-800 dark:text-red-300',
        }
      : {
          box: 'border-amber-200 bg-amber-50 dark:border-amber-900/50 dark:bg-amber-950/30',
          heading: 'text-amber-900 dark:text-amber-200',
          body: 'text-amber-800 dark:text-amber-300',
        };
  const Icon = tone === 'error' ? AlertTriangle : Info;

  return (
    <div className={`rounded-xl border p-4 ${styles.box}`}>
      <div className={`mb-2 flex items-center gap-2 font-medium ${styles.heading}`}>
        <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
        {title} ({diagnostics.length})
      </div>
      <ul className={`space-y-1.5 text-sm ${styles.body}`}>
        {diagnostics.map((diagnostic, index) => (
          <li key={`${diagnostic.code}-${diagnostic.employee_id ?? index}`} className="flex gap-2">
            <span aria-hidden="true">•</span>
            <span>
              {diagnostic.employee_number && (
                <span className="font-medium">
                  {diagnostic.employee_number} {diagnostic.employee_name}:{' '}
                </span>
              )}
              {payrollDiagnosticText(diagnostic)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function TotalCard({
  label,
  value,
  emphasis,
  small,
}: {
  label: string;
  value: string;
  emphasis?: boolean;
  small?: boolean;
}) {
  return (
    <div className="card !p-3.5 sm:!p-4 min-w-0">
      <p className="text-xs text-gray-500 dark:text-slate-400">{label}</p>
      <p
        className={`mt-1 font-bold tabular-nums break-words ${small ? 'text-xs sm:text-sm' : 'text-base sm:text-lg'} ${
          emphasis ? 'text-emerald-700 dark:text-emerald-400' : 'text-gray-900 dark:text-slate-100'
        }`}
      >
        {value}
      </p>
    </div>
  );
}
