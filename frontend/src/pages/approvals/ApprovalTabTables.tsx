import type { Dispatch, ReactNode, SetStateAction } from 'react';
import { useTranslation } from 'react-i18next';
import { useConfirm } from '@/lib/confirm';
import { CheckCircle, Clock, Loader2, XCircle } from 'lucide-react';
import { type ClaimWithEmployee, type LeaveRequestWithEmployee, type OvertimeWithEmployee } from '@/api/approvals';
import { AttachmentPreview } from '@/components/ui/AttachmentPreview';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatDate } from '@/lib/utils';
import { ActionButtons, RequestStatusBadge, SummaryField } from './ApprovalShared';
import {
  canCancelClaim,
  canCancelLeave,
  canCancelOvertime,
  canDeleteClaim,
  canDeleteLeave,
  canDeleteOvertime,
  canEditClaim,
  canEditLeave,
  canEditOvertime,
} from './approvalRules';
import { PER_PAGE, fmt, getInitials, otTypeMultiplier } from './approvalConfig';

const statusBadge = (status: string) => <RequestStatusBadge status={status} />;

interface ApprovalItemBase {
  id: string;
  employee_id: string;
  employee_name?: string | null;
  employee_number?: string | null;
  status: string;
  review_notes?: string | null;
  reviewed_at?: string | null;
}

export interface ApprovalTableCommonProps<T extends ApprovalItemBase> {
  columns: Column<T>[];
  data: T[];
  total: number | undefined;
  page: number;
  onPageChange: (p: number) => void;
  isLoading: boolean;
  isFetching?: boolean;
  resetFilterAction: ReactNode;
  canManageApprovals: boolean;
  selectedApprovalIds: string[];
  onSelectedRowKeysChange: (ids: string[]) => void;
  busyId: string | null;
  reviewNotes: Record<string, string>;
  setReviewNotes: Dispatch<SetStateAction<Record<string, string>>>;
  isSelfApproval: (empId: string) => boolean;
  onEdit: (item: T) => void;
  onCancel: (id: string) => void;
  onDelete: (id: string) => void;
  onReject: (id: string, notes: string | undefined, close: () => void) => void;
  onApprove: (id: string, notes: string | undefined, close: () => void) => void;
  rejectPending: boolean;
  approvePending: boolean;
}

type TranslateFn = ReturnType<typeof useTranslation>['t'];

interface ApprovalQueueDescriptor<T extends ApprovalItemBase> {
  emptyMessageKey: string;
  summaryTypeKey: string;
  selfApprovalKey: string;
  reviewInputPrefix: string;
  canEdit: (item: T) => boolean;
  canCancel: (item: T) => boolean;
  canDelete: (item: T) => boolean;
  cancelConfirmKey: string;
  deleteConfirmDescription: (item: T, t: TranslateFn) => string;
  renderSummaryBody: (item: T, t: TranslateFn) => ReactNode;
}

