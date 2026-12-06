import { useContext, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { ArrowLeftRight, CheckCircle, Loader2, XCircle } from 'lucide-react';
import { approveShiftSwap, listCompanyShiftSwaps, rejectShiftSwap } from '@/api/shifts';
import { AuthContext } from '@/context/AuthContext';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

export function ShiftSwapsPanel() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const auth = useContext(AuthContext);
  const canManageShifts = Boolean(auth?.user?.permissions?.includes('manage_work_schedules'));
  const [statusFilter, setStatusFilter] = useState<'pending_manager' | '' | 'approved' | 'rejected'>('pending_manager');
  const [notesById, setNotesById] = useState<Record<string, string>>({});

  const swapsQuery = useQuery({
    queryKey: ['company-shift-swaps', statusFilter],
    queryFn: () => listCompanyShiftSwaps(statusFilter || undefined),
    enabled: Boolean(auth?.user),
  });

  const approveM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => approveShiftSwap(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['company-shift-swaps'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      toast.success(t('attendance.shifts.swaps.approved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const rejectM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => rejectShiftSwap(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['company-shift-swaps'] });
      toast.success(t('attendance.shifts.swaps.rejected'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const swaps = swapsQuery.data ?? [];

  return (
    <section className="card space-y-4" aria-labelledby="shift-swaps-panel-heading">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ArrowLeftRight className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
          <h3 id="shift-swaps-panel-heading" className="font-semibold text-[var(--foreground)]">
            {t('attendance.shifts.swaps.title')}
          </h3>
        </div>
        <div className="flex flex-wrap gap-1.5">
          {(['pending_manager', 'approved', 'rejected', ''] as const).map((st) => (
            <button
              key={st || 'all'}
              type="button"
              aria-pressed={statusFilter === st}
              onClick={() => setStatusFilter(st)}
              className={`min-h-11 sm:min-h-8 px-3 py-1 rounded-full text-xs font-medium border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                statusFilter === st
                  ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] border-transparent'
                  : 'bg-[var(--card)] text-[var(--muted-foreground)] border-[var(--border)] hover:text-[var(--foreground)]'
              }`}
            >
              {st
                ? t(`portal.myAttendance.swaps.statuses.${st}`, { defaultValue: st })
                : t('common.all')}
            </button>
          ))}
        </div>
      </div>

      {swapsQuery.isLoading ? (
        <div className="py-4 text-xs text-[var(--muted-foreground)] flex items-center gap-2">
          <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          {t('common.loading')}
        </div>
      ) : swaps.length === 0 ? (
        <p className="text-xs text-[var(--muted-foreground)]">{t('attendance.shifts.swaps.empty')}</p>
      ) : (
        <div className="divide-y divide-[var(--border)]">
          {swaps.map((sw) => (
            <div key={sw.id} className="py-3 space-y-2 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="font-medium text-[var(--foreground)]">
                  {sw.requester_name || sw.requester_employee_id} ({sw.requester_work_date}) ↔{' '}
                  {sw.target_name || sw.target_employee_id} ({sw.target_work_date})
                </div>
                <span className="badge badge-neutral">
                  {t(`portal.myAttendance.swaps.statuses.${sw.status}`, { defaultValue: sw.status })}
                </span>
              </div>
              {sw.reason && <p className="text-[var(--muted-foreground)]">{sw.reason}</p>}
              {canManageShifts && sw.status === 'pending_manager' && (
                <div className="flex flex-col sm:flex-row gap-2 pt-1">
                  <input
                    type="text"
                    value={notesById[sw.id] ?? ''}
                    onChange={(e) => setNotesById((p) => ({ ...p, [sw.id]: e.target.value }))}
                    placeholder={t('approvals.reviewNotesPlaceholder')}
                    aria-label={t('approvals.reviewNotesPlaceholder')}
                    className="form-input flex-1"
                  />
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={rejectM.isPending || approveM.isPending}
                      onClick={() => rejectM.mutate({ id: sw.id, notes: notesById[sw.id] })}
                      className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50"
                    >
                      <XCircle className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('common.reject')}
                    </button>
                    <button
                      type="button"
                      disabled={approveM.isPending || rejectM.isPending}
                      onClick={() => approveM.mutate({ id: sw.id, notes: notesById[sw.id] })}
                      className="btn-primary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs bg-emerald-600 hover:bg-emerald-700 text-white disabled:opacity-50"
                    >
                      <CheckCircle className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('common.approve')}
                    </button>
                  </div>
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
