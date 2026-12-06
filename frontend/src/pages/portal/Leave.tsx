import { useMemo, useState } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation, Trans } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Plus, ArrowLeft, Paperclip, ExternalLink, X, Calendar, AlertTriangle, Download, Trash2, Loader2 } from 'lucide-react';
import { getLeaveBalances, getLeaveRequests, getLeaveTypes, cancelLeaveRequest, deleteLeaveRequest, getMyProfile, exportLeaveIcs } from '@/api/portal';
import { useAuth } from '@/context/AuthContext';
import { runBulk, summarizeBulkFailure } from '@/lib/bulk';
import { formatDate, getErrorMessage } from '@/lib/utils';
import { AttachmentLink, AttachmentPreview } from '@/components/ui/AttachmentPreview';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import type { Employee, LeaveBalance, LeaveRequest } from '@/types';
import { ApplyLeaveForm } from './ApplyLeaveForm';
import { canCancelLeave, canDeleteLeave, getLeaveEligibility } from './leaveUtils';

const statusBadge = (status: string, t: TFunction) => {
  const cls: Record<string, string> = {
    pending: 'badge-pending', approved: 'badge-approved',
    rejected: 'badge-rejected', cancelled: 'badge-cancelled',
  };
  return (
    <span className={`badge ${cls[status] || 'badge-draft'}`}>
      {t(`enums.requestStatus.${status}`, { defaultValue: status })}
    </span>
  );
};

function getBalanceColumns(
  profile: Employee | undefined,
  t: TFunction,
): Column<LeaveBalance>[] {
  return [
    { key: 'type', primary: true, header: t('portal.leave.cols.type'), render: (b) => <span className="font-semibold text-gray-900 dark:text-slate-100">{b.leave_type_name}</span> },
    {
      key: 'status', primary: true, header: t('portal.leave.cols.statusRemarks'), render: (b) => {
        const elig = getLeaveEligibility(b.leave_type_name, profile);
        if (!elig.eligible) {
          return (
            <span className="inline-flex items-center gap-1.5 text-amber-600 dark:text-amber-400 text-sm">
              <AlertTriangle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              {elig.reason}
            </span>
          );
        }
        const balance = Number(b.entitled_days) + Number(b.available_carried_forward ?? b.carried_forward) - Number(b.taken_days) - Number(b.pending_days);
        return (
          <span className="text-gray-600 dark:text-slate-300 text-sm">
            <Trans
              i18nKey="portal.leave.hasDays"
              values={{ count: balance, type: b.leave_type_name }}
              components={{ strong: <strong /> }}
            />
            {b.carry_forward_expires_at && Number(b.available_carried_forward ?? b.carried_forward) > 0 && (
              <span className="ms-2 inline-flex items-center rounded-full bg-amber-50 dark:bg-amber-500/15 px-2 py-0.5 text-[11px] font-medium text-amber-700 dark:text-amber-300 tabular-nums">
                {t('portal.leave.carryForwardExpiresOn', { date: formatDate(b.carry_forward_expires_at) })}
              </span>
            )}
          </span>
        );
      },
    },
    {
      key: 'entitled', header: t('portal.leave.cols.entitled'), align: 'center', render: (b) => {
        const elig = getLeaveEligibility(b.leave_type_name, profile);
        return elig.eligible ? <span className="tabular-nums">{Number(b.entitled_days)}</span> : <span className="text-gray-400 dark:text-slate-500">—</span>;
      },
    },
    {
      key: 'taken', header: t('portal.leave.cols.taken'), align: 'center', render: (b) => {
        const elig = getLeaveEligibility(b.leave_type_name, profile);
        return elig.eligible ? <span className="tabular-nums">{Number(b.taken_days)}</span> : <span className="text-gray-400 dark:text-slate-500">—</span>;
      },
    },
    {
      key: 'pending', header: t('portal.leave.cols.pending'), align: 'center', render: (b) => {
        const elig = getLeaveEligibility(b.leave_type_name, profile);
        if (!elig.eligible) return <span className="text-gray-400 dark:text-slate-500">—</span>;
        return <span className={`tabular-nums ${Number(b.pending_days) > 0 ? 'text-amber-600 dark:text-amber-400' : ''}`}>{Number(b.pending_days)}</span>;
      },
    },
    {
      key: 'balance', primary: true, header: t('portal.leave.cols.balance'), align: 'center', render: (b) => {
        const elig = getLeaveEligibility(b.leave_type_name, profile);
        if (!elig.eligible) return <span className="text-gray-400 dark:text-slate-500">—</span>;
        const balance = Number(b.entitled_days) + Number(b.available_carried_forward ?? b.carried_forward) - Number(b.taken_days) - Number(b.pending_days);
        return <span className={`font-bold tabular-nums ${balance > 0 ? 'text-emerald-600 dark:text-emerald-400' : balance < 0 ? 'text-red-600 dark:text-red-400' : 'text-gray-600 dark:text-slate-300'}`}>{balance}</span>;
      },
    },
  ];
}