function ApprovalQueueTable<T extends ApprovalItemBase>({
  columns,
  data,
  total,
  page,
  onPageChange,
  isLoading,
  isFetching,
  resetFilterAction,
  canManageApprovals,
  selectedApprovalIds,
  onSelectedRowKeysChange,
  busyId,
  reviewNotes,
  setReviewNotes,
  isSelfApproval,
  onEdit,
  onCancel,
  onDelete,
  onReject,
  onApprove,
  rejectPending,
  approvePending,
  descriptor,
}: ApprovalTableCommonProps<T> & { descriptor: ApprovalQueueDescriptor<T> }) {
  const { t } = useTranslation();
  const confirmDialog = useConfirm();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);

  return (
    <DataTable
      columns={columns}
      data={data}
      total={total}
      page={page}
      onPageChange={onPageChange}
      perPage={PER_PAGE}
      isLoading={isLoading}
      isFetching={isFetching}
      emptyMessage={t(descriptor.emptyMessageKey)}
      emptyAction={resetFilterAction}
      emptyIcon={<Clock className="w-8 h-8 text-[var(--subtle-foreground)]" aria-hidden="true" />}
      selectable={canManageApprovals}
      selectedRowKeys={selectedApprovalIds}
      onSelectedRowKeysChange={onSelectedRowKeysChange}
      rowKey={(item) => item.id}
      mobileActionsLayout="footer"
      renderActions={
        canManageApprovals
          ? (item) => (
              <div className="flex flex-wrap items-center justify-between gap-2 w-full">
                {item.status === 'pending' && !isSelfApproval(item.employee_id) && (
                  <div className={isDesktop ? 'flex items-center gap-1' : 'flex items-center gap-1.5 flex-1'}>
                    <button
                      type="button"
                      onClick={() => onReject(item.id, reviewNotes[item.id], () => {})}
                      disabled={rejectPending || approvePending}
                      aria-label={t('common.reject')}
                      title={t('common.reject')}
                      className={
                        isDesktop
                          ? 'min-h-11 sm:min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]'
                          : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-xs font-medium hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]'
                      }
                    >
                      <XCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                      {!isDesktop && t('common.reject')}
                    </button>
                    <button
                      type="button"
                      onClick={() => onApprove(item.id, reviewNotes[item.id], () => {})}
                      disabled={approvePending || rejectPending}
                      aria-label={t('common.approve')}
                      title={t('common.approve')}
                      className={
                        isDesktop
                          ? 'min-h-11 sm:min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg bg-emerald-600 text-white hover:bg-emerald-700 disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]'
                          : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-emerald-600 text-white text-xs font-medium hover:bg-emerald-700 disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]'
                      }
                    >
                      <CheckCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                      {!isDesktop && t('common.approve')}
                    </button>
                  </div>
                )}
                <ActionButtons
                  itemLabel={item.employee_name ?? undefined}
                  disabled={busyId === item.id}
                  onEdit={descriptor.canEdit(item) ? () => onEdit(item) : undefined}
                  onCancel={
                    descriptor.canCancel(item)
                      ? async () => {
                          const ok = await confirmDialog({
                            description: t(descriptor.cancelConfirmKey),
                            confirmLabel: t('common.cancel'),
                            variant: 'warning',
                          });
                          if (ok) onCancel(item.id);
                        }
                      : undefined
                  }
                  onDelete={
                    descriptor.canDelete(item)
                      ? async () => {
                          const ok = await confirmDialog({
                            description: descriptor.deleteConfirmDescription(item, t),
                            variant: 'danger',
                          });
                          if (ok) onDelete(item.id);
                        }
                      : undefined
                  }
                />
              </div>
            )
          : undefined
      }
      summaryTitle={(item) =>
        t('approvals.summaryTitle', {
          name: item.employee_name,
          type: t(descriptor.summaryTypeKey),
        })
      }
      renderSummary={(item) => (
        <div className="space-y-5">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="flex items-center gap-3 min-w-0">
              <div className="w-11 h-11 rounded-full bg-[var(--surface-subtle)] border border-[var(--border)] flex items-center justify-center text-[var(--foreground)] font-semibold text-sm shrink-0">
                {getInitials(item.employee_name)}
              </div>
              <div className="min-w-0">
                <div className="font-semibold text-lg text-[var(--foreground)] break-words">
                  {item.employee_name}
                </div>
                <div className="text-sm text-[var(--muted-foreground)]">
                  {item.employee_number}
                </div>
              </div>
            </div>
            {statusBadge(item.status)}
          </div>

          {descriptor.renderSummaryBody(item, t)}

          {item.review_notes && (
            <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
              <SummaryField label={t('approvals.reviewNotes')} value={item.review_notes} />
              {item.reviewed_at && (
                <p className="text-xs text-[var(--muted-foreground)] mt-1">
                  {t('approvals.reviewedOn', { date: formatDate(item.reviewed_at) })}
                </p>
              )}
            </div>
          )}

          {canManageApprovals && item.status === 'pending' && (
            <div>
              <label
                htmlFor={`${descriptor.reviewInputPrefix}-${item.id}`}
                className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide block mb-1"
              >
                {t('approvals.reviewNotes')}
              </label>
              <textarea
                id={`${descriptor.reviewInputPrefix}-${item.id}`}
                placeholder={t('approvals.notesPlaceholder')}
                value={reviewNotes[item.id] || ''}
                onChange={(event) =>
                  setReviewNotes((prev) => ({ ...prev, [item.id]: event.target.value }))
                }
                rows={2}
                className="form-input resize-none"
              />
            </div>
          )}
        </div>
      )}
      renderSummaryFooter={
        canManageApprovals
          ? (item, close) =>
              item.status === 'pending' ? (
                <div className="flex flex-col-reverse sm:flex-row sm:flex-wrap items-stretch sm:items-center justify-end gap-3">
                  <button
                    type="button"
                    onClick={() => onReject(item.id, reviewNotes[item.id], close)}
                    disabled={rejectPending || approvePending}
                    className="btn-secondary w-full sm:w-auto text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/40 hover:!bg-red-50 dark:hover:!bg-red-500/15"
                  >
                    {rejectPending ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <XCircle className="w-4 h-4" aria-hidden="true" />
                    )}
                    {rejectPending ? t('common.rejecting') : t('common.reject')}
                  </button>
                  {isSelfApproval(item.employee_id) ? (
                    <p className="text-sm text-[var(--muted-foreground)] max-w-xs text-left sm:text-right">
                      {t(descriptor.selfApprovalKey)}
                    </p>
                  ) : (
                    <button
                      type="button"
                      onClick={() => onApprove(item.id, reviewNotes[item.id], close)}
                      disabled={approvePending || rejectPending}
                      className="btn-primary w-full sm:w-auto bg-emerald-600 hover:bg-emerald-700 text-white"
                    >
                      {approvePending ? (
                        <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                      ) : (
                        <CheckCircle className="w-4 h-4" aria-hidden="true" />
                      )}
                      {approvePending ? t('common.approving') : t('common.approve')}
                    </button>
                  )}
                </div>
              ) : null
          : undefined
      }
    />
  );
}

