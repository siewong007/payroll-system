import { useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useConfirm } from '@/lib/confirm';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, CheckCircle, ExternalLink, Filter, Image, Loader2, Paperclip, Plus, Search, Trash2, X, XCircle } from 'lucide-react';
import { approveClaim, approveLeave, approveOvertime, bulkActionApprovals, cancelClaim, cancelLeaveRequest, cancelOvertimeRequest, deleteClaim, deleteLeaveRequest, deleteOvertimeRequest, getClaims, getLeaveRequests, getOvertimeRequests, getPendingApprovalCounts, rejectClaim, rejectLeave, rejectOvertime, type ClaimWithEmployee, type LeaveRequestWithEmployee, type OvertimeWithEmployee } from '@/api/approvals';
import { getLeaveTypes } from '@/api/portal';
import { AttachmentLink } from '@/components/ui/AttachmentPreview';
import { type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { useAuth } from '@/context/AuthContext';
import { runBulk, summarizeBulkFailure } from '@/lib/bulk';
import { getErrorMessage, isImageUrl } from '@/lib/utils';
import { RequestStatusBadge } from './ApprovalShared';
import { LeaveCrudModal } from './LeaveCrudModal';
import { ClaimCrudModal } from './ClaimCrudModal';
import { OvertimeCrudModal } from './OvertimeCrudModal';
import { EMPTY_LEAVE_TYPES, PER_PAGE, fmt, otTypeMultiplier } from './approvalConfig';
import { ClaimApprovalsTable, LeaveApprovalsTable, OvertimeApprovalsTable } from './ApprovalTabTables';
import {
  ProfileChangesPanel,
  RulesAndDelegationsPanel,
  SalaryChangesPanel,
} from '@/components/approvals/ApprovalGovernanceSection';
import { claimCategoryLabel } from '@/pages/portal/claimConstants';

type QueueTab = 'leave' | 'claims' | 'overtime';
type ApprovalTab = QueueTab | 'salary_changes' | 'profile_changes' | 'governance';

const isQueueTab = (t: ApprovalTab): t is QueueTab =>
  t === 'leave' || t === 'claims' || t === 'overtime';

const statusBadge = (
  status: string,
  currentLevel?: number,
  requiredLevels?: number,
) => (
  <div className="inline-flex flex-wrap items-center gap-1.5">
    <RequestStatusBadge status={status} />
    {status === 'pending' && (requiredLevels ?? 1) > 1 && (
      <span className="inline-flex items-center px-1.5 py-0.5 rounded-full text-[10px] font-semibold bg-blue-50 text-blue-700 border border-blue-200 dark:bg-blue-500/15 dark:text-blue-300 dark:border-blue-500/30 tabular-nums">
        L{currentLevel ?? 1}/{requiredLevels}
      </span>
    )}
  </div>
);

export function ApprovalsPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const [searchParams, setSearchParams] = useSearchParams();
  const { user } = useAuth();
  const { can } = usePermissions();
  const canManageApprovals = can('manage_approvals');
  const canViewSalaryChanges = can('view_salary_history');
  const canViewProfileChanges = can('view_employees');
  const urlTabParam = searchParams.get('tab');
  const resolvedUrlTab: ApprovalTab =
    urlTabParam === 'claims' ||
    urlTabParam === 'overtime' ||
    urlTabParam === 'salary_changes' ||
    urlTabParam === 'profile_changes' ||
    urlTabParam === 'governance'
      ? urlTabParam
      : 'leave';
  const [tab, setTabState] = useState<ApprovalTab>(resolvedUrlTab);
  const [scope, setScope] = useState<'all' | 'team'>('all');
  const [statusFilter, setStatusFilter] = useState<string>('pending');
  const [searchFilter, setSearchFilter] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [departmentFilter, setDepartmentFilter] = useState('');
  const [dateFrom, setDateFrom] = useState('');
  const [dateTo, setDateTo] = useState('');
  const [page, setPageState] = useState(1);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedSearch(searchFilter.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [searchFilter]);
  const [reviewNotes, setReviewNotes] = useState<Record<string, string>>({});
  const [leaveEditor, setLeaveEditor] = useState<LeaveRequestWithEmployee | null>(null);
  const [claimEditor, setClaimEditor] = useState<ClaimWithEmployee | null>(null);
  const [overtimeEditor, setOvertimeEditor] = useState<OvertimeWithEmployee | null>(null);
  const [selectedApprovalIds, setSelectedApprovalIds] = useState<string[]>([]);
  const [bulkError, setBulkError] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [showLeaveModal, setShowLeaveModal] = useState(false);
  const [showClaimModal, setShowClaimModal] = useState(false);
  const [showOvertimeModal, setShowOvertimeModal] = useState(false);
  const prevUrlTabRef = useRef(resolvedUrlTab);

  const setTab = (next: ApprovalTab) => {
    setTabState(next);
    const params = new URLSearchParams(searchParams);
    if (next === 'leave') params.delete('tab');
    else params.set('tab', next);
    setSearchParams(params, { replace: true });
  };
  useEffect(() => {
    if (prevUrlTabRef.current === resolvedUrlTab) return;
    prevUrlTabRef.current = resolvedUrlTab;
    setTabState(resolvedUrlTab);
    setStatusFilter('pending');
    setSelectedApprovalIds([]);
    setPageState(1);
    setBulkError('');
  }, [resolvedUrlTab]);
  const setPage = (nextPage: number) => {
    setPageState(nextPage);
    setSelectedApprovalIds([]);
  };
  const queryClient = useQueryClient();

  // Maker-checker. The server is the gate — `approve_claim` / `approve_leave` /
  // `approve_overtime` return 403 when the reviewer is the subject, resolving
  // the link from the `users` row rather than from the token. This only stops
  // the UI offering an action that cannot succeed, and must never be mistaken
  // for the control itself. `super_admin` carries the documented override.
  const isSelfApproval = (employeeId: string) =>
    Boolean(user?.employee_id) &&
    user?.employee_id === employeeId &&
    !(user?.roles ?? []).includes('super_admin');

  const { data: leaveTypes = EMPTY_LEAVE_TYPES } = useQuery({
    queryKey: ['approval-leave-types'],
    queryFn: getLeaveTypes,
    enabled: canManageApprovals && (tab === 'leave' || showLeaveModal),
  });

  // Server-side paging. The inboxes previously fetched a bare array capped at
  // 100 rows and let DataTable slice it client-side, which rendered the cap as
  // the queue total — so a manager with more than 100 requests saw "100 of 100"
  // and could never reach the rest. Since the sort is newest-first, the rows
  // being hidden were the oldest and most overdue.
  const listFilterParams = {
    status: statusFilter || undefined,
    scope,
    search: debouncedSearch || undefined,
    department: departmentFilter.trim() || undefined,
    date_from: dateFrom || undefined,
    date_to: dateTo || undefined,
    page,
    per_page: PER_PAGE,
  };

  const leaveQuery = useQuery({
    queryKey: ['approvals-leave', listFilterParams],
    queryFn: () => getLeaveRequests(listFilterParams),
    enabled: tab === 'leave',
    placeholderData: keepPreviousData,
  });

  const claimsQuery = useQuery({
    queryKey: ['approvals-claims', listFilterParams],
    queryFn: () => getClaims(listFilterParams),
    enabled: tab === 'claims',
    placeholderData: keepPreviousData,
  });

  const overtimeQuery = useQuery({
    queryKey: ['approvals-overtime', listFilterParams],
    queryFn: () => getOvertimeRequests(listFilterParams),
    enabled: tab === 'overtime',
    placeholderData: keepPreviousData,
  });

  const pendingCountsQuery = useQuery({
    queryKey: ['approvals-pending-count'],
    queryFn: getPendingApprovalCounts,
  });

  const pendingCountForTab = (target: 'leave' | 'claims' | 'overtime') => {
    const counts = pendingCountsQuery.data;
    if (!counts) return 0;
    return target === 'leave'
      ? counts.pending_leave
      : target === 'claims'
        ? counts.pending_claims
        : counts.pending_overtime;
  };

  const refreshPendingCount = () =>
    queryClient.invalidateQueries({ queryKey: ['approvals-pending-count'] });
  const refreshLeave = () => {
    void queryClient.invalidateQueries({ queryKey: ['approvals-leave'] });
    void refreshPendingCount();
  };
  const refreshClaims = () => {
    void queryClient.invalidateQueries({ queryKey: ['approvals-claims'] });
    void refreshPendingCount();
  };
  const refreshOvertime = () => {
    void queryClient.invalidateQueries({ queryKey: ['approvals-overtime'] });
    void refreshPendingCount();
  };

  const approveLeaveM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => approveLeave(id, notes),
    onSuccess: () => {
      refreshLeave();
      toast.success(t('approvals.approvedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rejectLeaveM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => rejectLeave(id, notes),
    onSuccess: () => {
      refreshLeave();
      toast.success(t('approvals.rejectedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const approveClaimM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => approveClaim(id, notes),
    onSuccess: () => {
      refreshClaims();
      toast.success(t('approvals.approvedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rejectClaimM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => rejectClaim(id, notes),
    onSuccess: () => {
      refreshClaims();
      toast.success(t('approvals.rejectedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const approveOvertimeM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => approveOvertime(id, notes),
    onSuccess: () => {
      refreshOvertime();
      toast.success(t('approvals.approvedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rejectOvertimeM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => rejectOvertime(id, notes),
    onSuccess: () => {
      refreshOvertime();
      toast.success(t('approvals.rejectedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const cancelLeaveM = useMutation({
    mutationFn: cancelLeaveRequest,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshLeave();
      toast.success(t('approvals.cancelledSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const cancelClaimM = useMutation({
    mutationFn: cancelClaim,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshClaims();
      toast.success(t('approvals.cancelledSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const cancelOvertimeM = useMutation({
    mutationFn: cancelOvertimeRequest,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshOvertime();
      toast.success(t('approvals.cancelledSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const deleteLeaveM = useMutation({
    mutationFn: deleteLeaveRequest,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshLeave();
      toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const deleteClaimM = useMutation({
    mutationFn: deleteClaim,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshClaims();
      toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const deleteOvertimeM = useMutation({
    mutationFn: deleteOvertimeRequest,
    onMutate: (id) => setBusyId(id),
    onSuccess: () => {
      refreshOvertime();
      toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err: unknown) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: () => setBusyId(null),
  });

  const refreshAll = () => {
    refreshLeave();
    refreshClaims();
    refreshOvertime();
  };

  const cancelActionFor = (target: QueueTab) =>
    target === 'leave' ? cancelLeaveRequest : target === 'claims' ? cancelClaim : cancelOvertimeRequest;

  const deleteActionFor = (target: QueueTab) =>
    target === 'leave' ? deleteLeaveRequest : target === 'claims' ? deleteClaim : deleteOvertimeRequest;

  // `runBulk` reports a partial failure as a value, so the refetch below runs on
  // every outcome and the rows that failed stay selected — a retry then hits
  // exactly those. Under the old `Promise.all` a single rejection skipped
  // `onSuccess` entirely: nothing invalidated, nothing was deselected, and the
  // rows that had succeeded went on showing their stale status.
  const bulkCancelM = useMutation({
    mutationFn: ({ ids, target }: { ids: string[]; target: QueueTab }) =>
      runBulk(ids, cancelActionFor(target)),
    onSuccess: (outcome) => {
      setSelectedApprovalIds(outcome.failed.map((failure) => failure.id));
      const msg = summarizeBulkFailure(outcome, 'cancelled');
      setBulkError(msg);
      if (!msg) toast.success(t('approvals.cancelledSuccess'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('approvals.bulkCancelFailed'))),
    onSettled: refreshAll,
  });

  const bulkDeleteM = useMutation({
    mutationFn: ({ ids, target }: { ids: string[]; target: QueueTab }) =>
      runBulk(ids, deleteActionFor(target)),
    onSuccess: (outcome) => {
      setSelectedApprovalIds(outcome.failed.map((failure) => failure.id));
      const msg = summarizeBulkFailure(outcome, 'deleted');
      setBulkError(msg);
      if (!msg) toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('approvals.bulkDeleteFailed'))),
    onSettled: refreshAll,
  });

  const bulkDecisionM = useMutation({
    mutationFn: ({
      ids,
      action,
      target,
    }: {
      ids: string[];
      action: 'approve' | 'reject';
      target: QueueTab;
    }) => bulkActionApprovals(target, { ids, action }),
    onSuccess: (res, vars) => {
      setSelectedApprovalIds(res.failed.map((f) => f.id));
      if (res.failed.length > 0) {
        setBulkError(
          res.failed.map((f) => f.error).slice(0, 3).join('; '),
        );
      } else {
        setBulkError('');
        toast.success(
          t(vars.action === 'approve' ? 'approvals.approvedSuccess' : 'approvals.rejectedSuccess'),
        );
      }
    },
    onError: (err: unknown) => setBulkError(getErrorMessage(err, t('approvals.actionFailed'))),
    onSettled: refreshAll,
  });

  const otTypeLabel = (type: string) => t(`enums.otType.${type}`, { defaultValue: type });

  const openCreateModal = () => {
    if (tab === 'leave') {
      setLeaveEditor(null);
      setShowLeaveModal(true);
      return;
    }
    if (tab === 'claims') {
      setClaimEditor(null);
      setShowClaimModal(true);
      return;
    }
    setOvertimeEditor(null);
    setShowOvertimeModal(true);
  };

  const activeRows = tab === 'leave'
    ? leaveQuery.data?.data ?? []
    : tab === 'claims'
      ? claimsQuery.data?.data ?? []
      : overtimeQuery.data?.data ?? [];
  const selectedRows = activeRows.filter((row) => selectedApprovalIds.includes(row.id));
  const selectedApprovableIds = selectedRows
    .filter((row) => row.status === 'pending' && !isSelfApproval(row.employee_id))
    .map((row) => row.id);
  const selectedCancelableIds = selectedRows
    .filter((row) => ['pending', 'approved', 'rejected'].includes(row.status))
    .map((row) => row.id);
  const selectedDeletableIds = selectedRows
    .filter((row) => (tab === 'claims' ? ['draft', 'cancelled'].includes(row.status) : row.status === 'cancelled'))
    .map((row) => row.id);

  const leaveColumns: Column<LeaveRequestWithEmployee>[] = [
    {
      key: 'employee',
      header: t('common.employee'),
      render: (request) => (
        <div className="min-w-0">
          <div className="font-semibold text-gray-900 dark:text-slate-100">{request.employee_name}</div>
          <div className="text-xs text-gray-500 dark:text-slate-400">{request.employee_number}</div>
        </div>
      ),
      primary: true,
    },
    { key: 'type', header: t('approvals.leaveType'), render: (request) => request.leave_type_name || '\u2014', primary: true },
    { key: 'period', header: t('approvals.period'), render: (request) => <span className="text-gray-600 dark:text-slate-300 whitespace-nowrap">{request.start_date} {'\u2192'} {request.end_date}</span> },
    { key: 'days', header: t('approvals.days'), align: 'right', render: (request) => <span className="tabular-nums">{Number(request.days)}</span> },
    { key: 'reason', header: t('common.reason'), render: (request) => <span className="text-gray-500 dark:text-slate-400 max-w-[180px] truncate block">{request.reason || '\u2014'}</span> },
    {
      key: 'attachment',
      header: t('approvals.attachment'),
      render: (request) =>
        request.attachment_url ? (
          <AttachmentLink
            url={request.attachment_url}
            className="min-h-11 sm:min-h-0 inline-flex items-center gap-1 text-gray-900 dark:text-slate-100 hover:underline text-sm"
          >
            <Paperclip className="w-3 h-3 shrink-0" aria-hidden="true" />
            <span className="truncate max-w-[80px]">{request.attachment_name || t('approvals.file')}</span>
            <ExternalLink className="w-3 h-3 shrink-0" aria-hidden="true" />
          </AttachmentLink>
        ) : (
          <span className="text-gray-400 dark:text-slate-500">{'\u2014'}</span>
        ),
    },
    {
      key: 'status',
      header: t('common.status'),
      render: (request) =>
        statusBadge(request.status, request.current_approval_level, request.required_approval_levels),
    },
  ];

  const claimColumns: Column<ClaimWithEmployee>[] = [
    {
      key: 'employee',
      header: t('common.employee'),
      render: (claim) => (
        <div className="min-w-0">
          <div className="font-semibold text-gray-900 dark:text-slate-100">{claim.employee_name}</div>
          <div className="text-xs text-gray-500 dark:text-slate-400">{claim.employee_number}</div>
        </div>
      ),
      primary: true,
    },
    {
      key: 'title',
      header: t('common.title'),
      render: (claim) => (
        <div className="min-w-0">
          <div className="font-medium text-gray-900 dark:text-slate-100">{claim.title}</div>
          {claim.description && <div className="text-xs text-gray-500 dark:text-slate-400 truncate max-w-[180px]">{claim.description}</div>}
        </div>
      ),
      primary: true,
    },
    { key: 'category', header: t('common.category'), render: (claim) => (claim.category ? claimCategoryLabel(claim.category) : '\u2014') },
    { key: 'amount', header: t('common.amount'), align: 'right', render: (claim) => <span className="font-semibold tabular-nums whitespace-nowrap">{fmt(claim.amount)}</span> },
    { key: 'date', header: t('common.date'), render: (claim) => <span className="text-gray-600 dark:text-slate-300 whitespace-nowrap">{claim.expense_date}</span> },
    {
      key: 'receipt',
      header: t('approvals.receipt'),
      render: (claim) =>
        claim.receipt_url ? (
          <AttachmentLink
            url={claim.receipt_url}
            className="min-h-11 sm:min-h-0 inline-flex items-center gap-1 text-gray-900 dark:text-slate-100 hover:text-black dark:hover:text-white text-sm"
          >
            {isImageUrl(claim.receipt_url) ? (
              <Image className="w-3 h-3 shrink-0" aria-hidden="true" />
            ) : (
              <Paperclip className="w-3 h-3 shrink-0" aria-hidden="true" />
            )}
            <span className="truncate max-w-[80px]">{claim.receipt_file_name || t('approvals.receipt')}</span>
            <ExternalLink className="w-3 h-3 shrink-0" aria-hidden="true" />
          </AttachmentLink>
        ) : (
          <span className="text-gray-400 dark:text-slate-500">{'\u2014'}</span>
        ),
    },
    {
      key: 'status',
      header: t('common.status'),
      render: (claim) =>
        statusBadge(claim.status, claim.current_approval_level, claim.required_approval_levels),
    },
  ];

  const overtimeColumns: Column<OvertimeWithEmployee>[] = [
    {
      key: 'employee',
      header: t('common.employee'),
      render: (overtime) => (
        <div className="min-w-0">
          <div className="font-semibold text-gray-900 dark:text-slate-100">{overtime.employee_name}</div>
          <div className="text-xs text-gray-500 dark:text-slate-400">{overtime.employee_number}</div>
        </div>
      ),
      primary: true,
    },
    { key: 'date', header: t('common.date'), render: (overtime) => <span className="text-gray-700 dark:text-slate-200 whitespace-nowrap">{overtime.ot_date}</span>, primary: true },
    {
      key: 'type',
      header: t('common.type'),
      render: (overtime) => (
        <span
          className={`text-xs px-2 py-0.5 rounded-full font-medium whitespace-nowrap ${
            overtime.ot_type === 'public_holiday'
              ? 'bg-red-100 text-red-700 dark:bg-red-500/15 dark:text-red-300'
              : overtime.ot_type === 'rest_day'
                ? 'bg-blue-100 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300'
                : 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-300'
          }`}
        >
          {otTypeLabel(overtime.ot_type)} ({otTypeMultiplier(overtime.ot_type)})
        </span>
      ),
    },
    {
      key: 'time',
      header: t('common.time'),
      render: (overtime) => <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap tabular-nums">{overtime.start_time?.slice(0, 5)} {'\u2014'} {overtime.end_time?.slice(0, 5)}</span>,
    },
    { key: 'hours', header: t('common.hours'), align: 'right', render: (overtime) => <span className="font-semibold tabular-nums whitespace-nowrap">{Number(overtime.hours)}h</span> },
    { key: 'reason', header: t('common.reason'), render: (overtime) => <span className="text-gray-500 dark:text-slate-400 max-w-[180px] truncate block">{overtime.reason || '\u2014'}</span> },
    {
      key: 'status',
      header: t('common.status'),
      render: (overtime) =>
        statusBadge(overtime.status, overtime.current_approval_level, overtime.required_approval_levels),
    },
  ];

  const headerButtonLabel = useMemo(() => {
    if (tab === 'leave') return t('approvals.addLeave');
    if (tab === 'claims') return t('approvals.addClaim');
    return t('approvals.addOvertime');
  }, [tab, t]);

  const statusOptions = tab === 'claims'
    ? ['pending', 'draft', 'approved', 'rejected', 'processed', 'cancelled', '']
    : ['pending', 'approved', 'rejected', 'cancelled', ''];

  const activeQuery = tab === 'leave' ? leaveQuery : tab === 'claims' ? claimsQuery : overtimeQuery;
  const bulkPending = bulkCancelM.isPending || bulkDeleteM.isPending || bulkDecisionM.isPending;
  const hasFilters = Boolean(statusFilter || searchFilter || departmentFilter || dateFrom || dateTo);
  const resetFilterAction = hasFilters ? (
    <button
      type="button"
      onClick={() => {
        setSelectedApprovalIds([]);
        setBulkError('');
        setStatusFilter('');
        setSearchFilter('');
        setDebouncedSearch('');
        setDepartmentFilter('');
        setDateFrom('');
        setDateTo('');
        setPageState(1);
      }}
      className="btn-secondary"
    >
      {t('ux.table.clearFilters')}
    </button>
  ) : undefined;

  return (
    <>
      <div className="space-y-6">
        <PageHeader
          className="mb-0"
          title={t('approvals.title')}
          subtitle={t('approvals.subtitle')}
          actions={
            canManageApprovals && isQueueTab(tab) ? (
              <button type="button" onClick={openCreateModal} className="btn-primary w-full sm:w-auto">
                <Plus className="w-4 h-4" aria-hidden="true" /> {headerButtonLabel}
              </button>
            ) : undefined
          }
        />

        <div className="flex gap-1 border-b border-gray-200 dark:border-slate-800 overflow-x-auto">
          {(
            [
              'leave',
              'claims',
              'overtime',
              ...(canViewSalaryChanges ? (['salary_changes'] as const) : []),
              ...(canViewProfileChanges ? (['profile_changes'] as const) : []),
              'governance',
            ] as const
          ).map((itemTab) => {
            const count = isQueueTab(itemTab) ? pendingCountForTab(itemTab) : 0;
            return (
              <button
                key={itemTab}
                type="button"
                aria-pressed={tab === itemTab}
                onClick={() => {
                  setTab(itemTab);
                  setStatusFilter('pending');
                  setSelectedApprovalIds([]);
                  setPageState(1);
                  setBulkError('');
                }}
                className={`min-h-11 sm:min-h-10 px-4 sm:px-5 py-2.5 text-sm font-medium border-b-2 transition-all-fast whitespace-nowrap shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  tab === itemTab
                    ? 'border-[var(--accent-1)] text-gray-900 dark:text-slate-100'
                    : 'border-transparent text-gray-500 hover:text-gray-700 dark:text-slate-400 dark:hover:text-slate-200'
                }`}
              >
                {t(`approvals.tabs.${itemTab}`)}
                {count > 0 && (
                  <span
                    aria-hidden="true"
                    className="ml-1.5 inline-flex items-center justify-center rounded-full bg-amber-100 dark:bg-amber-500/20 px-1.5 py-0.5 text-[11px] font-semibold text-amber-800 dark:text-amber-300 tabular-nums"
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {tab === 'salary_changes' ? (
          <SalaryChangesPanel />
        ) : tab === 'profile_changes' ? (
          <ProfileChangesPanel />
        ) : tab === 'governance' ? (
          <RulesAndDelegationsPanel />
        ) : (
        <>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="inline-flex rounded-lg border border-gray-200 dark:border-slate-700 bg-white dark:bg-slate-900 p-0.5" role="group" aria-label={t('approvals.scope.label')}>
            {(['all', 'team'] as const).map((nextScope) => (
              <button
                key={nextScope}
                type="button"
                aria-pressed={scope === nextScope}
                onClick={() => {
                  setScope(nextScope);
                  setSelectedApprovalIds([]);
                  setPageState(1);
                }}
                className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors ${
                  scope === nextScope
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                    : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                }`}
              >
                {t(`approvals.scope.${nextScope}`)}
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center gap-2 overflow-x-auto pb-1 sm:flex-wrap sm:overflow-visible sm:pb-0 scrollbar-thin">
          <Filter className="w-4 h-4 text-gray-500 dark:text-slate-400 shrink-0" aria-hidden="true" />
          {statusOptions.map((status) => (
            <button
              key={status || 'all'}
              type="button"
              aria-pressed={statusFilter === status}
              onClick={() => {
                setSelectedApprovalIds([]);
                setBulkError('');
                setStatusFilter(status);
                setPageState(1);
              }}
              className={`shrink-0 min-h-11 sm:min-h-0 px-3.5 py-2 sm:py-1.5 text-xs font-medium rounded-full transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                statusFilter === status
                  ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] shadow-sm'
                  : 'bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 border border-gray-200 dark:border-slate-700 hover:border-gray-300 dark:hover:border-slate-600'
              }`}
            >
              {status ? t(`enums.requestStatus.${status}`) : t('common.all')}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2">
          <div className="relative">
            <Search
              className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400 pointer-events-none"
              aria-hidden="true"
            />
            <input
              type="text"
              value={searchFilter}
              onChange={(e) => {
                setSearchFilter(e.target.value);
                setPageState(1);
              }}
              placeholder={t('approvals.searchPlaceholder')}
              aria-label={t('approvals.searchPlaceholder')}
              className="form-input pl-9 py-2 text-sm"
            />
          </div>
          <input
            type="text"
            value={departmentFilter}
            onChange={(e) => {
              setDepartmentFilter(e.target.value);
              setPageState(1);
            }}
            placeholder={t('employees.fields.department')}
            aria-label={t('employees.fields.department')}
            className="form-input py-2 text-sm"
          />
          <input
            type="date"
            value={dateFrom}
            onChange={(e) => {
              setDateFrom(e.target.value);
              setPageState(1);
            }}
            aria-label={t('common.startDate')}
            className="form-input py-2 text-sm tabular-nums"
          />
          <input
            type="date"
            value={dateTo}
            onChange={(e) => {
              setDateTo(e.target.value);
              setPageState(1);
            }}
            aria-label={t('common.endDate')}
            className="form-input py-2 text-sm tabular-nums"
          />
        </div>

        {canManageApprovals && selectedApprovalIds.length > 0 && (
          <div className="space-y-2">
            <div className="flex flex-col gap-2 rounded-xl border border-gray-200 dark:border-slate-800 bg-white dark:bg-slate-900 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
              <div className="flex flex-wrap items-center gap-3">
                <span className="text-sm font-medium text-gray-700 dark:text-slate-200 tabular-nums">
                  {t('common.selectedCount', { count: selectedApprovalIds.length })}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setSelectedApprovalIds([]);
                    setBulkError('');
                  }}
                  className="min-h-11 sm:min-h-0 px-1 text-xs text-gray-500 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-200 underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  {t('ux.table.clearSelection')}
                </button>
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('approvals.bulkApproveConfirm', {
                        count: selectedApprovableIds.length,
                      }),
                      confirmLabel: t('approvals.approveSelected'),
                      variant: 'primary',
                    });
                    if (ok) {
                      setBulkError('');
                      bulkDecisionM.mutate({
                        ids: selectedApprovableIds,
                        action: 'approve',
                        target: tab as QueueTab,
                      });
                    }
                  }}
                  disabled={selectedApprovableIds.length === 0 || bulkPending}
                  className="btn-primary flex-1 sm:flex-none !py-2 text-sm disabled:opacity-50"
                >
                  <CheckCircle className="w-4 h-4" aria-hidden="true" />
                  {t('approvals.approveSelected')}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('approvals.bulkRejectConfirm', {
                        count: selectedApprovableIds.length,
                      }),
                      confirmLabel: t('approvals.rejectSelected'),
                      variant: 'warning',
                    });
                    if (ok) {
                      setBulkError('');
                      bulkDecisionM.mutate({
                        ids: selectedApprovableIds,
                        action: 'reject',
                        target: tab as QueueTab,
                      });
                    }
                  }}
                  disabled={selectedApprovableIds.length === 0 || bulkPending}
                  className="btn-secondary flex-1 sm:flex-none !py-2 text-sm text-amber-700 dark:text-amber-300 border-amber-200 dark:border-amber-500/30 disabled:opacity-50"
                >
                  <XCircle className="w-4 h-4" aria-hidden="true" />
                  {t('approvals.rejectSelected')}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('approvals.bulkCancelConfirm', { count: selectedCancelableIds.length }),
                      confirmLabel: t('common.cancelSelected'),
                      variant: 'warning',
                    });
                    if (ok) {
                      setBulkError('');
                      bulkCancelM.mutate({ ids: selectedCancelableIds, target: tab as QueueTab });
                    }
                  }}
                  disabled={selectedCancelableIds.length === 0 || bulkPending}
                  className="btn-secondary flex-1 sm:flex-none !py-2 text-sm disabled:opacity-50"
                >
                  {bulkCancelM.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <X className="w-4 h-4" aria-hidden="true" />
                  )}
                  {bulkCancelM.isPending ? t('common.cancelling') : t('common.cancelSelected')}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const ok = await confirmDialog({
                      description: t('approvals.bulkDeleteConfirm', { count: selectedDeletableIds.length }),
                      variant: 'danger',
                    });
                    if (ok) {
                      setBulkError('');
                      bulkDeleteM.mutate({ ids: selectedDeletableIds, target: tab as QueueTab });
                    }
                  }}
                  disabled={selectedDeletableIds.length === 0 || bulkPending}
                  className="btn-secondary flex-1 sm:flex-none !py-2 text-sm text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30 hover:!bg-red-50 dark:hover:!bg-red-500/15 disabled:opacity-50"
                >
                  {bulkDeleteM.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Trash2 className="w-4 h-4" aria-hidden="true" />
                  )}
                  {bulkDeleteM.isPending ? t('common.deleting') : t('common.deleteSelected')}
                </button>
              </div>
            </div>
            {/* The rows still selected are precisely the ones that failed, so
                the banner and the selection describe the same set. */}
            {bulkError && (
              <div role="alert" className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-3 py-2 text-sm text-red-700 dark:text-red-300">
                {bulkError}
              </div>
            )}
          </div>
        )}

        {activeQuery.isError ? (
          <div className="card">
            <EmptyState
              icon={AlertTriangle}
              title={t('approvals.loadFailed')}
              description={getErrorMessage(activeQuery.error, t('approvals.loadFailed'))}
              action={
                <button type="button" onClick={() => activeQuery.refetch()} className="btn-primary">
                  {t('common.retry')}
                </button>
              }
            />
          </div>
        ) : (
          <div className={activeQuery.isFetching && !activeQuery.isLoading ? 'opacity-75 transition-opacity' : undefined}>
            {tab === 'leave' ? (
              <LeaveApprovalsTable
                columns={leaveColumns}
                data={leaveQuery.data?.data ?? []}
                total={leaveQuery.data?.total}
                page={page}
                onPageChange={setPage}
                isLoading={leaveQuery.isLoading}
                isFetching={leaveQuery.isFetching && !leaveQuery.isLoading}
                resetFilterAction={resetFilterAction}
                canManageApprovals={canManageApprovals}
                selectedApprovalIds={selectedApprovalIds}
                onSelectedRowKeysChange={setSelectedApprovalIds}
                busyId={busyId}
                reviewNotes={reviewNotes}
                setReviewNotes={setReviewNotes}
                isSelfApproval={isSelfApproval}
                onEdit={(request) => { setLeaveEditor(request); setShowLeaveModal(true); }}
                onCancel={(id) => cancelLeaveM.mutate(id)}
                onDelete={(id) => deleteLeaveM.mutate(id)}
                onReject={(id, notes, close) => rejectLeaveM.mutate({ id, notes }, { onSuccess: close })}
                onApprove={(id, notes, close) => approveLeaveM.mutate({ id, notes }, { onSuccess: close })}
                rejectPending={rejectLeaveM.isPending}
                approvePending={approveLeaveM.isPending}
              />
            ) : tab === 'claims' ? (
              <ClaimApprovalsTable
                columns={claimColumns}
                data={claimsQuery.data?.data ?? []}
                total={claimsQuery.data?.total}
                page={page}
                onPageChange={setPage}
                isLoading={claimsQuery.isLoading}
                isFetching={claimsQuery.isFetching && !claimsQuery.isLoading}
                resetFilterAction={resetFilterAction}
                canManageApprovals={canManageApprovals}
                selectedApprovalIds={selectedApprovalIds}
                onSelectedRowKeysChange={setSelectedApprovalIds}
                busyId={busyId}
                reviewNotes={reviewNotes}
                setReviewNotes={setReviewNotes}
                isSelfApproval={isSelfApproval}
                onEdit={(claim) => { setClaimEditor(claim); setShowClaimModal(true); }}
                onCancel={(id) => cancelClaimM.mutate(id)}
                onDelete={(id) => deleteClaimM.mutate(id)}
                onReject={(id, notes, close) => rejectClaimM.mutate({ id, notes }, { onSuccess: close })}
                onApprove={(id, notes, close) => approveClaimM.mutate({ id, notes }, { onSuccess: close })}
                rejectPending={rejectClaimM.isPending}
                approvePending={approveClaimM.isPending}
              />
            ) : (
              <OvertimeApprovalsTable
                columns={overtimeColumns}
                data={overtimeQuery.data?.data ?? []}
                total={overtimeQuery.data?.total}
                page={page}
                onPageChange={setPage}
                isLoading={overtimeQuery.isLoading}
                isFetching={overtimeQuery.isFetching && !overtimeQuery.isLoading}
                resetFilterAction={resetFilterAction}
                canManageApprovals={canManageApprovals}
                selectedApprovalIds={selectedApprovalIds}
                onSelectedRowKeysChange={setSelectedApprovalIds}
                busyId={busyId}
                reviewNotes={reviewNotes}
                setReviewNotes={setReviewNotes}
                isSelfApproval={isSelfApproval}
                onEdit={(ot) => { setOvertimeEditor(ot); setShowOvertimeModal(true); }}
                onCancel={(id) => cancelOvertimeM.mutate(id)}
                onDelete={(id) => deleteOvertimeM.mutate(id)}
                onReject={(id, notes, close) => rejectOvertimeM.mutate({ id, notes }, { onSuccess: close })}
                onApprove={(id, notes, close) => approveOvertimeM.mutate({ id, notes }, { onSuccess: close })}
                rejectPending={rejectOvertimeM.isPending}
                approvePending={approveOvertimeM.isPending}
              />
            )}
          </div>
        )}
        </>
        )}
      </div>

      <LeaveCrudModal
        open={showLeaveModal}
        onClose={() => {
          setShowLeaveModal(false);
          setLeaveEditor(null);
        }}
        item={leaveEditor}
        leaveTypes={leaveTypes}
        onSaved={() => {
          setShowLeaveModal(false);
          setLeaveEditor(null);
          refreshLeave();
          toast.success(t('approvals.savedSuccess'));
        }}
      />

      <ClaimCrudModal
        open={showClaimModal}
        onClose={() => {
          setShowClaimModal(false);
          setClaimEditor(null);
        }}
        item={claimEditor}
        onSaved={() => {
          setShowClaimModal(false);
          setClaimEditor(null);
          refreshClaims();
          toast.success(t('approvals.savedSuccess'));
        }}
      />

      <OvertimeCrudModal
        open={showOvertimeModal}
        onClose={() => {
          setShowOvertimeModal(false);
          setOvertimeEditor(null);
        }}
        item={overtimeEditor}
        onSaved={() => {
          setShowOvertimeModal(false);
          setOvertimeEditor(null);
          refreshOvertime();
          toast.success(t('approvals.savedSuccess'));
        }}
      />
    </>
  );
}
