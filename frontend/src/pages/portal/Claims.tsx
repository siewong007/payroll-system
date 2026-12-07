import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Plus, Send, Trash2, Receipt, X, Paperclip, ExternalLink, AlertTriangle } from 'lucide-react';
import { listMyClaims, cancelClaim, deleteClaim, submitClaim } from '@/api/claims';
import { useAuth } from '@/context/AuthContext';
import { AttachmentLink, AttachmentPreview } from '@/components/ui/AttachmentPreview';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { runBulk, summarizeBulkFailure } from '@/lib/bulk';
import { formatMYR, formatDate, getErrorMessage } from '@/lib/utils';
import type { Claim } from '@/types';
import { CreateClaimForm } from './CreateClaimForm';
import { STATUS_TABS, canCancelClaim, canDeleteClaim, claimCategoryLabel } from './claimConstants';

export function Claims() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const hasEmployee = Boolean(user?.employee_id);
  const confirmDialog = useConfirm();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [statusFilter, setStatusFilter] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [selectedClaimIds, setSelectedClaimIds] = useState<string[]>([]);
  const [bulkError, setBulkError] = useState('');

  // Fetch all claims once so every status tab counter stays accurate across filters.
  const { data: claims = [], isLoading, isFetching, isError, error, refetch } = useQuery({
    queryKey: ['my-claims'],
    queryFn: () => listMyClaims(),
    enabled: hasEmployee,
  });

  const filteredClaims = useMemo(
    () => (statusFilter ? claims.filter((c) => c.status === statusFilter) : claims),
    [claims, statusFilter],
  );

  const submitMutation = useMutation({
    mutationFn: submitClaim,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['my-claims'] }),
    onError: (err) => toast.error(getErrorMessage(err, t('portal.claims.createFailed'))),
  });

  const deleteMutation = useMutation({
    mutationFn: deleteClaim,
    onSuccess: (_data, deletedId) => {
      setSelectedClaimIds((prev) => prev.filter((id) => id !== deletedId));
      queryClient.invalidateQueries({ queryKey: ['my-claims'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('portal.claims.bulkDeleteFailed'))),
  });

  const cancelMutation = useMutation({
    mutationFn: cancelClaim,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['my-claims'] }),
    onError: (err) => toast.error(getErrorMessage(err, t('portal.claims.bulkCancelFailed'))),
  });

  // Partial failure is an outcome, not an exception: the refetch runs whatever
  // happens and only the claims that failed stay selected, so a retry hits
  // exactly those. `Promise.all` used to short-circuit on the first rejection
  // and leave the successful rows showing a stale status with no error anywhere.
  const bulkCancelMutation = useMutation({
    mutationFn: (ids: string[]) => runBulk(ids, cancelClaim),
    onSuccess: (outcome) => {
      setSelectedClaimIds(outcome.failed.map((failure) => failure.id));
      setBulkError(summarizeBulkFailure(outcome, 'cancelled'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('portal.claims.bulkCancelFailed'))),
    onSettled: () => queryClient.invalidateQueries({ queryKey: ['my-claims'] }),
  });

  const bulkDeleteMutation = useMutation({
    mutationFn: (ids: string[]) => runBulk(ids, deleteClaim),
    onSuccess: (outcome) => {
      setSelectedClaimIds(outcome.failed.map((failure) => failure.id));
      setBulkError(summarizeBulkFailure(outcome, 'deleted'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('portal.claims.bulkDeleteFailed'))),
    onSettled: () => queryClient.invalidateQueries({ queryKey: ['my-claims'] }),
  });

  const statusBadge = (status: string) => {
    const cls: Record<string, string> = {
      draft: 'badge-draft', pending: 'badge-pending', approved: 'badge-approved',
      rejected: 'badge-rejected', processed: 'badge-processed', cancelled: 'badge-cancelled',
    };
    return (
      <span className={`badge ${cls[status] || 'badge-draft'}`}>
        {t(`enums.requestStatus.${status}`, { defaultValue: status })}
      </span>
    );
  };

  const statusCount = (key: string) => claims.filter((c) => c.status === key).length;
  const selectedClaims = filteredClaims.filter((claim) => selectedClaimIds.includes(claim.id));
  const selectedCancelableClaimIds = selectedClaims.filter(canCancelClaim).map((claim) => claim.id);
  const selectedDeletableClaimIds = selectedClaims.filter(canDeleteClaim).map((claim) => claim.id);

  const columns: Column<Claim>[] = [
    {
      key: 'title',
      primary: true,
      header: t('portal.claims.cols.expense'),
      sortValue: (c) => c.title.toLowerCase(),
      render: (c) => (
        <div className="min-w-0">
          <span className="font-semibold text-gray-900 dark:text-slate-100">{c.title}</span>
          {c.description && <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 truncate max-w-xs">{c.description}</p>}
          {c.review_notes && (
            <p className="text-xs text-amber-600 dark:text-amber-400 mt-0.5 truncate max-w-xs">
              {c.review_notes}
            </p>
          )}
        </div>
      ),
    },
    {
      key: 'amount',
      primary: true,
      header: t('common.amount'),
      align: 'right',
      sortValue: (c) => c.amount,
      render: (c) => <span className="font-bold tabular-nums text-gray-900 dark:text-slate-100">{formatMYR(c.amount)}</span>,
    },
    {
      key: 'category',
      header: t('portal.claims.cols.category'),
      sortValue: (c) => c.category ?? '',
      render: (c) => <span className="text-gray-600 dark:text-slate-300">{c.category ? claimCategoryLabel(c.category) : '—'}</span>,
    },
    {
      key: 'expense_date',
      primary: true,
      header: t('common.date'),
      sortValue: (c) => c.expense_date,
      render: (c) => <span className="text-gray-600 dark:text-slate-300 tabular-nums whitespace-nowrap">{formatDate(c.expense_date)}</span>,
    },
    {
      key: 'receipt',
      header: t('portal.claims.cols.receipt'),
      render: (c) => (
        c.receipt_url ? (
          c.receipt_url.startsWith('blob:') ? (
            <span className="inline-flex items-center gap-1 text-red-500 dark:text-red-400 text-sm">
              <Paperclip className="w-3 h-3" aria-hidden="true" />
              <span className="truncate max-w-[100px]">{t('common.unavailable')}</span>
            </span>
          ) : (
            <span onClick={(e) => e.stopPropagation()}>
              <AttachmentLink
                url={c.receipt_url}
                className="min-h-11 sm:min-h-0 inline-flex items-center gap-1 text-gray-900 dark:text-slate-100 hover:underline text-sm"
              >
                <Paperclip className="w-3 h-3 shrink-0" aria-hidden="true" />
                <span className="truncate max-w-[140px]">{c.receipt_file_name || t('common.view')}</span>
                <ExternalLink className="w-3 h-3 shrink-0" aria-hidden="true" />
              </AttachmentLink>
            </span>
          )
        ) : <span className="text-gray-400 dark:text-slate-500">—</span>
      ),
    },
    {
      key: 'status',
      primary: true,
      header: t('common.status'),
      align: 'center',
      sortValue: (c) => c.status,
      render: (c) => statusBadge(c.status),
    },
  ];

  if (!hasEmployee) {
    return (
      <div className="space-y-6">
        <PageHeader className="mb-0" title={t('portal.claims.title')} subtitle={t('portal.claims.subtitle')} />
        <div className="card">
          <EmptyState icon={Receipt} title={t('attendance.scan.noEmployeeProfile')} />
        </div>
      </div>
    );
  }

  if (isLoading) {
    return (
      <div className="space-y-6" role="status" aria-busy="true" aria-label={t('common.loading')}>
        <PageHeader className="mb-0" title={t('portal.claims.title')} subtitle={t('portal.claims.subtitle')} />
        <div className="flex gap-2 overflow-hidden">
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} className="h-10 w-24 rounded-full shrink-0" />
          ))}
        </div>
        <Skeleton className="h-64 w-full rounded-xl" />
      </div>
    );
  }

  if (isError) {
    return (
      <div className="space-y-6">
        <PageHeader className="mb-0" title={t('portal.claims.title')} subtitle={t('portal.claims.subtitle')} />
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('portal.claims.loadFailed')}
            description={getErrorMessage(error, t('portal.claims.loadFailed'))}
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

  // Full-page create form
  if (showCreate) {
    return <CreateClaimForm onClose={() => setShowCreate(false)} />;
  }

  const isRowMutating = submitMutation.isPending || deleteMutation.isPending || cancelMutation.isPending;

  return (
    <div className="space-y-6">
      <PageHeader
        className="mb-0"
        title={t('portal.claims.title')}
        subtitle={t('portal.claims.subtitle')}
        actions={
          <button type="button" onClick={() => setShowCreate(true)} className="btn-primary w-full sm:w-auto">
            <Plus className="w-4 h-4" aria-hidden="true" /> {t('portal.claims.addExpense')}
          </button>
        }
      />

      {/* Status Filter Tabs */}
      <div className="flex gap-2 overflow-x-auto pb-1 sm:flex-wrap sm:overflow-visible sm:pb-0 scrollbar-thin">
        {STATUS_TABS.map((tab) => {
          const isActive = statusFilter === tab.key;
          const count = tab.key ? statusCount(tab.key) : claims.length;
          return (
            <button
              key={tab.key ?? 'all'}
              type="button"
              onClick={() => {
                setSelectedClaimIds([]);
                setBulkError('');
                setStatusFilter(tab.key);
              }}
              aria-pressed={isActive}
              className={`shrink-0 min-h-11 sm:min-h-9 px-4 py-1.5 rounded-full text-sm font-medium transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                isActive
                  ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                  : 'bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 border border-gray-200 dark:border-slate-800 hover:border-gray-300 dark:hover:border-slate-700 hover:text-gray-900 dark:hover:text-white'
              }`}
            >
              {t(tab.labelKey)} {count > 0 && <span className="ml-1 opacity-80 tabular-nums">{count}</span>}
            </button>
          );
        })}
      </div>

      {selectedClaimIds.length > 0 && (
        <div className="rounded-xl border border-gray-200 dark:border-slate-800 bg-white dark:bg-slate-900 festive-surface">
          <div className="flex flex-col gap-2 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
            <span className="text-sm font-medium text-gray-700 dark:text-slate-200 tabular-nums">{t('common.selected', { count: selectedClaimIds.length })}</span>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={async () => {
                  const ok = await confirmDialog({
                    description: t('portal.claims.bulkCancelConfirm', { count: selectedCancelableClaimIds.length }),
                    confirmLabel: t('common.cancelSelected'),
                    variant: 'warning',
                  });
                  if (ok) {
                    setBulkError('');
                    bulkCancelMutation.mutate(selectedCancelableClaimIds);
                  }
                }}
                disabled={selectedCancelableClaimIds.length === 0 || bulkCancelMutation.isPending}
                className="btn-secondary min-h-11 sm:!py-2 text-sm disabled:opacity-50"
              >
                <X className="w-4 h-4" aria-hidden="true" />
                {bulkCancelMutation.isPending ? t('common.cancelling') : t('common.cancelSelected')}
              </button>
              <button
                type="button"
                onClick={async () => {
                  const ok = await confirmDialog({
                    description: t('portal.claims.bulkDeleteConfirm', { count: selectedDeletableClaimIds.length }),
                    variant: 'danger',
                  });
                  if (ok) {
                    setBulkError('');
                    bulkDeleteMutation.mutate(selectedDeletableClaimIds);
                  }
                }}
                disabled={selectedDeletableClaimIds.length === 0 || bulkDeleteMutation.isPending}
                className="btn-secondary min-h-11 sm:!py-2 text-sm text-red-600 dark:text-red-400 hover:!bg-red-50 dark:hover:!bg-red-500/10 disabled:opacity-50"
              >
                <Trash2 className="w-4 h-4" aria-hidden="true" />
                {bulkDeleteMutation.isPending ? t('common.deleting') : t('common.deleteSelected')}
              </button>
            </div>
          </div>
          {bulkError && (
            <div role="alert" className="px-4 pb-3 text-sm text-red-700 dark:text-red-300">{bulkError}</div>
          )}
        </div>
      )}

      <div className={isFetching && !isLoading ? 'opacity-75 transition-opacity' : undefined}>
        <DataTable
          columns={columns}
          data={filteredClaims}
          perPage={10}
          mobileActionsLayout="footer"
          emptyMessage={t('portal.claims.empty')}
          emptyIcon={<Receipt className="w-10 h-10 opacity-40" aria-hidden="true" />}
          emptyAction={
            statusFilter ? (
              <button type="button" onClick={() => setStatusFilter(null)} className="btn-secondary">
                {t('ux.table.clearFilters')}
              </button>
            ) : (
              <button type="button" onClick={() => setShowCreate(true)} className="btn-primary">
                <Plus className="w-4 h-4" aria-hidden="true" /> {t('portal.claims.addExpense')}
              </button>
            )
          }
          selectable
          selectedRowKeys={selectedClaimIds}
          onSelectedRowKeysChange={setSelectedClaimIds}
          rowKey={(claim) => claim.id}
          summaryTitle={(c) => t('portal.claims.summaryTitle', { title: c.title })}
          renderSummary={(c) => (
            <div className="space-y-5">
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0">
                  <h3 className="font-semibold text-lg text-gray-900 dark:text-slate-100 break-words">{c.title}</h3>
                  {c.category && (
                    <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5">{claimCategoryLabel(c.category)}</p>
                  )}
                </div>
                <span className="shrink-0">{statusBadge(c.status)}</span>
              </div>

              <div className="grid grid-cols-2 gap-4 bg-gray-50 dark:bg-slate-800/70 rounded-lg p-4">
                <div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('common.amount')}</p>
                  <p className="text-sm font-bold tabular-nums text-gray-900 dark:text-slate-100 mt-0.5">{formatMYR(c.amount)}</p>
                </div>
                <div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('common.date')}</p>
                  <p className="text-sm font-medium tabular-nums text-gray-900 dark:text-slate-100 mt-0.5">{formatDate(c.expense_date)}</p>
                </div>
              </div>

              {c.description && (
                <div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('common.description')}</p>
                  <p className="text-sm text-gray-700 dark:text-slate-200 mt-0.5 break-words">{c.description}</p>
                </div>
              )}

              {c.receipt_url && !c.receipt_url.startsWith('blob:') && (
                <div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide mb-1">{t('portal.claims.cols.receipt')}</p>
                  <AttachmentPreview url={c.receipt_url} name={c.receipt_file_name} />
                </div>
              )}

              {c.review_notes && (
                <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
                  <p className="text-xs text-amber-700 dark:text-amber-300 uppercase tracking-wide">{t('portal.claims.reviewNotes')}</p>
                  <p className="text-sm font-medium text-amber-900 dark:text-amber-100 mt-0.5 break-words">{c.review_notes}</p>
                </div>
              )}
            </div>
          )}
          renderSummaryFooter={(c, close) =>
            c.status === 'draft' || canCancelClaim(c) || canDeleteClaim(c) ? (
              <div className="flex flex-col-reverse sm:flex-row sm:flex-wrap items-stretch sm:items-center justify-end gap-2">
                {c.status === 'draft' && (
                  <button
                    type="button"
                    onClick={() => submitMutation.mutate(c.id, { onSuccess: close })}
                    disabled={isRowMutating}
                    className="btn-primary min-h-11 sm:!py-2 text-sm"
                  >
                    <Send className="w-4 h-4" aria-hidden="true" />
                    {submitMutation.isPending ? t('common.submitting') : t('portal.claims.submitForApproval')}
                  </button>
                )}
                {canCancelClaim(c) && (
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.claims.cancelConfirm'),
                        confirmLabel: t('portal.claims.cancelClaim'),
                        variant: 'warning',
                      });
                      if (ok) cancelMutation.mutate(c.id, { onSuccess: close });
                    }}
                    disabled={isRowMutating}
                    className="btn-secondary min-h-11 sm:!py-2 text-sm text-red-600 dark:text-red-400 hover:!bg-red-50 dark:hover:!bg-red-500/10"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                    {cancelMutation.isPending ? t('common.cancelling') : t('portal.claims.cancelClaim')}
                  </button>
                )}
                {canDeleteClaim(c) && (
                  <button
                    type="button"
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: c.status === 'cancelled' ? t('portal.claims.deletePermanentlyConfirm') : t('portal.claims.deleteConfirm'),
                        variant: 'danger',
                      });
                      if (ok) deleteMutation.mutate(c.id, { onSuccess: close });
                    }}
                    disabled={isRowMutating}
                    className="btn-danger min-h-11 sm:!py-2 text-sm"
                  >
                    <Trash2 className="w-4 h-4" aria-hidden="true" />
                    {deleteMutation.isPending
                      ? t('common.deleting')
                      : c.status === 'cancelled'
                        ? t('common.deletePermanently')
                        : t('common.delete')}
                  </button>
                )}
              </div>
            ) : null
          }
          renderActions={(c) => (
            <div className="flex items-center justify-center gap-1">
              {c.status === 'draft' && (
                <>
                  <button
                    type="button"
                    disabled={isRowMutating}
                    onClick={() => submitMutation.mutate(c.id)}
                    aria-label={`${t('portal.claims.submitForApproval')} — ${c.title}`}
                    title={t('portal.claims.submitForApproval')}
                    className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-900 dark:text-slate-100 hover:bg-gray-100 dark:hover:bg-slate-800 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    <Send className="w-4 h-4" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    disabled={isRowMutating}
                    onClick={async () => {
                      const ok = await confirmDialog({
                        description: t('portal.claims.deleteConfirm'),
                        variant: 'danger',
                      });
                      if (ok) deleteMutation.mutate(c.id);
                    }}
                    aria-label={t('common.deleteName', { name: c.title })}
                    title={t('common.delete')}
                    className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-red-500 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    <Trash2 className="w-4 h-4" aria-hidden="true" />
                  </button>
                </>
              )}
              {canCancelClaim(c) && (
                <button
                  type="button"
                  disabled={isRowMutating}
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('portal.claims.cancelConfirm'),
                      confirmLabel: t('portal.claims.cancelClaim'),
                      variant: 'warning',
                    });
                    if (ok) cancelMutation.mutate(c.id);
                  }}
                  aria-label={`${t('portal.claims.cancelClaim')} — ${c.title}`}
                  title={t('portal.claims.cancelClaim')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <X className="w-4 h-4" aria-hidden="true" />
                </button>
              )}
              {c.status === 'cancelled' && (
                <button
                  type="button"
                  disabled={isRowMutating}
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('portal.claims.deletePermanentlyConfirm'),
                      variant: 'danger',
                    });
                    if (ok) deleteMutation.mutate(c.id);
                  }}
                  aria-label={`${t('common.deletePermanently')} — ${c.title}`}
                  title={t('common.deletePermanently')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-red-500 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                </button>
              )}
            </div>
          )}
        />
      </div>
    </div>
  );
}