const leaveDescriptor: ApprovalQueueDescriptor<LeaveRequestWithEmployee> = {
  emptyMessageKey: 'approvals.noLeaveRequests',
  summaryTypeKey: 'approvals.leaveRequest',
  selfApprovalKey: 'approvals.selfApprovalLeave',
  reviewInputPrefix: 'review-leave',
  canEdit: canEditLeave,
  canCancel: canCancelLeave,
  canDelete: canDeleteLeave,
  cancelConfirmKey: 'approvals.cancelLeaveConfirm',
  deleteConfirmDescription: (_item, t) => t('approvals.deleteLeaveConfirm'),
  renderSummaryBody: (request, t) => (
    <>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 surface-panel p-4">
        <SummaryField label={t('approvals.leaveType')} value={request.leave_type_name || '\u2014'} />
        <SummaryField
          label={t('approvals.duration')}
          value={t('approvals.daysCount', { count: Number(request.days) })}
        />
        <SummaryField label={t('common.startDate')} value={formatDate(request.start_date)} />
        <SummaryField label={t('common.endDate')} value={formatDate(request.end_date)} />
      </div>

      {request.reason && <SummaryField label={t('common.reason')} value={request.reason} />}

      {request.attachment_url && (
        <div>
          <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide mb-1">
            {t('approvals.attachment')}
          </p>
          <AttachmentPreview url={request.attachment_url} name={request.attachment_name} />
        </div>
      )}
    </>
  ),
};

