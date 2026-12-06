import { useTranslation } from 'react-i18next';
import { ChevronDown } from 'lucide-react';
import { CopyButton } from '@/components/ui/CopyButton';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatDate, monthName } from '@/lib/format';
import type { PayrollSummary } from '@/types';

export // What produced this run's figures.
//
// The statutory rule tables and the company's overtime multipliers are both
// mutable and effective-dated, so a run recomputed today may not match what was
// paid. The run records its inputs at commit time; this surfaces them.
function CalculationProvenance({ snapshot }: { snapshot: PayrollSummary['calculation_snapshot'] }) {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  if (!snapshot) return null;

  if (snapshot.calculation_mode === 'external_verified') {
    const contribLabel =
      snapshot.contribution_year && snapshot.contribution_month
        ? `${monthName(snapshot.contribution_month)} ${snapshot.contribution_year}`
        : null;
    return (
      <details open={isDesktop} className="card !p-4 mt-6 group">
        <summary className="min-h-11 sm:min-h-0 flex items-center justify-between gap-2 cursor-pointer list-none [&::-webkit-details-marker]:hidden">
          <div className="min-w-0">
            <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100">
              {t('payroll.detail.externalProvenanceTitle')}
            </h2>
            <p className="text-xs text-gray-500 dark:text-slate-400">
              {t('payroll.detail.externalProvenanceBody', {
                system: snapshot.external_source_system || t('common.external'),
              })}
            </p>
          </div>
          <ChevronDown className="w-4 h-4 shrink-0 text-[var(--muted-foreground)] transition-transform group-open:rotate-180 md:hidden" aria-hidden="true" />
        </summary>
        <div className="mt-3 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3 text-xs">
          {snapshot.external_source_system && (
            <div>
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.externalImport.sourceSystem')}
              </span>
              <span className="font-medium text-gray-900 dark:text-slate-100">
                {snapshot.external_source_system}
              </span>
            </div>
          )}
          {snapshot.pay_date && (
            <div>
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.payDate')}
              </span>
              <span className="font-medium tabular-nums text-gray-900 dark:text-slate-100">
                {formatDate(snapshot.pay_date)}
              </span>
            </div>
          )}
          {snapshot.tax_year && (
            <div>
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.openingBalances.taxYear')}
              </span>
              <span className="font-medium tabular-nums text-gray-900 dark:text-slate-100">
                {snapshot.tax_year}
              </span>
            </div>
          )}
          {contribLabel && (
            <div>
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.detail.contributionMonth')}
              </span>
              <span className="font-medium tabular-nums text-gray-900 dark:text-slate-100">
                {contribLabel}
              </span>
            </div>
          )}
          {snapshot.external_source_sha256 && (
            <div className="sm:col-span-2">
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.openingBalances.sourceSha')}
              </span>
              <span className="inline-flex items-center gap-1.5 font-mono text-gray-800 dark:text-slate-200 break-all">
                {snapshot.external_source_sha256}
                <CopyButton
                  value={snapshot.external_source_sha256}
                  label={t('payroll.openingBalances.sourceSha')}
                />
              </span>
            </div>
          )}
          {snapshot.external_review_notes && (
            <div className="sm:col-span-2 lg:col-span-3">
              <span className="text-gray-500 dark:text-slate-400 block">
                {t('payroll.externalImport.reviewNotes')}
              </span>
              <span className="text-gray-800 dark:text-slate-200 whitespace-pre-wrap">
                {snapshot.external_review_notes}
              </span>
            </div>
          )}
        </div>
      </details>
    );
  }

  const ruleSets = Array.isArray(snapshot.statutory_rule_sets) ? snapshot.statutory_rule_sets : [];
  const ot = snapshot.overtime_settings;
  if (ruleSets.length === 0 && !ot) return null;

  return (
    <details open={isDesktop} className="card !p-4 mt-6 group">
      <summary className="min-h-11 sm:min-h-0 flex items-center justify-between gap-2 cursor-pointer list-none [&::-webkit-details-marker]:hidden">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('payroll.detail.basisTitle')}</h2>
          {snapshot.effective_date && (
            <p className="text-xs text-gray-500 dark:text-slate-400">
              {t('payroll.detail.basisBody', { date: formatDate(snapshot.effective_date) })}
            </p>
          )}
        </div>
        <ChevronDown className="w-4 h-4 shrink-0 text-[var(--muted-foreground)] transition-transform group-open:rotate-180 md:hidden" aria-hidden="true" />
      </summary>
      <div className="mt-3">
        {ruleSets.length > 0 && (
          isDesktop ? (
            <div className="overflow-x-auto">
              <table className="w-full text-sm text-gray-900 dark:text-slate-100">
                <thead className="text-left text-xs uppercase tracking-wide text-gray-500 dark:text-slate-400">
                  <tr>
                    <th className="py-1 pr-4">{t('payroll.detail.basisCols.domain')}</th>
                    <th className="py-1 pr-4">{t('payroll.detail.basisCols.dataset')}</th>
                    <th className="py-1 pr-4">{t('payroll.detail.basisCols.sourceVersion')}</th>
                    <th className="py-1">{t('payroll.detail.basisCols.effective')}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                  {ruleSets.map((ruleSet) => (
                    <tr key={ruleSet.rule_set_id}>
                      <td className="py-1.5 pr-4 font-medium uppercase whitespace-nowrap">{ruleSet.rule_code}</td>
                      <td className="py-1.5 pr-4 text-gray-600 dark:text-slate-300">{ruleSet.dataset_key}</td>
                      <td className="py-1.5 pr-4 text-gray-600 dark:text-slate-300">{ruleSet.source_version ?? '—'}</td>
                      <td className="py-1.5 text-gray-600 dark:text-slate-300 whitespace-nowrap">
                        {formatDate(ruleSet.effective_from)} → {ruleSet.effective_to ? formatDate(ruleSet.effective_to) : t('payroll.detail.effectiveOpen')}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {ruleSets.map((ruleSet) => (
                <div key={ruleSet.rule_set_id} className="py-2 first:pt-0 last:pb-0 space-y-0.5 text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-semibold uppercase text-gray-900 dark:text-slate-100">{ruleSet.rule_code}</span>
                    <span className="text-gray-500 dark:text-slate-400 tabular-nums">
                      {ruleSet.source_version ?? '—'}
                    </span>
                  </div>
                  <p className="text-gray-600 dark:text-slate-300 break-words">{ruleSet.dataset_key}</p>
                  <p className="text-gray-500 dark:text-slate-400 tabular-nums">
                    {formatDate(ruleSet.effective_from)} → {ruleSet.effective_to ? formatDate(ruleSet.effective_to) : t('payroll.detail.effectiveOpen')}
                  </p>
                </div>
              ))}
            </div>
          )
        )}
        {ot && (
          <p className="mt-3 text-xs text-gray-500 dark:text-slate-400">
            {t('payroll.detail.otRated', {
              normal: ot.multiplier_normal,
              restDay: ot.multiplier_rest_day,
              publicHoliday: ot.multiplier_public_holiday,
              daysPerMonth: ot.working_days_per_month,
              hoursPerDay: ot.effective_hours_per_day,
            })}
          </p>
        )}
      </div>
    </details>
  );
}