const getRequestColumns = (
  t: TFunction,
): Column<LeaveRequest>[] => [
  { key: 'type', primary: true, header: t('portal.leave.cols.type'), render: (r) => <span className="font-semibold text-gray-900 dark:text-slate-100">{r.leave_type_name}</span> },
  {
    key: 'period', primary: true, header: t('portal.leave.cols.period'), render: (r) => (
      <span className="text-gray-600 dark:text-slate-300 tabular-nums whitespace-nowrap">{formatDate(r.start_date)} – {formatDate(r.end_date)}</span>
    ),
  },
  {
    key: 'days', primary: true, header: t('portal.leave.cols.days'), align: 'center', render: (r) => (
      <span className="inline-flex items-center gap-1 tabular-nums">
        <span>{Number(r.days)}</span>
        {r.half_day_session && (
          <span className="rounded bg-blue-50 dark:bg-blue-500/15 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-blue-700 dark:text-blue-300">
            {t(`portal.leave.session_${r.half_day_session}`)}
          </span>
        )}
      </span>
    ),
  },
  {
    key: 'reason', header: t('common.reason'), render: (r) => (
      <div className="min-w-0 max-w-[180px]">
        <span className="text-gray-500 dark:text-slate-400 truncate block">{r.reason || '—'}</span>
        {r.review_notes && (
          <p className="text-xs text-amber-600 dark:text-amber-400 truncate mt-0.5">{r.review_notes}</p>
        )}
      </div>
    ),
  },
  {
    key: 'attachment', header: t('common.attachment'), render: (r) => (
      r.attachment_url ? (
        r.attachment_url.startsWith('blob:') ? (
          <span className="inline-flex items-center gap-1 text-red-500 dark:text-red-400 text-sm">
            <Paperclip className="w-3 h-3" aria-hidden="true" />
            <span className="truncate max-w-[100px]">{t('common.unavailable')}</span>
          </span>
        ) : (
          <span onClick={(e) => e.stopPropagation()}>
            <AttachmentLink url={r.attachment_url}
              className="min-h-11 sm:min-h-0 inline-flex items-center gap-1 text-gray-900 dark:text-slate-100 hover:underline text-sm">
              <Paperclip className="w-3 h-3 shrink-0" aria-hidden="true" />
              <span className="truncate max-w-[140px]">{r.attachment_name || t('common.view')}</span>
              <ExternalLink className="w-3 h-3 shrink-0" aria-hidden="true" />
            </AttachmentLink>
          </span>
        )
      ) : <span className="text-gray-400 dark:text-slate-500">—</span>
    ),
  },
  { key: 'status', primary: true, header: t('common.status'), align: 'center', render: (r) => statusBadge(r.status, t) },
];


