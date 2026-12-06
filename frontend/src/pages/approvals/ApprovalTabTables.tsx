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
import { canCancelClaim, canCancelLeave, canCancelOvertime, canDeleteClaim, canDeleteLeave, canDeleteOvertime, canEditClaim, canEditLeave, canEditOvertime } from './approvalRules';
import { PER_PAGE, fmt, getInitials, otTypeMultiplier } from './approvalConfig';

const statusBadge = (status: string) => <RequestStatusBadge status={status} />;

export interface LeaveApprovalsTableProps {
  columns: Column<LeaveRequestWithEmployee>[];
  data: LeaveRequestWithEmployee[];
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
  onEdit: (r: LeaveRequestWithEmployee) => void;
  onCancel: (id: string) => void;
  onDelete: (id: string) => void;
  onReject: (id: string, notes: string | undefined, close: () => void) => void;
  onApprove: (id: string, notes: string | undefined, close: () => void) => void;
  rejectPending: boolean;
  approvePending: boolean;
}

export function LeaveApprovalsTable({
  columns, data, total, page, onPageChange, isLoading, isFetching, resetFilterAction,
  canManageApprovals, selectedApprovalIds, onSelectedRowKeysChange, busyId,
  reviewNotes, setReviewNotes, isSelfApproval, onEdit, onCancel, onDelete,
  onReject, onApprove, rejectPending, approvePending,
}: LeaveApprovalsTableProps) {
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
            emptyMessage={t('approvals.noLeaveRequests')}
            emptyAction={resetFilterAction}
            emptyIcon={<Clock className="w-8 h-8 text-gray-300 dark:text-slate-600" aria-hidden="true" />}
            selectable={canManageApprovals}
            selectedRowKeys={selectedApprovalIds}
            onSelectedRowKeysChange={onSelectedRowKeysChange}
            rowKey={(request) => request.id}
            mobileActionsLayout="footer"
            renderActions={
              canManageApprovals
                ? (request) => (
                    <div className="flex flex-wrap items-center justify-between gap-2 w-full">
                      {request.status === 'pending' && !isSelfApproval(request.employee_id) && (
                        <div className={isDesktop ? 'flex items-center gap-1' : 'flex items-center gap-1.5 flex-1'}>
                          <button
                            type="button"
                            onClick={() => onReject(request.id, reviewNotes[request.id], () => {})}
                            disabled={rejectPending || approvePending}
                            aria-label={t('common.reject')}
                            title={t('common.reject')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-xs font-medium hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                            }
                          >
                            <XCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.reject')}
                          </button>
                          <button
                            type="button"
                            onClick={() => onApprove(request.id, reviewNotes[request.id], () => {})}
                            disabled={approvePending || rejectPending}
                            aria-label={t('common.approve')}
                            title={t('common.approve')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg bg-emerald-600 text-white hover:bg-emerald-700 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-emerald-600 text-white text-xs font-medium hover:bg-emerald-700 disabled:opacity-50'
                            }
                          >
                            <CheckCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.approve')}
                          </button>
                        </div>
                      )}
                      <ActionButtons
                        itemLabel={request.employee_name ?? undefined}
                        disabled={busyId === request.id}
                        onEdit={canEditLeave(request) ? () => {
                          onEdit(request);
                        } : undefined}
                        onCancel={canCancelLeave(request) ? async () => {
                          const ok = await confirmDialog({
                            description: t('approvals.cancelLeaveConfirm'),
                            confirmLabel: t('common.cancel'),
                            variant: 'warning',
                          });
                          if (ok) {
                            onCancel(request.id);
                          }
                        } : undefined}
                        onDelete={canDeleteLeave(request) ? async () => {
                          const ok = await confirmDialog({
                            description: t('approvals.deleteLeaveConfirm'),
                            variant: 'danger',
                          });
                          if (ok) {
                            onDelete(request.id);
                          }
                        } : undefined}
                      />
                    </div>
                  )
                : undefined
            }
            summaryTitle={(request) => t('approvals.summaryTitle', { name: request.employee_name, type: t('approvals.leaveRequest') })}
            renderSummary={(request) => (
              <div className="space-y-5">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-11 h-11 rounded-full bg-gray-100 dark:bg-slate-800 flex items-center justify-center text-gray-900 dark:text-slate-100 font-semibold text-sm shrink-0">
                      {getInitials(request.employee_name)}
                    </div>
                    <div className="min-w-0">
                      <div className="font-semibold text-lg text-gray-900 dark:text-slate-100 break-words">{request.employee_name}</div>
                      <div className="text-sm text-gray-500 dark:text-slate-400">{request.employee_number}</div>
                    </div>
                  </div>
                  {statusBadge(request.status)}
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 bg-gray-50 dark:bg-slate-800/70 rounded-lg p-4">
                  <SummaryField label={t('approvals.leaveType')} value={request.leave_type_name || '\u2014'} />
                  <SummaryField label={t('approvals.duration')} value={t('approvals.daysCount', { count: Number(request.days) })} />
                  <SummaryField label={t('common.startDate')} value={formatDate(request.start_date)} />
                  <SummaryField label={t('common.endDate')} value={formatDate(request.end_date)} />
                </div>

                {request.reason && <SummaryField label={t('common.reason')} value={request.reason} />}

                {request.attachment_url && (
                  <div>
                    <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide mb-1">{t('approvals.attachment')}</p>
                    <AttachmentPreview url={request.attachment_url} name={request.attachment_name} />
                  </div>
                )}

                {request.review_notes && (
                  <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
                    <SummaryField label={t('approvals.reviewNotes')} value={request.review_notes} />
                    {request.reviewed_at && <p className="text-xs text-gray-500 dark:text-slate-400 mt-1">{t('approvals.reviewedOn', { date: formatDate(request.reviewed_at) })}</p>}
                  </div>
                )}

                {canManageApprovals && request.status === 'pending' && (
                  <div>
                    <label htmlFor={`review-leave-${request.id}`} className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide block mb-1">
                      {t('approvals.reviewNotes')}
                    </label>
                    <textarea
                      id={`review-leave-${request.id}`}
                      placeholder={t('approvals.notesPlaceholder')}
                      value={reviewNotes[request.id] || ''}
                      onChange={(event) => setReviewNotes((prev) => ({ ...prev, [request.id]: event.target.value }))}
                      rows={2}
                      className="form-input resize-none"
                    />
                  </div>
                )}
              </div>
            )}
            renderSummaryFooter={
              canManageApprovals
                ? (request, close) =>
                    request.status === 'pending' ? (
                      <div className="flex flex-col-reverse sm:flex-row sm:flex-wrap items-stretch sm:items-center justify-end gap-3">
                        <button
                          type="button"
                          onClick={() => onReject(request.id, reviewNotes[request.id], close)}
                          disabled={rejectPending || approvePending}
                          className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-4 py-2.5 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-sm font-medium rounded-lg hover:bg-red-50 dark:hover:bg-red-500/15 hover:border-red-300 dark:hover:border-red-400/60 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {rejectPending ? (
                            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <XCircle className="w-4 h-4" aria-hidden="true" />
                          )}
                          {rejectPending ? t('common.rejecting') : t('common.reject')}
                        </button>
                        {isSelfApproval(request.employee_id) ? (
                          <p className="text-sm text-gray-500 dark:text-slate-400 max-w-xs text-left sm:text-right">
                            {t('approvals.selfApprovalLeave')}
                          </p>
                        ) : (
                          <button
                            type="button"
                            onClick={() => onApprove(request.id, reviewNotes[request.id], close)}
                            disabled={approvePending || rejectPending}
                            className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-5 py-2.5 bg-emerald-600 text-white text-sm font-medium rounded-lg hover:bg-emerald-700 disabled:opacity-50 transition-colors shadow-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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

export interface ClaimApprovalsTableProps {
  columns: Column<ClaimWithEmployee>[];
  data: ClaimWithEmployee[];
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
  onEdit: (c: ClaimWithEmployee) => void;
  onCancel: (id: string) => void;
  onDelete: (id: string) => void;
  onReject: (id: string, notes: string | undefined, close: () => void) => void;
  onApprove: (id: string, notes: string | undefined, close: () => void) => void;
  rejectPending: boolean;
  approvePending: boolean;
}

export function ClaimApprovalsTable({
  columns, data, total, page, onPageChange, isLoading, isFetching, resetFilterAction,
  canManageApprovals, selectedApprovalIds, onSelectedRowKeysChange, busyId,
  reviewNotes, setReviewNotes, isSelfApproval, onEdit, onCancel, onDelete,
  onReject, onApprove, rejectPending, approvePending,
}: ClaimApprovalsTableProps) {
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
            emptyMessage={t('approvals.noClaims')}
            emptyAction={resetFilterAction}
            emptyIcon={<Clock className="w-8 h-8 text-gray-300 dark:text-slate-600" aria-hidden="true" />}
            selectable={canManageApprovals}
            selectedRowKeys={selectedApprovalIds}
            onSelectedRowKeysChange={onSelectedRowKeysChange}
            rowKey={(claim) => claim.id}
            mobileActionsLayout="footer"
            renderActions={
              canManageApprovals
                ? (claim) => (
                    <div className="flex flex-wrap items-center justify-between gap-2 w-full">
                      {claim.status === 'pending' && !isSelfApproval(claim.employee_id) && (
                        <div className={isDesktop ? 'flex items-center gap-1' : 'flex items-center gap-1.5 flex-1'}>
                          <button
                            type="button"
                            onClick={() => onReject(claim.id, reviewNotes[claim.id], () => {})}
                            disabled={rejectPending || approvePending}
                            aria-label={t('common.reject')}
                            title={t('common.reject')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-xs font-medium hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                            }
                          >
                            <XCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.reject')}
                          </button>
                          <button
                            type="button"
                            onClick={() => onApprove(claim.id, reviewNotes[claim.id], () => {})}
                            disabled={approvePending || rejectPending}
                            aria-label={t('common.approve')}
                            title={t('common.approve')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg bg-emerald-600 text-white hover:bg-emerald-700 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-emerald-600 text-white text-xs font-medium hover:bg-emerald-700 disabled:opacity-50'
                            }
                          >
                            <CheckCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.approve')}
                          </button>
                        </div>
                      )}
                      <ActionButtons
                        itemLabel={claim.employee_name ?? undefined}
                        disabled={busyId === claim.id}
                        onEdit={canEditClaim(claim) ? () => {
                          onEdit(claim);
                        } : undefined}
                        onCancel={canCancelClaim(claim) ? async () => {
                          const ok = await confirmDialog({
                            description: t('approvals.cancelClaimConfirm'),
                            confirmLabel: t('common.cancel'),
                            variant: 'warning',
                          });
                          if (ok) {
                            onCancel(claim.id);
                          }
                        } : undefined}
                        onDelete={canDeleteClaim(claim) ? async () => {
                          const message = claim.status === 'cancelled'
                            ? t('approvals.deleteCancelledClaimConfirm')
                            : t('approvals.deleteDraftClaimConfirm');
                          const ok = await confirmDialog({
                            description: message,
                            variant: 'danger',
                          });
                          if (ok) {
                            onDelete(claim.id);
                          }
                        } : undefined}
                      />
                    </div>
                  )
                : undefined
            }
            summaryTitle={(claim) => t('approvals.summaryTitle', { name: claim.employee_name, type: t('approvals.expenseClaim') })}
            renderSummary={(claim) => (
              <div className="space-y-5">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-11 h-11 rounded-full bg-gray-100 dark:bg-slate-800 flex items-center justify-center text-gray-900 dark:text-slate-100 font-semibold text-sm shrink-0">
                      {getInitials(claim.employee_name)}
                    </div>
                    <div className="min-w-0">
                      <div className="font-semibold text-lg text-gray-900 dark:text-slate-100 break-words">{claim.employee_name}</div>
                      <div className="text-sm text-gray-500 dark:text-slate-400">{claim.employee_number}</div>
                    </div>
                  </div>
                  {statusBadge(claim.status)}
                </div>

                <div className="bg-gray-50 dark:bg-slate-800/70 rounded-lg p-4 space-y-4">
                  <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                    <div className="min-w-0">
                      <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('approvals.claimTitle')}</p>
                      <p className="text-base font-semibold text-gray-900 dark:text-slate-100 mt-0.5 break-words">{claim.title}</p>
                    </div>
                    <div className="sm:text-right shrink-0">
                      <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide">{t('common.amount')}</p>
                      <p className="text-xl font-bold text-gray-900 dark:text-slate-100 mt-0.5 tabular-nums">{fmt(claim.amount)}</p>
                    </div>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-3 border-t border-gray-200 dark:border-slate-700">
                    <SummaryField label={t('common.category')} value={claim.category || '\u2014'} />
                    <SummaryField label={t('approvals.expenseDate')} value={formatDate(claim.expense_date)} />
                  </div>
                </div>

                {claim.description && <SummaryField label={t('common.description')} value={claim.description} />}

                {claim.receipt_url && (
                  <div>
                    <p className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide mb-1">{t('approvals.receipt')}</p>
                    <AttachmentPreview url={claim.receipt_url} name={claim.receipt_file_name} />
                  </div>
                )}

                {claim.review_notes && (
                  <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
                    <SummaryField label={t('approvals.reviewNotes')} value={claim.review_notes} />
                    {claim.reviewed_at && <p className="text-xs text-gray-500 dark:text-slate-400 mt-1">{t('approvals.reviewedOn', { date: formatDate(claim.reviewed_at) })}</p>}
                  </div>
                )}

                {canManageApprovals && claim.status === 'pending' && (
                  <div>
                    <label htmlFor={`review-claim-${claim.id}`} className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide block mb-1">
                      {t('approvals.reviewNotes')}
                    </label>
                    <textarea
                      id={`review-claim-${claim.id}`}
                      placeholder={t('approvals.notesPlaceholder')}
                      value={reviewNotes[claim.id] || ''}
                      onChange={(event) => setReviewNotes((prev) => ({ ...prev, [claim.id]: event.target.value }))}
                      rows={2}
                      className="form-input resize-none"
                    />
                  </div>
                )}
              </div>
            )}
            renderSummaryFooter={
              canManageApprovals
                ? (claim, close) =>
                    claim.status === 'pending' ? (
                      <div className="flex flex-col-reverse sm:flex-row sm:flex-wrap items-stretch sm:items-center justify-end gap-3">
                        <button
                          type="button"
                          onClick={() => onReject(claim.id, reviewNotes[claim.id], close)}
                          disabled={rejectPending || approvePending}
                          className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-4 py-2.5 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-sm font-medium rounded-lg hover:bg-red-50 dark:hover:bg-red-500/15 hover:border-red-300 dark:hover:border-red-400/60 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {rejectPending ? (
                            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <XCircle className="w-4 h-4" aria-hidden="true" />
                          )}
                          {rejectPending ? t('common.rejecting') : t('common.reject')}
                        </button>
                        {isSelfApproval(claim.employee_id) ? (
                          <p className="text-sm text-gray-500 dark:text-slate-400 max-w-xs text-left sm:text-right">
                            {t('approvals.selfApprovalClaim')}
                          </p>
                        ) : (
                          <button
                            type="button"
                            onClick={() => onApprove(claim.id, reviewNotes[claim.id], close)}
                            disabled={approvePending || rejectPending}
                            className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-5 py-2.5 bg-emerald-600 text-white text-sm font-medium rounded-lg hover:bg-emerald-700 disabled:opacity-50 transition-colors shadow-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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

export interface OvertimeApprovalsTableProps {
  columns: Column<OvertimeWithEmployee>[];
  data: OvertimeWithEmployee[];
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
  onEdit: (o: OvertimeWithEmployee) => void;
  onCancel: (id: string) => void;
  onDelete: (id: string) => void;
  onReject: (id: string, notes: string | undefined, close: () => void) => void;
  onApprove: (id: string, notes: string | undefined, close: () => void) => void;
  rejectPending: boolean;
  approvePending: boolean;
}

export function OvertimeApprovalsTable({
  columns, data, total, page, onPageChange, isLoading, isFetching, resetFilterAction,
  canManageApprovals, selectedApprovalIds, onSelectedRowKeysChange, busyId,
  reviewNotes, setReviewNotes, isSelfApproval, onEdit, onCancel, onDelete,
  onReject, onApprove, rejectPending, approvePending,
}: OvertimeApprovalsTableProps) {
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
            emptyMessage={t('approvals.noOvertime')}
            emptyAction={resetFilterAction}
            emptyIcon={<Clock className="w-8 h-8 text-gray-300 dark:text-slate-600" aria-hidden="true" />}
            selectable={canManageApprovals}
            selectedRowKeys={selectedApprovalIds}
            onSelectedRowKeysChange={onSelectedRowKeysChange}
            rowKey={(overtime) => overtime.id}
            mobileActionsLayout="footer"
            renderActions={
              canManageApprovals
                ? (overtime) => (
                    <div className="flex flex-wrap items-center justify-between gap-2 w-full">
                      {overtime.status === 'pending' && !isSelfApproval(overtime.employee_id) && (
                        <div className={isDesktop ? 'flex items-center gap-1' : 'flex items-center gap-1.5 flex-1'}>
                          <button
                            type="button"
                            onClick={() => onReject(overtime.id, reviewNotes[overtime.id], () => {})}
                            disabled={rejectPending || approvePending}
                            aria-label={t('common.reject')}
                            title={t('common.reject')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-xs font-medium hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50'
                            }
                          >
                            <XCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.reject')}
                          </button>
                          <button
                            type="button"
                            onClick={() => onApprove(overtime.id, reviewNotes[overtime.id], () => {})}
                            disabled={approvePending || rejectPending}
                            aria-label={t('common.approve')}
                            title={t('common.approve')}
                            className={
                              isDesktop
                                ? 'min-h-8 inline-flex items-center justify-center p-1.5 rounded-lg bg-emerald-600 text-white hover:bg-emerald-700 disabled:opacity-50'
                                : 'min-h-11 flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-emerald-600 text-white text-xs font-medium hover:bg-emerald-700 disabled:opacity-50'
                            }
                          >
                            <CheckCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                            {!isDesktop && t('common.approve')}
                          </button>
                        </div>
                      )}
                      <ActionButtons
                        itemLabel={overtime.employee_name ?? undefined}
                        disabled={busyId === overtime.id}
                        onEdit={canEditOvertime(overtime) ? () => {
                          onEdit(overtime);
                        } : undefined}
                        onCancel={canCancelOvertime(overtime) ? async () => {
                          const ok = await confirmDialog({
                            description: t('approvals.cancelOvertimeConfirm'),
                            confirmLabel: t('common.cancel'),
                            variant: 'warning',
                          });
                          if (ok) {
                            onCancel(overtime.id);
                          }
                        } : undefined}
                        onDelete={canDeleteOvertime(overtime) ? async () => {
                          const ok = await confirmDialog({
                            description: t('approvals.deleteOvertimeConfirm'),
                            variant: 'danger',
                          });
                          if (ok) {
                            onDelete(overtime.id);
                          }
                        } : undefined}
                      />
                    </div>
                  )
                : undefined
            }
            summaryTitle={(overtime) => t('approvals.summaryTitle', { name: overtime.employee_name, type: t('approvals.overtimeApplication') })}
            renderSummary={(overtime) => (
              <div className="space-y-5">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-11 h-11 rounded-full bg-gray-100 dark:bg-slate-800 flex items-center justify-center text-gray-900 dark:text-slate-100 font-semibold text-sm shrink-0">
                      {getInitials(overtime.employee_name)}
                    </div>
                    <div className="min-w-0">
                      <div className="font-semibold text-lg text-gray-900 dark:text-slate-100 break-words">{overtime.employee_name}</div>
                      <div className="text-sm text-gray-500 dark:text-slate-400">{overtime.employee_number}</div>
                    </div>
                  </div>
                  {statusBadge(overtime.status)}
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 bg-gray-50 dark:bg-slate-800/70 rounded-lg p-4">
                  <SummaryField label={t('common.date')} value={formatDate(overtime.ot_date)} />
                  <SummaryField label={t('common.type')}>
                    <span
                      className={`text-sm font-medium mt-0.5 inline-block ${
                        overtime.ot_type === 'public_holiday'
                          ? 'text-red-700 dark:text-red-300'
                          : overtime.ot_type === 'rest_day'
                            ? 'text-blue-700 dark:text-blue-300'
                            : 'text-gray-900 dark:text-slate-100'
                      }`}
                    >
                      {t(`enums.otType.${overtime.ot_type}`, { defaultValue: overtime.ot_type })} ({otTypeMultiplier(overtime.ot_type)})
                    </span>
                  </SummaryField>
                  <SummaryField label={t('common.time')} value={`${overtime.start_time?.slice(0, 5)} \u2014 ${overtime.end_time?.slice(0, 5)}`} />
                  <SummaryField label={t('approvals.duration')} value={t('approvals.hoursCount', { count: Number(overtime.hours) })} />
                </div>

                {overtime.reason && <SummaryField label={t('common.reason')} value={overtime.reason} />}

                {overtime.review_notes && (
                  <div className="bg-amber-50 dark:bg-amber-500/10 border border-amber-100 dark:border-amber-500/30 rounded-lg p-4">
                    <SummaryField label={t('approvals.reviewNotes')} value={overtime.review_notes} />
                    {overtime.reviewed_at && <p className="text-xs text-gray-500 dark:text-slate-400 mt-1">{t('approvals.reviewedOn', { date: formatDate(overtime.reviewed_at) })}</p>}
                  </div>
                )}

                {canManageApprovals && overtime.status === 'pending' && (
                  <div>
                    <label htmlFor={`review-ot-${overtime.id}`} className="text-xs text-gray-500 dark:text-slate-400 uppercase tracking-wide block mb-1">
                      {t('approvals.reviewNotes')}
                    </label>
                    <textarea
                      id={`review-ot-${overtime.id}`}
                      placeholder={t('approvals.notesPlaceholder')}
                      value={reviewNotes[overtime.id] || ''}
                      onChange={(event) => setReviewNotes((prev) => ({ ...prev, [overtime.id]: event.target.value }))}
                      rows={2}
                      className="form-input resize-none"
                    />
                  </div>
                )}
              </div>
            )}
            renderSummaryFooter={
              canManageApprovals
                ? (overtime, close) =>
                    overtime.status === 'pending' ? (
                      <div className="flex flex-col-reverse sm:flex-row sm:flex-wrap items-stretch sm:items-center justify-end gap-3">
                        <button
                          type="button"
                          onClick={() => onReject(overtime.id, reviewNotes[overtime.id], close)}
                          disabled={rejectPending || approvePending}
                          className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-4 py-2.5 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/40 text-red-600 dark:text-red-400 text-sm font-medium rounded-lg hover:bg-red-50 dark:hover:bg-red-500/15 hover:border-red-300 dark:hover:border-red-400/60 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {rejectPending ? (
                            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <XCircle className="w-4 h-4" aria-hidden="true" />
                          )}
                          {rejectPending ? t('common.rejecting') : t('common.reject')}
                        </button>
                        {isSelfApproval(overtime.employee_id) ? (
                          <p className="text-sm text-gray-500 dark:text-slate-400 max-w-xs text-left sm:text-right">
                            {t('approvals.selfApprovalOvertime')}
                          </p>
                        ) : (
                          <button
                            type="button"
                            onClick={() => onApprove(overtime.id, reviewNotes[overtime.id], close)}
                            disabled={approvePending || rejectPending}
                            className="min-h-11 w-full sm:w-auto flex items-center justify-center gap-2 px-5 py-2.5 bg-emerald-600 text-white text-sm font-medium rounded-lg hover:bg-emerald-700 disabled:opacity-50 transition-colors shadow-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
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