const claimDescriptor: ApprovalQueueDescriptor<ClaimWithEmployee> = {
  emptyMessageKey: 'approvals.noClaims',
  summaryTypeKey: 'approvals.expenseClaim',
  selfApprovalKey: 'approvals.selfApprovalClaim',
  reviewInputPrefix: 'review-claim',
  canEdit: canEditClaim,
  canCancel: canCancelClaim,
  canDelete: canDeleteClaim,
  cancelConfirmKey: 'approvals.cancelClaimConfirm',
  deleteConfirmDescription: (claim, t) =>
    claim.status === 'cancelled'
      ? t('approvals.deleteCancelledClaimConfirm')
      : t('approvals.deleteDraftClaimConfirm'),
  renderSummaryBody: (claim, t) => (
    <>
      <div className="surface-panel p-4 space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
          <div className="min-w-0">
            <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide">
              {t('approvals.claimTitle')}
            </p>
            <p className="text-base font-semibold text-[var(--foreground)] mt-0.5 break-words">
              {claim.title}
            </p>
          </div>
          <div className="sm:text-right shrink-0">
            <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide">
              {t('common.amount')}
            </p>
            <p className="text-xl font-bold text-[var(--foreground)] mt-0.5 tabular-nums">
              {fmt(claim.amount)}
            </p>
          </div>
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-3 border-t border-[var(--border)]">
          <SummaryField label={t('common.category')} value={claim.category || '\u2014'} />
          <SummaryField label={t('approvals.expenseDate')} value={formatDate(claim.expense_date)} />
        </div>
      </div>

      {claim.description && <SummaryField label={t('common.description')} value={claim.description} />}

      {claim.receipt_url && (
        <div>
          <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide mb-1">
            {t('approvals.receipt')}
          </p>
          <AttachmentPreview url={claim.receipt_url} name={claim.receipt_file_name} />
        </div>
      )}
    </>
  ),
};

const overtimeDescriptor: ApprovalQueueDescriptor<OvertimeWithEmployee> = {
  emptyMessageKey: 'approvals.noOvertime',
  summaryTypeKey: 'approvals.overtimeApplication',
  selfApprovalKey: 'approvals.selfApprovalOvertime',
  reviewInputPrefix: 'review-ot',
  canEdit: canEditOvertime,
  canCancel: canCancelOvertime,
  canDelete: canDeleteOvertime,
  cancelConfirmKey: 'approvals.cancelOvertimeConfirm',
  deleteConfirmDescription: (_item, t) => t('approvals.deleteOvertimeConfirm'),
  renderSummaryBody: (overtime, t) => (
    <>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 surface-panel p-4">
        <SummaryField label={t('common.date')} value={formatDate(overtime.ot_date)} />
        <SummaryField label={t('common.type')}>
          <span
            className={`text-sm font-medium mt-0.5 inline-block ${
              overtime.ot_type === 'public_holiday'
                ? 'text-red-700 dark:text-red-300'
                : overtime.ot_type === 'rest_day'
                  ? 'text-blue-700 dark:text-blue-300'
                  : 'text-[var(--foreground)]'
            }`}
          >
            {t(`enums.otType.${overtime.ot_type}`, { defaultValue: overtime.ot_type })} (
            {otTypeMultiplier(overtime.ot_type)})
          </span>
        </SummaryField>
        <SummaryField
          label={t('common.time')}
          value={`${overtime.start_time?.slice(0, 5)} \u2014 ${overtime.end_time?.slice(0, 5)}`}
        />
        <SummaryField
          label={t('approvals.duration')}
          value={t('approvals.hoursCount', { count: Number(overtime.hours) })}
        />
      </div>

      {overtime.reason && <SummaryField label={t('common.reason')} value={overtime.reason} />}
    </>
  ),
};

export type LeaveApprovalsTableProps = ApprovalTableCommonProps<LeaveRequestWithEmployee>;
export type ClaimApprovalsTableProps = ApprovalTableCommonProps<ClaimWithEmployee>;
export type OvertimeApprovalsTableProps = ApprovalTableCommonProps<OvertimeWithEmployee>;

export function LeaveApprovalsTable(props: LeaveApprovalsTableProps) {
  return <ApprovalQueueTable {...props} descriptor={leaveDescriptor} />;
}

export function ClaimApprovalsTable(props: ClaimApprovalsTableProps) {
  return <ApprovalQueueTable {...props} descriptor={claimDescriptor} />;
}

export function OvertimeApprovalsTable(props: OvertimeApprovalsTableProps) {
  return <ApprovalQueueTable {...props} descriptor={overtimeDescriptor} />;
}
