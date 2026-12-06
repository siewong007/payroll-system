import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Check, ShieldAlert, Smartphone, Trash2, Users } from 'lucide-react';
import {
  createAnomalyDismissal,
  deleteAnomalyDismissal,
  getAttendanceAnomalies,
  listAnomalyDismissals,
  type PairedCheckInCluster,
} from '@/api/attendance';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { usePermissions } from '@/hooks/usePermissions';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

interface AttendanceAnomaliesTabProps {
  today: string;
  onViewFlaggedRecords: () => void;
  onViewPairRecords?: (employeeId: string, dateFrom?: string, dateTo?: string) => void;
  onReviewDevices: () => void;
}

export function AttendanceAnomaliesTab({
  today,
  onViewFlaggedRecords,
  onViewPairRecords,
  onReviewDevices,
}: AttendanceAnomaliesTabProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManageAttendance = can('manage_attendance');
  const [dateFrom, setDateFrom] = useState('');
  const [dateTo, setDateTo] = useState('');
  const [dismissPair, setDismissPair] = useState<PairedCheckInCluster | null>(null);
  const [dismissReason, setDismissReason] = useState('');
  const [dismissValidDays, setDismissValidDays] = useState('90');
  const isDesktop = useMediaQuery('(min-width: 768px)', true);

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['attendance-anomalies', dateFrom, dateTo],
    queryFn: () =>
      getAttendanceAnomalies({
        ...(dateFrom ? { date_from: dateFrom } : {}),
        ...(dateTo ? { date_to: dateTo } : {}),
      }),
  });

  const dismissalsQuery = useQuery({
    queryKey: ['attendance-anomaly-dismissals'],
    queryFn: listAnomalyDismissals,
  });

  const createDismissalM = useMutation({
    mutationFn: () => {
      if (!dismissPair) throw new Error('no pair');
      return createAnomalyDismissal({
        employee_a_id: dismissPair.employee_a_id,
        employee_b_id: dismissPair.employee_b_id,
        reason: dismissReason.trim(),
        valid_days: Number.parseInt(dismissValidDays || '90', 10) || 90,
      });
    },
    onSuccess: () => {
      setDismissPair(null);
      setDismissReason('');
      setDismissValidDays('90');
      void queryClient.invalidateQueries({ queryKey: ['attendance-anomalies'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-anomaly-dismissals'] });
      toast.success(t('attendance.anomalies.dismissals.created'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const deleteDismissalM = useMutation({
    mutationFn: deleteAnomalyDismissal,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-anomalies'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-anomaly-dismissals'] });
      toast.success(t('attendance.anomalies.dismissals.deleted'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  if (isLoading) {
    return (
      <div className="space-y-4">
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} className="h-24 rounded-xl" />
          ))}
        </div>
        <Skeleton className="h-56 rounded-xl" />
      </div>
    );
  }

  if (isError || !data) {
    return (
      <EmptyState
        icon={AlertCircle}
        title={t('attendance.anomalies.loadFailed')}
        action={
          <button type="button" onClick={() => void refetch()} className="btn-primary">
            {t('common.retry')}
          </button>
        }
      />
    );
  }

  return (
    <div className="space-y-6">
      {/* Date range filter */}
      <div className="card p-4 flex flex-wrap items-end justify-between gap-3">
        <div className="grid grid-cols-2 w-full sm:w-auto sm:flex items-end gap-2.5 sm:gap-3">
          <label className="flex flex-col gap-1 min-w-0">
            <span className="text-xs font-medium text-gray-500 dark:text-slate-400">
              {t('attendance.page.from')}
            </span>
            <input
              type="date"
              value={dateFrom || data.date_from}
              max={dateTo || data.date_to || today}
              onChange={(e) => setDateFrom(e.target.value)}
              className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-9 !py-1 sm:text-xs"
            />
          </label>
          <label className="flex flex-col gap-1 min-w-0">
            <span className="text-xs font-medium text-gray-500 dark:text-slate-400">
              {t('attendance.page.to')}
            </span>
            <input
              type="date"
              value={dateTo || data.date_to}
              min={dateFrom || data.date_from}
              max={today}
              onChange={(e) => setDateTo(e.target.value)}
              className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-9 !py-1 sm:text-xs"
            />
          </label>
        </div>
        {(dateFrom || dateTo) && (
          <button
            type="button"
            onClick={() => {
              setDateFrom('');
              setDateTo('');
            }}
            className="min-h-11 sm:min-h-9 px-2 text-xs text-gray-500 dark:text-slate-400 hover:underline"
          >
            {t('common.clear')}
          </button>
        )}
      </div>

      {/* Summary KPIs */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 sm:gap-4">
        <button
          type="button"
          onClick={onViewFlaggedRecords}
          className="kpi-card !p-3.5 sm:!p-5 min-h-11 text-left hover:border-[var(--accent-1)]/50 transition-colors"
        >
          <p className="text-xs font-medium text-[var(--muted-foreground)]">
            {t('attendance.anomalies.flaggedRecords')}
          </p>
          <p className="mt-1 text-xl sm:text-2xl font-bold tabular-nums text-amber-600 dark:text-amber-400">
            {data.summary.flagged_records}
          </p>
        </button>

        <div className="kpi-card !p-3.5 sm:!p-5">
          <p className="text-xs font-medium text-[var(--muted-foreground)]">
            {t('attendance.anomalies.sharedDeviceIncidents')}
          </p>
          <p className="mt-1 text-xl sm:text-2xl font-bold tabular-nums text-red-600 dark:text-red-400">
            {data.summary.shared_device_incidents}
          </p>
        </div>

        <div className="kpi-card !p-3.5 sm:!p-5">
          <p className="text-xs font-medium text-[var(--muted-foreground)]">
            {t('attendance.anomalies.pairedClusters')}
          </p>
          <p className="mt-1 text-xl sm:text-2xl font-bold tabular-nums text-[var(--accent-1)]">
            {data.summary.paired_clusters}
          </p>
        </div>

        <button
          type="button"
          onClick={onReviewDevices}
          className="kpi-card !p-3.5 sm:!p-5 min-h-11 text-left hover:border-[var(--accent-1)]/50 transition-colors"
        >
          <p className="text-xs font-medium text-[var(--muted-foreground)]">
            {t('attendance.anomalies.pendingDevices')}
          </p>
          <p className="mt-1 text-xl sm:text-2xl font-bold tabular-nums text-sky-600 dark:text-sky-400">
            {data.summary.pending_devices}
          </p>
        </button>
      </div>

      {/* Shared Devices / Same Browser */}
      <div className="card !p-0 overflow-hidden">
        <div className="px-5 py-3.5 border-b border-[var(--border)] flex items-center gap-2">
          <Smartphone className="w-4 h-4 text-red-500" aria-hidden="true" />
          <h3 className="font-semibold text-[var(--foreground)]">
            {t('attendance.anomalies.sharedDeviceHeading')}
          </h3>
        </div>
        {data.shared_device_events.length === 0 ? (
          <div className="p-6 text-sm text-[var(--muted-foreground)]">
            {t('attendance.anomalies.noSharedDevice')}
          </div>
        ) : !isDesktop ? (
          <div className="divide-y divide-[var(--border)]">
            {data.shared_device_events.map((ev, idx) => (
              <div key={`${ev.local_date}-${ev.device_tag}-${idx}`} className="p-4 space-y-2">
                <div className="flex items-center justify-between gap-2 text-xs">
                  <span className="font-medium text-[var(--foreground)] tabular-nums">{ev.local_date}</span>
                  <span className="font-mono text-[var(--muted-foreground)]">{ev.device_tag.slice(0, 18)}</span>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {ev.employees.map((emp) => (
                    <span
                      key={emp.employee_id}
                      className="inline-flex items-center gap-1 rounded-full bg-red-50 dark:bg-red-500/15 text-red-700 dark:text-red-300 px-2.5 py-0.5 text-xs font-medium"
                    >
                      {emp.full_name} ({emp.employee_number})
                    </span>
                  ))}
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-[var(--border)] text-left text-xs font-semibold text-[var(--muted-foreground)]">
                  <th className="px-5 py-2.5">{t('common.date')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.deviceTag')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.employeesInvolved')}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border)]">
                {data.shared_device_events.map((ev, idx) => (
                  <tr key={`${ev.local_date}-${ev.device_tag}-${idx}`}>
                    <td className="px-5 py-3 tabular-nums whitespace-nowrap">{ev.local_date}</td>
                    <td className="px-5 py-3 font-mono text-xs text-[var(--muted-foreground)]">
                      {ev.device_tag.slice(0, 18)}
                    </td>
                    <td className="px-5 py-3">
                      <div className="flex flex-wrap gap-1.5">
                        {ev.employees.map((emp) => (
                          <span
                            key={emp.employee_id}
                            className="inline-flex items-center gap-1 rounded-full bg-red-50 dark:bg-red-500/15 text-red-700 dark:text-red-300 px-2.5 py-0.5 text-xs font-medium"
                          >
                            {emp.full_name} ({emp.employee_number})
                          </span>
                        ))}
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Paired Co-Check-In Clusters */}
      <div className="card !p-0 overflow-hidden">
        <div className="px-5 py-3.5 border-b border-[var(--border)] flex items-center gap-2">
          <Users className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
          <h3 className="font-semibold text-[var(--foreground)]">
            {t('attendance.anomalies.pairedHeading')}
          </h3>
        </div>
        {data.paired_checkins.length === 0 ? (
          <div className="p-6 text-sm text-[var(--muted-foreground)]">
            {t('attendance.anomalies.noPairedClusters')}
          </div>
        ) : !isDesktop ? (
          <div className="divide-y divide-[var(--border)]">
            {data.paired_checkins.map((pair) => (
              <div key={`${pair.employee_a_id}-${pair.employee_b_id}`} className="p-4 space-y-2">
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-start gap-1.5 text-sm font-medium text-[var(--foreground)]">
                    <ShieldAlert className="w-4 h-4 text-amber-500 shrink-0 mt-0.5" aria-hidden="true" />
                    <span className="break-words">
                      {pair.employee_a_name} ({pair.employee_a_number}) ↔ {pair.employee_b_name} ({pair.employee_b_number})
                    </span>
                  </div>
                  {pair.co_located_days > 0 && (
                    <span className="shrink-0 rounded-full bg-amber-50 dark:bg-amber-500/15 px-2 py-0.5 text-[11px] font-medium text-amber-700 dark:text-amber-300 tabular-nums">
                      {t('attendance.anomalies.coLocatedDays', { count: pair.co_located_days })}
                    </span>
                  )}
                </div>
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-xs text-[var(--muted-foreground)]">
                  <div>
                    <span className="block">{t('attendance.anomalies.pairedDaysCol')}</span>
                    <span className="font-semibold text-[var(--foreground)] tabular-nums">{pair.paired_days}</span>
                  </div>
                  <div>
                    <span className="block">{t('attendance.anomalies.pairedCheckoutsCol')}</span>
                    <span className="font-semibold text-[var(--foreground)] tabular-nums">{pair.paired_checkout_days}</span>
                  </div>
                  <div>
                    <span className="block">{t('attendance.anomalies.avgGapCol')}</span>
                    <span className="font-semibold text-[var(--foreground)] tabular-nums">{pair.avg_gap_seconds}s</span>
                  </div>
                  <div>
                    <span className="block">{t('attendance.anomalies.lastDateCol')}</span>
                    <span className="font-semibold text-[var(--foreground)] tabular-nums">{pair.last_paired_date}</span>
                  </div>
                </div>
                {(onViewPairRecords || canManageAttendance) && (
                  <div className="flex flex-wrap gap-2 pt-1">
                    {onViewPairRecords && (
                      <>
                        <button
                          type="button"
                          onClick={() =>
                            onViewPairRecords(pair.employee_a_id, dateFrom || undefined, dateTo || undefined)
                          }
                          className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs"
                        >
                          {pair.employee_a_name}
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            onViewPairRecords(pair.employee_b_id, dateFrom || undefined, dateTo || undefined)
                          }
                          className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs"
                        >
                          {pair.employee_b_name}
                        </button>
                      </>
                    )}
                    {canManageAttendance && (
                      <button
                        type="button"
                        onClick={() => {
                          setDismissPair(pair);
                          setDismissReason('');
                          setDismissValidDays('90');
                        }}
                        className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs"
                      >
                        <Check className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('attendance.anomalies.dismissals.dismissPair')}
                      </button>
                    )}
                  </div>
                )}
              </div>
            ))}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-[var(--border)] text-left text-xs font-semibold text-[var(--muted-foreground)]">
                  <th className="px-5 py-2.5">{t('attendance.anomalies.pairCol')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.pairedDaysCol')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.pairedCheckoutsCol')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.coLocatedCol')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.avgGapCol')}</th>
                  <th className="px-5 py-2.5">{t('attendance.anomalies.lastDateCol')}</th>
                  {(onViewPairRecords || canManageAttendance) && (
                    <th className="px-5 py-2.5 text-right">{t('common.actions')}</th>
                  )}
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border)]">
                {data.paired_checkins.map((pair) => (
                  <tr key={`${pair.employee_a_id}-${pair.employee_b_id}`}>
                    <td className="px-5 py-3">
                      <div className="flex items-center gap-1.5 font-medium text-[var(--foreground)]">
                        <ShieldAlert className="w-3.5 h-3.5 text-amber-500 shrink-0" />
                        <span>
                          {pair.employee_a_name} ({pair.employee_a_number}) ↔ {pair.employee_b_name} ({pair.employee_b_number})
                        </span>
                      </div>
                    </td>
                    <td className="px-5 py-3 tabular-nums font-semibold">{pair.paired_days}</td>
                    <td className="px-5 py-3 tabular-nums">{pair.paired_checkout_days}</td>
                    <td className="px-5 py-3 tabular-nums">
                      {pair.co_located_days > 0 ? (
                        <span className="inline-flex items-center rounded-full bg-amber-50 dark:bg-amber-500/15 px-2 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300">
                          {t('attendance.anomalies.coLocatedDays', { count: pair.co_located_days })}
                        </span>
                      ) : (
                        '—'
                      )}
                    </td>
                    <td className="px-5 py-3 tabular-nums">{pair.avg_gap_seconds}s</td>
                    <td className="px-5 py-3 tabular-nums">{pair.last_paired_date}</td>
                    {(onViewPairRecords || canManageAttendance) && (
                      <td className="px-5 py-3 text-right whitespace-nowrap space-x-1.5">
                        {onViewPairRecords && (
                          <>
                            <button
                              type="button"
                              onClick={() =>
                                onViewPairRecords(pair.employee_a_id, dateFrom || undefined, dateTo || undefined)
                              }
                              className="btn-secondary !min-h-8 !py-1 !px-2 !text-xs"
                            >
                              {pair.employee_a_number}
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                onViewPairRecords(pair.employee_b_id, dateFrom || undefined, dateTo || undefined)
                              }
                              className="btn-secondary !min-h-8 !py-1 !px-2 !text-xs"
                            >
                              {pair.employee_b_number}
                            </button>
                          </>
                        )}
                        {canManageAttendance && (
                          <button
                            type="button"
                            onClick={() => {
                              setDismissPair(pair);
                              setDismissReason('');
                              setDismissValidDays('90');
                            }}
                            className="btn-secondary !min-h-8 !py-1 !px-2 !text-xs"
                          >
                            <Check className="w-3.5 h-3.5" aria-hidden="true" />
                            {t('attendance.anomalies.dismissals.dismissPair')}
                          </button>
                        )}
                      </td>
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Active Carpool / Pair Dismissals */}
      <div className="card !p-0 overflow-hidden">
        <div className="px-5 py-3.5 border-b border-[var(--border)] flex items-center justify-between gap-2">
          <h3 className="font-semibold text-[var(--foreground)] text-sm">
            {t('attendance.anomalies.dismissals.activeHeading')}
          </h3>
        </div>
        {(dismissalsQuery.data ?? []).length === 0 ? (
          <div className="p-5 text-xs text-[var(--muted-foreground)]">
            {t('attendance.anomalies.dismissals.empty')}
          </div>
        ) : (
          <div className="divide-y divide-[var(--border)]">
            {(dismissalsQuery.data ?? []).map((dis) => (
              <div key={dis.id} className="px-5 py-3 flex items-center justify-between gap-3 text-xs">
                <div className="space-y-0.5 min-w-0">
                  <div className="font-medium text-[var(--foreground)]">
                    {dis.employee_a_name || dis.employee_a_id} ↔{' '}
                    {dis.employee_b_name || dis.employee_b_id}
                  </div>
                  <div className="text-[var(--muted-foreground)]">
                    {dis.reason} ·{' '}
                    {t('attendance.anomalies.dismissals.expiresOn', {
                      date: formatDate(dis.expires_at),
                    })}
                  </div>
                </div>
                {canManageAttendance && (
                  <button
                    type="button"
                    disabled={deleteDismissalM.isPending}
                    onClick={() => deleteDismissalM.mutate(dis.id)}
                    aria-label={t('common.delete')}
                    className="p-1.5 text-red-500 hover:bg-red-50 dark:hover:bg-red-500/15 rounded shrink-0"
                  >
                    <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      {dismissPair && (
        <Modal
          open
          onClose={() => setDismissPair(null)}
          title={t('attendance.anomalies.dismissals.modalTitle')}
          maxWidth="max-w-md"
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (!dismissReason.trim()) return;
              createDismissalM.mutate();
            }}
            className="space-y-4"
          >
            <p className="text-xs text-[var(--muted-foreground)]">
              {dismissPair.employee_a_name} ({dismissPair.employee_a_number}) ↔{' '}
              {dismissPair.employee_b_name} ({dismissPair.employee_b_number})
            </p>
            <FormField label={t('common.reason')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  maxLength={255}
                  value={dismissReason}
                  onChange={(e) => setDismissReason(e.target.value)}
                  placeholder={t('attendance.anomalies.dismissals.reasonPlaceholder')}
                  required
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('attendance.anomalies.dismissals.validDays')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min={1}
                  max={365}
                  value={dismissValidDays}
                  onChange={(e) => setDismissValidDays(e.target.value)}
                  required
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setDismissPair(null)}
                className="btn-secondary text-xs"
              >
                {t('common.cancel')}
              </button>
              <button
                type="submit"
                disabled={!dismissReason.trim() || createDismissalM.isPending}
                className="btn-primary text-xs"
              >
                {t('attendance.anomalies.dismissals.confirmButton')}
              </button>
            </div>
          </form>
        </Modal>
      )}
    </div>
  );
}
