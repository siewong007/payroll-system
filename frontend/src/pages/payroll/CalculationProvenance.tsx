import { useTranslation } from 'react-i18next';
import { formatDate } from '@/lib/format';
import type { PayrollSummary } from '@/types';

export // What produced this run's figures.
//
// The statutory rule tables and the company's overtime multipliers are both
// mutable and effective-dated, so a run recomputed today may not match what was
// paid. The run records its inputs at commit time; this surfaces them.
function CalculationProvenance({ snapshot }: { snapshot: PayrollSummary['calculation_snapshot'] }) {
  const { t } = useTranslation();
  if (!snapshot) return null;

  const ot = snapshot.overtime_settings;

  return (
    <div className="card !p-4 mt-6">
      <h2 className="mb-1 text-sm font-semibold text-gray-900 dark:text-slate-100">{t('payroll.detail.basisTitle')}</h2>
      <p className="mb-3 text-xs text-gray-500 dark:text-slate-400">
        {t('payroll.detail.basisBody', { date: formatDate(snapshot.effective_date) })}
      </p>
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
            {snapshot.statutory_rule_sets.map((ruleSet) => (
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
      <p className="mt-3 text-xs text-gray-500 dark:text-slate-400">
        {t('payroll.detail.otRated', {
          normal: ot.multiplier_normal,
          restDay: ot.multiplier_rest_day,
          publicHoliday: ot.multiplier_public_holiday,
          daysPerMonth: ot.working_days_per_month,
          hoursPerDay: ot.effective_hours_per_day,
        })}
      </p>
    </div>
  );
}
