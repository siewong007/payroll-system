import { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Check, Loader2 } from 'lucide-react';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { applyAttendanceStaging, getAttendanceStagingPreview } from '@/api/payroll';
import { formatPeriod } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage } from '@/lib/utils';

interface AttendanceStagingModalProps {
  open: boolean;
  onClose: () => void;
  year: number;
  month: number;
}

export function AttendanceStagingModal({ open, onClose, year, month }: AttendanceStagingModalProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const periodLabel = formatPeriod(year, month);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);

  const previewQuery = useQuery({
    queryKey: ['attendance-payroll-staging', year, month],
    queryFn: () => getAttendanceStagingPreview(year, month),
    enabled: open,
  });

  const candidates = useMemo(() => previewQuery.data ?? [], [previewQuery.data]);
  const eligibleIds = useMemo(
    () => candidates.filter((c) => !c.already_staged && c.suggested_deduction_sen > 0).map((c) => c.employee_id),
    [candidates],
  );

  useEffect(() => {
    if (open) {
      setSelectedIds(eligibleIds);
    }
  }, [eligibleIds, open]);

  const applyMutation = useMutation({
    mutationFn: () =>
      applyAttendanceStaging({
        period_year: year,
        period_month: month,
        employee_ids: selectedIds,
      }),
    onSuccess: async (res) => {
      toast.success(
        t('payroll.process.attendanceStagingSuccess', {
          count: res.staged_count,
          total: formatMYR(res.total_deduction_sen),
        }),
      );
      await queryClient.invalidateQueries({ queryKey: ['payroll-entries'] });
      await queryClient.invalidateQueries({ queryKey: ['payrollEntries'] });
      await queryClient.invalidateQueries({ queryKey: ['attendance-payroll-staging'] });
      onClose();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('payroll.process.attendanceStagingFailed'))),
  });

  const toggleId = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!applyMutation.isPending) onClose();
      }}
      title={t('payroll.process.attendanceStagingTitle')}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button
            type="button"
            disabled={applyMutation.isPending}
            onClick={onClose}
            className="btn-secondary w-full sm:w-auto disabled:opacity-50"
          >
            {t('common.cancel')}
          </button>
          <button
            type="button"
            disabled={selectedIds.length === 0 || applyMutation.isPending}
            onClick={() => applyMutation.mutate()}
            className="btn-primary w-full sm:w-auto disabled:opacity-50"
          >
            {applyMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {t('payroll.process.attendanceStagingSubmit', { count: selectedIds.length })}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        <p className="text-sm text-[var(--muted-foreground)]">
          {t('payroll.process.attendanceStagingBody', { period: periodLabel })}
        </p>

        {previewQuery.isLoading ? (
          <div className="space-y-2 py-2" role="status" aria-label={t('common.loading')}>
            <Skeleton className="h-14 w-full rounded-xl" />
            <Skeleton className="h-14 w-full rounded-xl" />
            <Skeleton className="h-14 w-full rounded-xl" />
          </div>
        ) : previewQuery.isError ? (
          <div role="alert" className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300">
            {getErrorMessage(previewQuery.error, t('payroll.process.attendanceStagingLoadFailed'))}
          </div>
        ) : candidates.length === 0 ? (
          <EmptyState
            compact
            icon={Check}
            title={t('payroll.process.attendanceStagingEmpty', { period: periodLabel })}
          />
        ) : (
          <div className="surface-panel divide-y divide-[var(--border)] overflow-hidden">
            {candidates.map((c) => {
              const checked = selectedIds.includes(c.employee_id);
              const disabled = c.already_staged || c.suggested_deduction_sen <= 0;
              return (
                <label
                  key={c.employee_id}
                  className={`flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-4 py-3 text-sm min-h-11 ${
                    disabled ? 'bg-[var(--surface-subtle)]/70 opacity-75' : 'bg-[var(--card)] cursor-pointer hover:bg-[var(--surface-subtle)]/40'
                  }`}
                >
                  <div className="flex items-start gap-3 min-w-0">
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={disabled}
                      onChange={() => toggleId(c.employee_id)}
                      className="mt-1 h-4 w-4 rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
                    />
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-medium text-[var(--foreground)]">{c.full_name}</span>
                        <span className="text-xs text-[var(--muted-foreground)] tabular-nums">
                          {c.employee_number}
                        </span>
                        {c.department && (
                          <span className="badge badge-neutral">
                            {c.department}
                          </span>
                        )}
                      </div>
                      <p className="text-xs text-[var(--muted-foreground)] tabular-nums">
                        {t('payroll.process.absentDaysLabel', { days: c.absent_days })} ·{' '}
                        {t('payroll.process.dailyRateLabel', { rate: formatMYR(c.daily_rate_sen) })} ·{' '}
                        {c.absent_dates.join(', ')}
                      </p>
                    </div>
                  </div>
                  <div className="shrink-0 flex items-center gap-2 pl-7 sm:pl-0">
                    {c.already_staged ? (
                      <span className="badge badge-success">
                        <Check className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('payroll.process.alreadyStaged')}
                      </span>
                    ) : (
                      <span className="font-semibold tabular-nums text-red-600 dark:text-red-400">
                        -{formatMYR(c.suggested_deduction_sen)}
                      </span>
                    )}
                  </div>
                </label>
              );
            })}
          </div>
        )}
      </div>
    </Modal>
  );
}
