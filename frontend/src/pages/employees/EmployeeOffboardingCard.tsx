import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertCircle, Calculator, CheckCircle2, ChevronDown, ChevronUp, Loader2 } from 'lucide-react';
import { getFinalSettlementPreview, stageFinalSettlementEncashment } from '@/api/employees';
import { FormField } from '@/components/ui/FormField';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { formatPeriod } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage } from '@/lib/utils';

interface EmployeeOffboardingCardProps {
  employeeId: string;
  dateResigned?: string | null;
  canStage: boolean;
}

export function EmployeeOffboardingCard({
  employeeId,
  dateResigned,
  canStage,
}: EmployeeOffboardingCardProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [whatIfDate, setWhatIfDate] = useState(dateResigned ?? '');
  const [expanded, setExpanded] = useState(Boolean(dateResigned));

  useEffect(() => {
    setWhatIfDate(dateResigned ?? '');
    if (dateResigned) {
      setExpanded(true);
    }
  }, [dateResigned]);

  const previewQuery = useQuery({
    queryKey: ['final-settlement', employeeId, whatIfDate],
    queryFn: () => getFinalSettlementPreview(employeeId, whatIfDate || undefined),
    enabled: Boolean(whatIfDate || dateResigned),
  });

  const stageMutation = useMutation({
    mutationFn: () => stageFinalSettlementEncashment(employeeId),
    onSuccess: async (res) => {
      toast.success(
        t('employees.offboarding.stageSuccess', {
          amount: formatMYR(res.amount_sen),
          period: formatPeriod(res.period_year, res.period_month),
        }),
      );
      await queryClient.invalidateQueries({ queryKey: ['final-settlement', employeeId] });
      await queryClient.invalidateQueries({ queryKey: ['payroll-entries'] });
      await queryClient.invalidateQueries({ queryKey: ['payrollEntries'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.offboarding.stageFailed'))),
  });

  const data = previewQuery.data;
  const canClickStage =
    Boolean(
      canStage &&
        data &&
        !data.is_what_if &&
        !data.checklist.encashment_already_staged &&
        data.leave_encashment_sen > 0,
    );

  if (!dateResigned && !expanded) {
    return (
      <section className="card flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Calculator className="w-5 h-5 text-[var(--accent-1)]" aria-hidden="true" />
          <div>
            <h2 className="font-semibold text-gray-900 dark:text-slate-100">
              {t('employees.offboarding.title')}
            </h2>
            <p className="text-xs text-[var(--muted-foreground)]">
              {t('employees.offboarding.whatIfSummary')}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <HelpArticleLink slug="offboarding-settlement" compact />
          <button
            type="button"
            onClick={() => setExpanded(true)}
            className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-3 sm:!text-xs"
          >
            <ChevronDown className="w-3.5 h-3.5" aria-hidden="true" />
            {t('employees.offboarding.openWhatIf')}
          </button>
        </div>
      </section>
    );
  }

  return (
    <section className="card space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-end justify-between gap-3 border-b border-[var(--border)] pb-4">
        <div className="flex items-center gap-2">
          <Calculator className="w-5 h-5 text-[var(--accent-1)]" aria-hidden="true" />
          <h2 className="font-semibold text-[var(--foreground)]">
            {t('employees.offboarding.title')}
          </h2>
          {data?.is_what_if && (
            <span className="inline-flex rounded-full bg-amber-50 dark:bg-amber-950/40 px-2.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300">
              {t('employees.offboarding.whatIfBadge')}
            </span>
          )}
        </div>
        <div className="flex flex-wrap items-end gap-2 w-full sm:w-auto">
          <div className="w-full sm:w-56">
            <FormField label={t('employees.offboarding.whatIfDate')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={whatIfDate}
                  onChange={(e) => setWhatIfDate(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>
          <HelpArticleLink slug="offboarding-settlement" compact />
          {!dateResigned && (
            <button
              type="button"
              onClick={() => setExpanded(false)}
              className="btn-secondary min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
              aria-label={t('common.collapse')}
            >
              <ChevronUp className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
          )}
        </div>
      </div>

      {previewQuery.isLoading ? (
        <div className="flex items-center gap-2 text-sm text-[var(--muted-foreground)] py-4">
          <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          {t('common.loading')}
        </div>
      ) : previewQuery.isError ? (
        <div role="alert" className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300">
          {getErrorMessage(previewQuery.error, t('employees.offboarding.loadFailed'))}
        </div>
      ) : data ? (
        <div className="space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
            <div className="rounded-xl border border-[var(--border)] p-3.5">
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('employees.offboarding.proratedSalary')}
              </p>
              <p className="text-lg font-semibold tabular-nums mt-1">
                {formatMYR(data.prorated_salary_sen)}
              </p>
              <p className="text-xs text-[var(--muted-foreground)] mt-0.5 tabular-nums">
                {t('employees.offboarding.workedDaysHint', {
                  worked: data.worked_days_in_final_month,
                  total: data.days_in_final_month,
                })}
              </p>
            </div>
            <div className="rounded-xl border border-[var(--border)] p-3.5">
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('employees.offboarding.unusedLeave')}
              </p>
              <p className="text-lg font-semibold tabular-nums mt-1">
                {formatMYR(data.leave_encashment_sen)}
              </p>
              <p className="text-xs text-[var(--muted-foreground)] mt-0.5 tabular-nums">
                {t('employees.offboarding.leaveDaysOrp', {
                  days: data.unused_annual_leave_days,
                  orp: formatMYR(data.daily_orp_sen),
                })}
                {data.earned_annual_leave_days != null && (
                  <>
                    {' · '}
                    {t('employees.offboarding.earnedProratedHint', {
                      days: data.earned_annual_leave_days,
                    })}
                  </>
                )}
              </p>
            </div>
            <div className="rounded-xl border border-[var(--border)] p-3.5">
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('employees.offboarding.pendingAdjustments')}
              </p>
              <p className="text-lg font-semibold tabular-nums mt-1">
                {formatMYR(data.pending_earnings_sen - data.pending_deductions_sen)}
              </p>
            </div>
            <div className="rounded-xl border border-[var(--border)] bg-gray-50/70 dark:bg-slate-800/40 p-3.5">
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('employees.offboarding.estimatedGross')}
              </p>
              <p className="text-lg font-bold tabular-nums text-[var(--foreground)] mt-1">
                {formatMYR(data.estimated_gross_settlement_sen)}
              </p>
            </div>
          </div>

          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pt-2 border-t border-gray-100 dark:border-slate-800">
            <div className="space-y-1.5">
              <p className="text-xs font-medium uppercase tracking-wide text-[var(--muted-foreground)]">
                {t('employees.offboarding.checklistTitle')}
              </p>
              <ul className="flex flex-wrap gap-2 text-xs">
                {data.checklist.cp22a_ready && (
                  <li className="inline-flex items-center gap-1 rounded-full bg-green-50 dark:bg-emerald-500/15 px-2.5 py-1 text-green-700 dark:text-emerald-300">
                    <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('employees.offboarding.checkCp22a')}
                  </li>
                )}
                <li
                  className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 ${
                    data.checklist.has_open_attendance_session
                      ? 'bg-amber-50 dark:bg-amber-950/40 text-amber-700 dark:text-amber-300'
                      : 'bg-green-50 dark:bg-emerald-500/15 text-green-700 dark:text-emerald-300'
                  }`}
                >
                  {data.checklist.has_open_attendance_session ? (
                    <AlertCircle className="w-3.5 h-3.5" aria-hidden="true" />
                  ) : (
                    <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                  )}
                  {data.checklist.has_open_attendance_session
                    ? t('employees.offboarding.checkOpenAttendance')
                    : t('employees.offboarding.checkAttendanceClear')}
                </li>
                <li className="inline-flex items-center gap-1 rounded-full bg-gray-100 dark:bg-slate-800 px-2.5 py-1 text-gray-700 dark:text-slate-300">
                  {data.checklist.active_device_count > 0
                    ? t('employees.offboarding.checkDevices', { count: data.checklist.active_device_count })
                    : t('employees.offboarding.checkNoDevices')}
                </li>
                <li className="inline-flex items-center gap-1 rounded-full bg-gray-100 dark:bg-slate-800 px-2.5 py-1 text-gray-700 dark:text-slate-300">
                  {data.checklist.is_archived
                    ? t('employees.offboarding.checkArchived')
                    : t('employees.offboarding.checkNotArchived')}
                </li>
                {data.checklist.encashment_already_staged && (
                  <li className="inline-flex items-center gap-1 rounded-full bg-green-50 dark:bg-emerald-500/15 px-2.5 py-1 text-green-700 dark:text-emerald-300">
                    <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('employees.offboarding.checkEncashmentStaged')}
                  </li>
                )}
              </ul>
            </div>

            {canStage && !data.checklist.encashment_already_staged && data.leave_encashment_sen > 0 && (
              <button
                type="button"
                disabled={!canClickStage || stageMutation.isPending}
                onClick={() => stageMutation.mutate()}
                className="btn-primary min-h-10 shrink-0 disabled:opacity-50"
              >
                {stageMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
                {t('employees.offboarding.stageEncashment')}
              </button>
            )}
          </div>
        </div>
      ) : null}
    </section>
  );
}