export function Leave() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const hasEmployee = Boolean(user?.employee_id);
  const confirmDialog = useConfirm();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [tab, setTab] = useState<'balances' | 'requests'>('balances');
  const [showApply, setShowApply] = useState(false);
  const [selectedLeaveIds, setSelectedLeaveIds] = useState<string[]>([]);
  const [bulkError, setBulkError] = useState('');
  const [exportingIcs, setExportingIcs] = useState(false);
  const [exportError, setExportError] = useState('');

  const { data: profile } = useQuery({
    queryKey: ['my-profile'],
    queryFn: getMyProfile,
    enabled: hasEmployee,
  });

  const currentYear = new Date().getFullYear();
  const {
    data: balances,
    isLoading: loadingBalances,
    isError: balancesError,
    error: balancesErr,
    refetch: refetchBalances,
  } = useQuery({
    queryKey: ['leave-balances', currentYear],
    queryFn: () => getLeaveBalances(currentYear),
    enabled: hasEmployee,
  });

  const {
    data: requests,
    isLoading: loadingRequests,
    isError: requestsError,
    error: requestsErr,
    refetch: refetchRequests,
  } = useQuery({
    queryKey: ['leave-requests'],
    queryFn: getLeaveRequests,
    enabled: hasEmployee,
  });

  const {
    data: leaveTypes,
    isLoading: loadingLeaveTypes,
    isError: leaveTypesError,
    refetch: refetchLeaveTypes,
  } = useQuery({
    queryKey: ['leave-types'],
    queryFn: getLeaveTypes,
    enabled: hasEmployee,
  });

  const cancelMutation = useMutation({
    mutationFn: cancelLeaveRequest,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['leave-requests'] });
      queryClient.invalidateQueries({ queryKey: ['leave-balances'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('portal.leave.bulkCancelFailed'))),
  });

  const deleteMutation = useMutation({
    mutationFn: deleteLeaveRequest,
    onSuccess: (_data, deletedId) => {
      setSelectedLeaveIds((prev) => prev.filter((id) => id !== deletedId));
      queryClient.invalidateQueries({ queryKey: ['leave-requests'] });
      queryClient.invalidateQueries({ queryKey: ['leave-balances'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('portal.leave.bulkDeleteFailed'))),
  });

  const refreshLeave = () => {
    queryClient.invalidateQueries({ queryKey: ['leave-requests'] });
    queryClient.invalidateQueries({ queryKey: ['leave-balances'] });
  };

  // Partial failure is an outcome, not an exception: the refetch runs whatever
  // happens and only the requests that failed stay selected, so a retry hits
  // exactly those. `Promise.all` used to short-circuit on the first rejection,
  // leaving the balances stale and no error rendered anywhere.
  const bulkCancelMutation = useMutation({
    mutationFn: (ids: string[]) => runBulk(ids, cancelLeaveRequest),
    onSuccess: (outcome) => {
      setSelectedLeaveIds(outcome.failed.map((failure) => failure.id));
      setBulkError(summarizeBulkFailure(outcome, 'cancelled'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('portal.leave.bulkCancelFailed'))),
    onSettled: refreshLeave,
  });

  const bulkDeleteMutation = useMutation({
    mutationFn: (ids: string[]) => runBulk(ids, deleteLeaveRequest),
    onSuccess: (outcome) => {
      setSelectedLeaveIds(outcome.failed.map((failure) => failure.id));
      setBulkError(summarizeBulkFailure(outcome, 'deleted'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('portal.leave.bulkDeleteFailed'))),
    onSettled: refreshLeave,
  });

  const selectedLeaveRequests = (requests ?? []).filter((request) => selectedLeaveIds.includes(request.id));
  const selectedCancelableLeaveIds = selectedLeaveRequests.filter(canCancelLeave).map((request) => request.id);
  const selectedDeletableLeaveIds = selectedLeaveRequests.filter(canDeleteLeave).map((request) => request.id);

  const balanceColumns = useMemo(() => getBalanceColumns(profile, t), [profile, t]);
  const requestColumns = useMemo(() => getRequestColumns(t), [t]);

  if (!hasEmployee) {
    return (
      <div className="space-y-6">
        <PageHeader className="mb-0" title={t('portal.leave.title')} subtitle={t('portal.leave.subtitle')} />
        <div className="card">
          <EmptyState icon={Calendar} title={t('attendance.scan.noEmployeeProfile')} />
        </div>
      </div>
    );
  }

  if (loadingBalances) {
    return (
      <div className="space-y-6" role="status" aria-busy="true" aria-label={t('common.loading')}>
        <PageHeader className="mb-0" title={t('portal.leave.title')} subtitle={t('portal.leave.subtitle')} />
        <Skeleton className="h-10 w-64 rounded-lg" />
        <div className="card space-y-3">
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} className="h-12 w-full rounded-lg" />
          ))}
        </div>
      </div>
    );
  }

  if (balancesError || requestsError) {
    return (
      <div className="space-y-6">
        <PageHeader className="mb-0" title={t('portal.leave.title')} subtitle={t('portal.leave.subtitle')} />
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('portal.leave.loadFailed')}
            description={getErrorMessage(balancesErr || requestsErr, t('portal.leave.loadFailed'))}
            action={
              <button
                type="button"
                onClick={() => {
                  void refetchBalances();
                  void refetchRequests();
                }}
                className="btn-primary"
              >
                {t('common.retry')}
              </button>
            }
          />
        </div>
      </div>
    );
  }

  if (showApply) {
    if (loadingLeaveTypes) {
      return (
        <div className="space-y-6" role="status" aria-busy="true" aria-label={t('common.loading')}>
          <div className="flex items-center gap-3 sm:gap-4">
            <button type="button" onClick={() => setShowApply(false)} aria-label={t('common.goBack')} className="btn-secondary min-h-11 min-w-11 !px-3 !py-2 shrink-0">
              <ArrowLeft className="w-4 h-4" aria-hidden="true" />
            </button>
            <PageHeader className="mb-0 flex-1 min-w-0" title={t('portal.leave.apply')} subtitle={t('portal.leave.applySubtitle')} />
          </div>
          <div className="card p-6 space-y-4">
            <Skeleton className="h-6 w-48" />
            <Skeleton className="h-11 w-full max-w-md" />
            <Skeleton className="h-32 w-full" />
          </div>
        </div>
      );
    }
    if (leaveTypesError || !leaveTypes) {
      return (
        <div className="space-y-6">
          <div className="flex items-center gap-3 sm:gap-4">
            <button type="button" onClick={() => setShowApply(false)} aria-label={t('common.goBack')} className="btn-secondary min-h-11 min-w-11 !px-3 !py-2 shrink-0">
              <ArrowLeft className="w-4 h-4" aria-hidden="true" />
            </button>
            <PageHeader className="mb-0 flex-1 min-w-0" title={t('portal.leave.apply')} subtitle={t('portal.leave.applySubtitle')} />
          </div>
          <div role="alert" className="card space-y-4 border-red-200 dark:border-red-500/30">
            <p className="text-sm text-red-700 dark:text-red-300">{t('portal.leave.typesLoadFailed')}</p>
            <div className="flex flex-wrap gap-2">
              <button type="button" onClick={() => void refetchLeaveTypes()} className="btn-primary">
                {t('common.retry')}
              </button>
              <button type="button" onClick={() => setShowApply(false)} className="btn-secondary">
                {t('common.goBack')}
              </button>
            </div>
          </div>
        </div>
      );
    }
    return (
      <ApplyLeaveForm
        leaveTypes={leaveTypes}
        balances={balances ?? []}
        profile={profile}
        onClose={() => setShowApply(false)}
      />
    );
  }

  return (
    <div className="space-y-6">
      <PageHeader
        className="mb-0"
        title={t('portal.leave.title')}
        subtitle={t('portal.leave.subtitle')}
        actions={
          <div className="flex flex-wrap sm:flex-row gap-2 w-full sm:w-auto">
            <button type="button" onClick={() => setShowApply(true)} className="btn-primary flex-1 sm:flex-initial">
              <Plus className="w-4 h-4" aria-hidden="true" /> {t('portal.leave.apply')}
            </button>
            <button
              type="button"
              disabled={exportingIcs}
              onClick={async () => {
                setExportError('');
                setExportingIcs(true);
                try {
                  await exportLeaveIcs();
                } catch (err) {
                  setExportError(getErrorMessage(err, t('portal.leave.exportFailed')));
                } finally {
                  setExportingIcs(false);
                }
              }}
              className="btn-secondary shrink-0"
            >
              {exportingIcs ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Download className="w-4 h-4" aria-hidden="true" />
              )}
              {exportingIcs ? t('common.loading') : t('portal.leave.exportIcs')}
            </button>
          </div>
        }
      />

      {exportError && (
        <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-100 dark:border-red-500/30 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-xl">
          {exportError}
        </div>
      )}

      {/* Tabs */}
      <div
        role="tablist"
        aria-label={t('portal.leave.title')}
        className="flex gap-1 border-b border-gray-200 dark:border-slate-800 overflow-x-auto scrollbar-thin"
      >
        {[
          { key: 'balances' as const, label: t('portal.leave.tabs.balances') },
          { key: 'requests' as const, label: t('portal.leave.tabs.requests') },
        ].map((item) => (
          <button
            key={item.key}
            role="tab"
            type="button"
            aria-selected={tab === item.key}
            onClick={() => setTab(item.key)}
            className={`min-h-11 sm:min-h-10 px-4 py-2.5 text-sm font-medium border-b-2 whitespace-nowrap transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
              tab === item.key
                ? 'border-[var(--accent-1)] text-gray-900 dark:text-white'
                : 'border-transparent text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      {/* Compact mobile balance strip when viewing requests */}
      {tab === 'requests' && (balances ?? []).length > 0 && (
        <div className="md:hidden flex items-center gap-2 overflow-x-auto pb-1 scrollbar-thin">
          {(balances ?? [])
            .filter((b) => getLeaveEligibility(b.leave_type_name, profile).eligible)
            .map((b) => {
              const bal = Number(b.entitled_days) + Number(b.available_carried_forward ?? b.carried_forward) - Number(b.taken_days) - Number(b.pending_days);
              return (
                <div
                  key={b.id}
                  className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--card)] px-3 py-1.5 text-xs flex items-center gap-1.5"
                >
                  <span className="text-[var(--muted-foreground)]">{b.leave_type_name}</span>
                  <span className={`font-bold tabular-nums ${bal > 0 ? 'text-emerald-600 dark:text-emerald-400' : 'text-[var(--foreground)]'}`}>
                    {bal}
                  </span>
                </div>
              );
            })}
        </div>
      )}

      {tab === 'balances' ? (
        <DataTable
          columns={balanceColumns}
          data={balances ?? []}
          perPage={10}
          emptyMessage={t('portal.leave.emptyBalances')}
          emptyAction={
            <button type="button" onClick={() => setShowApply(true)} className="btn-primary">
              <Plus className="w-4 h-4" aria-hidden="true" /> {t('portal.leave.apply')}
            </button>
          }
          summaryTitle={(b) => t('portal.leave.balanceSummaryTitle', { type: b.leave_type_name })}
          renderSummary={(b) => {
            const balance = Number(b.entitled_days) + Number(b.available_carried_forward ?? b.carried_forward) - Number(b.taken_days) - Number(b.pending_days);
            return (
              <div className="grid grid-cols-2 gap-4">
                <SummaryField label={t('portal.leave.cols.type')} value={b.leave_type_name} />
                <SummaryField label={t('common.year')} value={String(b.year)} />
                <SummaryField label={t('portal.leave.cols.entitled')} value={String(Number(b.entitled_days))} />
                <SummaryField label={t('portal.leave.cols.carriedForward')} value={String(Number(b.available_carried_forward ?? b.carried_forward))} />
                <SummaryField label={t('portal.leave.cols.taken')} value={String(Number(b.taken_days))} />
                <SummaryField label={t('portal.leave.cols.pending')} value={String(Number(b.pending_days))} />
                <div className="col-span-2 pt-2 border-t border-gray-100 dark:border-slate-800">
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('portal.leave.cols.balance')}</p>
                  <p className={`text-lg font-bold tabular-nums mt-0.5 ${balance > 0 ? 'text-emerald-600 dark:text-emerald-400' : balance < 0 ? 'text-red-600 dark:text-red-400' : 'text-gray-600 dark:text-slate-300'}`}>
                    {t('portal.leave.days', { count: balance })}
                  </p>
                </div>
              </div>
            );
          }}
        />
      ) : (
        <div className="space-y-3">
          {selectedLeaveIds.length > 0 && (
            <div className="space-y-2">
              <div className="flex flex-col gap-2 rounded-xl border border-gray-200 dark:border-slate-800 bg-white dark:bg-slate-900 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                <span className="text-sm font-medium text-gray-700 dark:text-slate-200 tabular-nums">{t('common.selected', { count: selectedLeaveIds.length })}</span>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.leave.bulkCancelConfirm', { count: selectedCancelableLeaveIds.length }),
                        confirmLabel: t('common.cancelSelected'),
                        variant: 'warning',
                      });
                      if (ok) {
                        setBulkError('');
                        bulkCancelMutation.mutate(selectedCancelableLeaveIds);
                      }
                    }}
                    disabled={selectedCancelableLeaveIds.length === 0 || bulkCancelMutation.isPending}
                    className="btn-secondary min-h-11 sm:!py-2 text-sm disabled:opacity-50"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                    {bulkCancelMutation.isPending ? t('common.cancelling') : t('common.cancelSelected')}
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.leave.bulkDeleteConfirm', { count: selectedDeletableLeaveIds.length }),
                        variant: 'danger',
                      });
                      if (ok) {
                        setBulkError('');
                        bulkDeleteMutation.mutate(selectedDeletableLeaveIds);
                      }
                    }}
                    disabled={selectedDeletableLeaveIds.length === 0 || bulkDeleteMutation.isPending}
                    className="btn-secondary min-h-11 sm:!py-2 text-sm text-red-600 dark:text-red-400 hover:!bg-red-50 dark:hover:!bg-red-500/10 disabled:opacity-50"
                  >
                    <Trash2 className="w-4 h-4" aria-hidden="true" />
                    {bulkDeleteMutation.isPending ? t('common.deleting') : t('common.deleteSelected')}
                  </button>
                </div>
              </div>
              {bulkError && (
                <div role="alert" className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-3 py-2 text-sm text-red-700 dark:text-red-300">
                  {bulkError}
                </div>
              )}
            </div>
          )}
          <DataTable
            columns={requestColumns}
            data={requests ?? []}
            isLoading={loadingRequests}
            perPage={10}
            mobileActionsLayout="footer"
            emptyMessage={t('portal.leave.emptyRequests')}
            emptyIcon={<Calendar className="w-10 h-10 opacity-40" aria-hidden="true" />}
            emptyAction={
              <button type="button" onClick={() => setShowApply(true)} className="btn-primary">
                <Plus className="w-4 h-4" aria-hidden="true" /> {t('portal.leave.apply')}
              </button>
            }
            selectable
            selectedRowKeys={selectedLeaveIds}
            onSelectedRowKeysChange={setSelectedLeaveIds}
            rowKey={(request) => request.id}
            summaryTitle={(r) => t('portal.leave.requestSummaryTitle', { type: r.leave_type_name })}
            renderSummary={(r) => (
            <div className="space-y-5">
              {/* Header */}
              <div className="flex items-start justify-between gap-3">
                <span className="font-semibold text-lg text-gray-900 dark:text-slate-100 min-w-0 break-words">{r.leave_type_name}</span>
                <span className="shrink-0">{statusBadge(r.status, t)}</span>
              </div>

              {/* Details */}
              <div className="grid grid-cols-2 gap-4 bg-gray-50 dark:bg-slate-800/70 rounded-lg p-4">
                <SummaryField label={t('portal.leave.fields.startDate')} value={formatDate(r.start_date)} />
                <SummaryField label={t('portal.leave.fields.endDate')} value={formatDate(r.end_date)} />
                <SummaryField label={t('portal.leave.fields.duration')} value={t('portal.leave.days', { count: Number(r.days) })} />
                <SummaryField label={t('portal.leave.fields.submitted')} value={formatDate(r.created_at)} />
              </div>

              {/* Reason */}
              {r.reason && (
                <div>
                  <SummaryField label={t('common.reason')} value={r.reason} />
                </div>
              )}

              {/* Attachment preview */}
              {r.attachment_url && (
                <div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide mb-1">{t('common.attachment')}</p>
                  <AttachmentPreview url={r.attachment_url} name={r.attachment_name} />
                </div>
              )}

              {/* Review notes */}
              {r.review_notes && (
                <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
                  <SummaryField label={t('portal.leave.fields.reviewNotes')} value={r.review_notes} />
                  {r.reviewed_at && (
                    <p className="text-xs text-gray-500 dark:text-slate-400 mt-1 tabular-nums">{t('portal.leave.reviewedOn', { date: formatDate(r.reviewed_at) })}</p>
                  )}
                </div>
              )}
            </div>
            )}
            renderSummaryFooter={(r, close) =>
            canCancelLeave(r) || canDeleteLeave(r) ? (
              <div className="flex flex-col-reverse sm:flex-row sm:items-center sm:justify-end gap-2">
                {canCancelLeave(r) && (
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.leave.cancelConfirm'),
                        confirmLabel: t('portal.leave.cancelRequest'),
                        variant: 'warning',
                      });
                      if (ok) {
                        cancelMutation.mutate(r.id, { onSuccess: close });
                      }
                    }}
                    disabled={cancelMutation.isPending}
                    className="btn-secondary min-h-11 w-full sm:w-auto text-red-600 dark:text-red-400 hover:!bg-red-50 dark:hover:!bg-red-500/10"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                    {cancelMutation.isPending ? t('common.cancelling') : t('portal.leave.cancelRequest')}
                  </button>
                )}
                {canDeleteLeave(r) && (
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.leave.deleteConfirm'),
                        variant: 'danger',
                      });
                      if (ok) {
                        deleteMutation.mutate(r.id, { onSuccess: close });
                      }
                    }}
                    disabled={deleteMutation.isPending}
                    className="btn-danger min-h-11 w-full sm:w-auto"
                  >
                    <Trash2 className="w-4 h-4" aria-hidden="true" />
                    {deleteMutation.isPending ? t('common.deleting') : t('portal.leave.deletePermanently')}
                  </button>
                )}
              </div>
            ) : null
            }
            renderActions={(r) => (
            <div className="flex items-center justify-center gap-1">
              {canCancelLeave(r) && (
                <button
                  type="button"
                  disabled={cancelMutation.isPending || deleteMutation.isPending}
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('portal.leave.cancelConfirm'),
                      confirmLabel: t('portal.leave.cancelRequest'),
                      variant: 'warning',
                    });
                    if (ok) cancelMutation.mutate(r.id);
                  }}
                  aria-label={`${t('portal.leave.cancelRequest')} — ${r.leave_type_name}`}
                  title={t('portal.leave.cancelRequest')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <X className="w-4 h-4" aria-hidden="true" />
                </button>
              )}
              {canDeleteLeave(r) && (
                <button
                  type="button"
                  disabled={cancelMutation.isPending || deleteMutation.isPending}
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('portal.leave.deleteConfirm'),
                      variant: 'danger',
                    });
                    if (ok) deleteMutation.mutate(r.id);
                  }}
                  aria-label={t('common.deleteName', { name: r.leave_type_name })}
                  title={t('common.delete')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center rounded-lg text-red-500 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                </button>
              )}
            </div>
            )}
          />
        </div>
      )}
    </div>
  );
}

function SummaryField({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{label}</p>
      <p className="text-sm font-medium text-gray-900 dark:text-slate-100 mt-0.5 tabular-nums break-words">{value}</p>
    </div>
  );
}
