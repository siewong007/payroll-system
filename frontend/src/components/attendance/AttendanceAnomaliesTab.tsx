import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Check, Loader2, ShieldAlert, Smartphone, Trash2, Users } from 'lucide-react';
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
  const dismissFormId = useId();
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
      <div className="filter-bar flex flex-wrap items-end justify-between gap-3">
        <div className="grid grid-cols-2 w-full sm:w-auto sm:flex items-end gap-2.5 sm:gap-3">
          <label className="flex flex-col gap-1 min-w-0">
            <span className="form-label mb-0">
              {t('attendance.page.from')}
            </span>
            <input
              type="date"
              value={dateFrom || data.date_from}
              max={dateTo || data.date_to || today}
              onChange={(e) => setDateFrom(e.target.value)}
              className="form-input w-full min-w-0 max-w-full tabular-nums"
            />
          </label>
          <label className="flex flex-col gap-1 min-w-0">
            <span className="form-label mb-0">
              {t('attendance.page.to')}
            </span>
            <input
              type="date"
              value={dateTo || data.date_to}
              min={dateFrom || data.date_from}
              max={today}
              onChange={(e) => setDateTo(e.target.value)}
              className="form-input w-full min-w-0 max-w-full tabular-nums"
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
            className="btn-ghost"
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
          className="kpi-card !p-3.5 sm:!p-5 min-h-11 text-left hover:border-[var(--accent-1)]/50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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
          className="kpi-card !p-3.5 sm:!p-5 min-h-11 text-left hover:border-[var(--accent-1)]/50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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
        <div className="section-header flex items-center gap-2">
          <Smartphone className="w-4 h-4 text-red-500" aria-hidden="true" />
          <h3 className="section-title">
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
                      className="badge badge-danger"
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
            <table className="data-table">
              <thead>
                <tr>
                  <th>{t('common.date')}</th>
                  <th>{t('attendance.anomalies.deviceTag')}</th>
                  <th>{t('attendance.anomalies.employeesInvolved')}</th>
                </tr>
              </thead>
              <tbody>
                {data.shared_device_events.map((ev, idx) => (
                  <tr key={`${ev.local_date}-${ev.device_tag}-${idx}`}>
                    <td className="tabular-nums whitespace-nowrap">{ev.local_date}</td>
                    <td className="font-mono text-xs text-[var(--muted-foreground)]">
                      {ev.device_tag.slice(0, 18)}
                    </td>
                    <td>
                      <div className="flex flex-wrap gap-1.5">
                        {ev.employees.map((emp) => (
                          <span
                            key={emp.employee_id}
                            className="badge badge-danger"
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
        <div className="section-header flex items-center gap-2">
          <Users className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
          <h3 className="section-title">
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
                    <span className="badge badge-warning shrink-0 !text-[11px] tabular-nums">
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
                          className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                        >
                          {pair.employee_a_name}
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            onViewPairRecords(pair.employee_b_id, dateFrom || undefined, dateTo || undefined)
                          }
                          className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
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
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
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
            <table className="data-table">
              <thead>
                <tr>
                  <th>{t('attendance.anomalies.pairCol')}</th>
                  <th>{t('attendance.anomalies.pairedDaysCol')}</th>
                  <th>{t('attendance.anomalies.pairedCheckoutsCol')}</th>
                  <th>{t('attendance.anomalies.coLocatedCol')}</th>
                  <th>{t('attendance.anomalies.avgGapCol')}</th>
                  <th>{t('attendance.anomalies.lastDateCol')}</th>
                  {(onViewPairRecords || canManageAttendance) && (
                    <th className="text-right">{t('common.actions')}</th>
                  )}
                </tr>
              </thead>
              <tbody>
                {data.paired_checkins.map((pair) => (
                  <tr key={`${pair.employee_a_id}-${pair.employee_b_id}`}>
                    <td>
                      <div className="flex items-center gap-1.5 font-medium text-[var(--foreground)]">
                        <ShieldAlert className="w-3.5 h-3.5 text-amber-500 shrink-0" />
                        <span>
                          {pair.employee_a_name} ({pair.employee_a_number}) ↔ {pair.employee_b_name} ({pair.employee_b_number})
                        </span>
                      </div>
                    </td>
                    <td className="tabular-nums font-semibold">{pair.paired_days}</td>
                    <td className="tabular-nums">{pair.paired_checkout_days}</td>
                    <td className="tabular-nums">
                      {pair.co_located_days > 0 ? (
                        <span className="badge badge-warning">
                          {t('attendance.anomalies.coLocatedDays', { count: pair.co_located_days })}
                        </span>
                      ) : (
                        '—'
                      )}
                    </td>
                    <td className="tabular-nums">{pair.avg_gap_seconds}s</td>
                    <td className="tabular-nums">{pair.last_paired_date}</td>
                    {(onViewPairRecords || canManageAttendance) && (
                      <td className="text-right whitespace-nowrap space-x-1.5">
                        {onViewPairRecords && (
                          <>
                            <button
                              type="button"
                              onClick={() =>
                                onViewPairRecords(pair.employee_a_id, dateFrom || undefined, dateTo || undefined)
                              }
                              className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2 sm:!text-xs"
                            >
                              {pair.employee_a_number}
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                onViewPairRecords(pair.employee_b_id, dateFrom || undefined, dateTo || undefined)
                              }
                              className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2 sm:!text-xs"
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
                            className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2 sm:!text-xs"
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
        <div className="section-header flex items-center justify-between gap-2">
          <h3 className="section-title">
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
                    className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 rounded-lg shrink-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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
          onClose={() => {
            if (!createDismissalM.isPending) setDismissPair(null);
          }}
          title={t('attendance.anomalies.dismissals.modalTitle')}
          maxWidth="max-w-md"
          footer={
            <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
              <button
                type="button"
                disabled={createDismissalM.isPending}
                onClick={() => setDismissPair(null)}
                className="btn-secondary w-full sm:w-auto disabled:opacity-50"
              >
                {t('common.cancel')}
              </button>
              <button
                type="submit"
                form={dismissFormId}
                disabled={!dismissReason.trim() || createDismissalM.isPending}
                className="btn-primary w-full sm:w-auto disabled:opacity-50"
              >
                {createDismissalM.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
                {t('attendance.anomalies.dismissals.confirmButton')}
              </button>
            </div>
          }
        >
          <form
            id={dismissFormId}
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
          </form>
        </Modal>
      )}
    </div>
  );
}
