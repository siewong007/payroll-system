import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { CheckCircle, Loader2, Plus, ShieldCheck, Trash2, Users, XCircle } from 'lucide-react';
import {
  approveProfileChangeRequest,
  approveSalaryChange,
  createApprovalDelegation,
  createApprovalRule,
  deleteApprovalDelegation,
  deleteApprovalRule,
  listApprovalDelegations,
  listApprovalRules,
  listPendingSalaryChanges,
  listProfileChangeRequests,
  rejectProfileChangeRequest,
  rejectSalaryChange,
  updateApprovalRule,
  type ApprovalRule,
} from '@/api/approvals';
import { listUsers } from '@/api/admin';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { useAuth } from '@/context/AuthContext';
import { usePermissions } from '@/hooks/usePermissions';
import { useConfirm } from '@/lib/confirm';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage, parseRmToSen, todayLocalDate } from '@/lib/utils';
import { RequestStatusBadge } from '@/pages/approvals/ApprovalShared';

function formatChangePayloadSummary(payload: Record<string, unknown>): string {
  const entries = Object.entries(payload).filter(([, v]) => v !== null && v !== undefined && v !== '');
  if (entries.length === 0) return '—';
  return entries.map(([k, v]) => `${k}: ${String(v)}`).join(' · ');
}

export function SalaryChangesPanel() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can } = usePermissions();
  const [notesById, setNotesById] = useState<Record<string, string>>({});

  const canReviewSalary =
    can('approve_payroll') || (can('manage_employees') && can('view_salary_history'));
  const isSuperAdmin = (user?.roles ?? []).includes('super_admin');

  const query = useQuery({
    queryKey: ['approvals-salary-changes'],
    queryFn: listPendingSalaryChanges,
  });

  const approveM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => approveSalaryChange(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approvals-salary-changes'] });
      toast.success(t('approvals.approvedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rejectM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) => rejectSalaryChange(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approvals-salary-changes'] });
      toast.success(t('approvals.rejectedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  if (query.isLoading) {
    return (
      <div className="card py-8 text-center text-sm text-[var(--muted-foreground)]">
        <Loader2 className="w-5 h-5 animate-spin inline mr-2" aria-hidden="true" />
        {t('common.loading')}
      </div>
    );
  }

  const rows = query.data ?? [];
  if (rows.length === 0) {
    return (
      <div className="card">
        <EmptyState
          compact
          icon={ShieldCheck}
          title={t('approvals.salaryChanges.empty')}
        />
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {rows.map((item) => {
        const selfCreated = Boolean(user?.id) && item.created_by === user?.id && !isSuperAdmin;
        return (
          <div key={item.id} className="card space-y-3">
            <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
              <div>
                <div className="font-semibold text-sm text-[var(--foreground)]">
                  {item.employee_name} ({item.employee_number})
                </div>
                <div className="text-xs text-[var(--muted-foreground)]">
                  {formatMYR(item.old_salary)} → {formatMYR(item.new_salary)} · {t('approvals.salaryChanges.effectiveOn', { date: formatDate(item.effective_date) })}
                </div>
                {item.reason && (
                  <div className="text-xs text-[var(--muted-foreground)] mt-1">{item.reason}</div>
                )}
              </div>
              <RequestStatusBadge status={item.approval_status} />
            </div>

            {canReviewSalary && (
              <div className="flex flex-col sm:flex-row gap-2 pt-2 border-t border-[var(--border)]">
                <input
                  type="text"
                  value={notesById[item.id] ?? ''}
                  onChange={(e) => setNotesById((prev) => ({ ...prev, [item.id]: e.target.value }))}
                  placeholder={t('approvals.reviewNotesPlaceholder')}
                  aria-label={t('approvals.reviewNotesPlaceholder')}
                  className="form-input py-1.5 text-sm flex-1"
                />
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={selfCreated || rejectM.isPending || approveM.isPending}
                    title={selfCreated ? t('approvals.salaryChanges.makerCheckerHint') : undefined}
                    onClick={() => rejectM.mutate({ id: item.id, notes: notesById[item.id] })}
                    className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50"
                  >
                    <XCircle className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('common.reject')}
                  </button>
                  <button
                    type="button"
                    disabled={selfCreated || approveM.isPending || rejectM.isPending}
                    title={selfCreated ? t('approvals.salaryChanges.makerCheckerHint') : undefined}
                    onClick={() => approveM.mutate({ id: item.id, notes: notesById[item.id] })}
                    className="btn-primary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs bg-emerald-600 hover:bg-emerald-700 text-white disabled:opacity-50"
                  >
                    <CheckCircle className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('common.approve')}
                  </button>
                </div>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

export function ProfileChangesPanel() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can } = usePermissions();
  const [statusFilter, setStatusFilter] = useState<'pending' | 'approved' | 'rejected' | ''>('pending');
  const [notesById, setNotesById] = useState<Record<string, string>>({});

  const canManageEmployees = can('manage_employees');
  const isSuperAdmin = (user?.roles ?? []).includes('super_admin');

  const query = useQuery({
    queryKey: ['approvals-profile-changes', statusFilter],
    queryFn: () => listProfileChangeRequests(statusFilter || undefined),
  });

  const approveM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) =>
      approveProfileChangeRequest(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approvals-profile-changes'] });
      toast.success(t('approvals.approvedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rejectM = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) =>
      rejectProfileChangeRequest(id, notes),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approvals-profile-changes'] });
      toast.success(t('approvals.rejectedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rows = query.data ?? [];

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-2">
        {(['pending', 'approved', 'rejected', ''] as const).map((status) => (
          <button
            key={status || 'all'}
            type="button"
            aria-pressed={statusFilter === status}
            onClick={() => setStatusFilter(status)}
            className={`px-3 py-1.5 rounded-full text-xs font-medium border transition-colors ${
              statusFilter === status
                ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] border-transparent'
                : 'bg-[var(--card)] text-[var(--muted-foreground)] border-[var(--border)]'
            }`}
          >
            {status ? t(`enums.requestStatus.${status}`) : t('common.all')}
          </button>
        ))}
      </div>

      {query.isLoading ? (
        <div className="card py-8 text-center text-sm text-[var(--muted-foreground)]">
          <Loader2 className="w-5 h-5 animate-spin inline mr-2" aria-hidden="true" />
          {t('common.loading')}
        </div>
      ) : rows.length === 0 ? (
        <div className="card">
          <EmptyState compact icon={Users} title={t('approvals.profileChanges.empty')} />
        </div>
      ) : (
        <div className="space-y-3">
          {rows.map((req) => {
            const selfReq = Boolean(user?.id) && req.requested_by === user?.id && !isSuperAdmin;
            return (
              <div key={req.id} className="card space-y-2.5">
                <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                  <div>
                    <div className="font-semibold text-sm text-[var(--foreground)]">
                      {req.employee_name || req.employee_id}{' '}
                      {req.employee_number ? `(${req.employee_number})` : ''}
                    </div>
                    <div className="text-xs font-medium text-[var(--accent-1)] mt-0.5">
                      {t(`approvals.profileChanges.types.${req.request_type}`, {
                        defaultValue: req.request_type,
                      })}
                    </div>
                  </div>
                  <RequestStatusBadge status={req.status} />
                </div>

                <div className="text-xs text-[var(--foreground)] bg-[var(--surface-subtle)] rounded-lg px-3 py-2 break-words">
                  {formatChangePayloadSummary(req.payload)}
                </div>

                {req.reason && (
                  <p className="text-xs text-[var(--muted-foreground)]">{req.reason}</p>
                )}

                {req.status === 'pending' && canManageEmployees && (
                  <div className="flex flex-col sm:flex-row gap-2 pt-2 border-t border-[var(--border)]">
                    <input
                      type="text"
                      value={notesById[req.id] ?? ''}
                      onChange={(e) =>
                        setNotesById((prev) => ({ ...prev, [req.id]: e.target.value }))
                      }
                      placeholder={t('approvals.reviewNotesPlaceholder')}
                      aria-label={t('approvals.reviewNotesPlaceholder')}
                      className="form-input py-1.5 text-sm flex-1"
                    />
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        disabled={selfReq || rejectM.isPending || approveM.isPending}
                        onClick={() => rejectM.mutate({ id: req.id, notes: notesById[req.id] })}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50"
                      >
                        <XCircle className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.reject')}
                      </button>
                      <button
                        type="button"
                        disabled={selfReq || approveM.isPending || rejectM.isPending}
                        onClick={() => approveM.mutate({ id: req.id, notes: notesById[req.id] })}
                        className="btn-primary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs bg-emerald-600 hover:bg-emerald-700 text-white disabled:opacity-50"
                      >
                        <CheckCircle className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.approve')}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function RulesAndDelegationsPanel() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can } = usePermissions();

  const canManageApprovals = can('manage_approvals');
  const canViewDirectory = can('view_user_directory') || can('manage_users');
  const today = todayLocalDate();

  // Rule form
  const [ruleEntity, setRuleEntity] = useState<'leave' | 'claim' | 'overtime'>('claim');
  const [ruleMinAmountRm, setRuleMinAmountRm] = useState('500');
  const [ruleMinDays, setRuleMinDays] = useState('0');
  const [ruleLevels, setRuleLevels] = useState<number>(2);
  const [ruleEscalateRole, setRuleEscalateRole] = useState<string>('finance');

  // Delegation form
  const [delegateUserId, setDelegateUserId] = useState('');
  const [delegationScope, setDelegationScope] = useState<'all' | 'leave' | 'claim' | 'overtime'>('all');
  const [startsAt, setStartsAt] = useState(today);
  const [endsAt, setEndsAt] = useState(today);
  const [delegationReason, setDelegationReason] = useState('');

  const rulesQuery = useQuery({
    queryKey: ['approval-rules'],
    queryFn: listApprovalRules,
  });

  const delegationsQuery = useQuery({
    queryKey: ['approval-delegations'],
    queryFn: listApprovalDelegations,
  });

  const directoryQuery = useQuery({
    queryKey: ['approval-delegate-users', user?.company_id],
    queryFn: () => listUsers({ companyId: user?.company_id ?? undefined, perPage: 100 }),
    enabled: canViewDirectory && Boolean(user?.company_id),
  });

  const createRuleM = useMutation({
    mutationFn: () =>
      createApprovalRule({
        entity_type: ruleEntity,
        min_amount_sen:
          ruleEntity === 'claim' ? (parseRmToSen(ruleMinAmountRm || '0') ?? 0) : 0,
        min_days: ruleEntity !== 'claim' ? Math.max(0, Number(ruleMinDays || '0')) : 0,
        required_levels: ruleLevels,
        escalate_role: ruleEscalateRole || null,
        is_active: true,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approval-rules'] });
      toast.success(t('approvals.governance.ruleSaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const toggleRuleM = useMutation({
    mutationFn: (rule: ApprovalRule) =>
      updateApprovalRule(rule.id, { is_active: !rule.is_active }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approval-rules'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const deleteRuleM = useMutation({
    mutationFn: deleteApprovalRule,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approval-rules'] });
      toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const createDelegationM = useMutation({
    mutationFn: () =>
      createApprovalDelegation({
        delegate_user_id: delegateUserId,
        scope: delegationScope,
        starts_at: startsAt,
        ends_at: endsAt,
        reason: delegationReason.trim() || undefined,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approval-delegations'] });
      setDelegationReason('');
      toast.success(t('approvals.governance.delegationSaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const deleteDelegationM = useMutation({
    mutationFn: deleteApprovalDelegation,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['approval-delegations'] });
      toast.success(t('approvals.deletedSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('approvals.actionFailed'))),
  });

  const rules = rulesQuery.data ?? [];
  const delegations = delegationsQuery.data ?? [];
  const candidates = (directoryQuery.data?.data ?? []).filter((u) => u.id !== user?.id);

  return (
    <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-start">
      {/* Multi-Level Escalation Rules */}
      <div className="card space-y-4">
        <div>
          <h3 className="text-base font-semibold text-[var(--foreground)]">
            {t('approvals.governance.rulesTitle')}
          </h3>
          <p className="text-xs text-[var(--muted-foreground)] mt-0.5">
            {t('approvals.governance.rulesSubtitle')}
          </p>
        </div>

        {canManageApprovals && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              createRuleM.mutate();
            }}
            className="grid grid-cols-1 sm:grid-cols-2 gap-3 p-3 rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)]"
          >
            <FormField label={t('common.type')}>
              {(aria) => (
                <select
                  {...aria}
                  value={ruleEntity}
                  onChange={(e) => setRuleEntity(e.target.value as 'leave' | 'claim' | 'overtime')}
                  className="form-input text-sm"
                >
                  <option value="claim">{t('approvals.tabs.claims')}</option>
                  <option value="leave">{t('approvals.tabs.leave')}</option>
                  <option value="overtime">{t('approvals.tabs.overtime')}</option>
                </select>
              )}
            </FormField>
            {ruleEntity === 'claim' ? (
              <FormField label={t('approvals.governance.minAmountRm')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    min="0"
                    step="0.01"
                    value={ruleMinAmountRm}
                    onChange={(e) => setRuleMinAmountRm(e.target.value)}
                    className="form-input text-sm tabular-nums"
                  />
                )}
              </FormField>
            ) : (
              <FormField label={t('approvals.governance.minDays')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    min="0"
                    step="0.5"
                    value={ruleMinDays}
                    onChange={(e) => setRuleMinDays(e.target.value)}
                    className="form-input text-sm tabular-nums"
                  />
                )}
              </FormField>
            )}
            <FormField label={t('approvals.governance.requiredLevels')}>
              {(aria) => (
                <select
                  {...aria}
                  value={ruleLevels}
                  onChange={(e) => setRuleLevels(Number(e.target.value))}
                  className="form-input text-sm"
                >
                  <option value={1}>1</option>
                  <option value={2}>2</option>
                </select>
              )}
            </FormField>
            <FormField label={t('approvals.governance.escalateRole')}>
              {(aria) => (
                <select
                  {...aria}
                  value={ruleEscalateRole}
                  onChange={(e) => setRuleEscalateRole(e.target.value)}
                  className="form-input text-sm"
                >
                  <option value="">{t('approvals.governance.anyApprover')}</option>
                  <option value="admin">{t('roles.admin')}</option>
                  <option value="hr_manager">{t('roles.hr_manager')}</option>
                  <option value="finance">{t('roles.finance')}</option>
                  <option value="super_admin">{t('roles.super_admin')}</option>
                </select>
              )}
            </FormField>
            <div className="sm:col-span-2 flex justify-end">
              <button
                type="submit"
                disabled={createRuleM.isPending}
                className="btn-primary !py-2 text-xs"
              >
                <Plus className="w-3.5 h-3.5" aria-hidden="true" />
                {t('approvals.governance.addRule')}
              </button>
            </div>
          </form>
        )}

        {rules.length === 0 ? (
          <p className="text-xs text-[var(--muted-foreground)] py-4 text-center">
            {t('approvals.governance.noRules')}
          </p>
        ) : (
          <div className="divide-y divide-[var(--border)]">
            {rules.map((r) => (
              <div key={r.id} className="py-2.5 flex items-center justify-between gap-2 text-xs">
                <div>
                  <span className="font-semibold text-[var(--foreground)]">
                    {t(`approvals.tabs.${r.entity_type === 'claim' ? 'claims' : r.entity_type}`)}
                  </span>{' '}
                  ·{' '}
                  {r.entity_type === 'claim'
                    ? `>= ${formatMYR(r.min_amount_sen)}`
                    : `>= ${r.min_days}d`}{' '}
                  · {t('approvals.governance.levelsBadge', { count: r.required_levels })}
                  {r.escalate_role ? ` (${t(`roles.${r.escalate_role}`, { defaultValue: r.escalate_role })})` : ''}
                </div>
                {canManageApprovals && (
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => toggleRuleM.mutate(r)}
                      className="btn-ghost min-h-11 sm:min-h-8 !text-xs underline"
                    >
                      {r.is_active ? t('common.active') : t('common.inactive')}
                    </button>
                    <button
                      type="button"
                      aria-label={t('common.delete')}
                      onClick={async () => {
                        const ok = await confirm({
                          description: t('approvals.governance.deleteRuleConfirm'),
                          variant: 'danger',
                        });
                        if (ok) deleteRuleM.mutate(r.id);
                      }}
                      className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Out-of-Office Delegations */}
      <div className="card space-y-4">
        <div>
          <h3 className="text-base font-semibold text-[var(--foreground)]">
            {t('approvals.governance.delegationsTitle')}
          </h3>
          <p className="text-xs text-[var(--muted-foreground)] mt-0.5">
            {t('approvals.governance.delegationsSubtitle')}
          </p>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!delegateUserId) return;
            createDelegationM.mutate();
          }}
          className="grid grid-cols-1 sm:grid-cols-2 gap-3 p-3 rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)]"
        >
          <FormField label={t('approvals.governance.delegateTo')} required>
            {(aria) =>
              canViewDirectory ? (
                <select
                  {...aria}
                  value={delegateUserId}
                  onChange={(e) => setDelegateUserId(e.target.value)}
                  required
                  className="form-input text-sm"
                >
                  <option value="">{t('common.select')}</option>
                  {candidates.map((u) => (
                    <option key={u.id} value={u.id}>
                      {u.full_name} ({u.email})
                    </option>
                  ))}
                </select>
              ) : (
                <input
                  {...aria}
                  type="text"
                  value={delegateUserId}
                  onChange={(e) => setDelegateUserId(e.target.value)}
                  placeholder={t('approvals.governance.delegateUserIdPlaceholder')}
                  required
                  className="form-input text-sm"
                />
              )
            }
          </FormField>
          <FormField label={t('approvals.governance.delegationScope')}>
            {(aria) => (
              <select
                {...aria}
                value={delegationScope}
                onChange={(e) =>
                  setDelegationScope(e.target.value as 'all' | 'leave' | 'claim' | 'overtime')
                }
                className="form-input text-sm"
              >
                <option value="all">{t('common.all')}</option>
                <option value="leave">{t('approvals.tabs.leave')}</option>
                <option value="claim">{t('approvals.tabs.claims')}</option>
                <option value="overtime">{t('approvals.tabs.overtime')}</option>
              </select>
            )}
          </FormField>
          <FormField label={t('common.startDate')} required>
            {(aria) => (
              <input
                {...aria}
                type="date"
                value={startsAt}
                onChange={(e) => setStartsAt(e.target.value)}
                required
                className="form-input text-sm tabular-nums"
              />
            )}
          </FormField>
          <FormField label={t('common.endDate')} required>
            {(aria) => (
              <input
                {...aria}
                type="date"
                value={endsAt}
                min={startsAt}
                onChange={(e) => setEndsAt(e.target.value)}
                required
                className="form-input text-sm tabular-nums"
              />
            )}
          </FormField>
          <div className="sm:col-span-2">
            <FormField label={t('common.reason')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  maxLength={255}
                  value={delegationReason}
                  onChange={(e) => setDelegationReason(e.target.value)}
                  className="form-input text-sm"
                />
              )}
            </FormField>
          </div>
          <div className="sm:col-span-2 flex justify-end">
            <button
              type="submit"
              disabled={!delegateUserId || createDelegationM.isPending}
              className="btn-primary"
            >
              <Plus className="w-4 h-4" aria-hidden="true" />
              {t('approvals.governance.addDelegation')}
            </button>
          </div>
        </form>

        {delegations.length === 0 ? (
          <p className="text-xs text-[var(--muted-foreground)] py-4 text-center">
            {t('approvals.governance.noDelegations')}
          </p>
        ) : (
          <div className="divide-y divide-[var(--border)]">
            {delegations.map((d) => (
              <div key={d.id} className="py-2.5 flex items-center justify-between gap-2 text-xs">
                <div>
                  <div className="font-medium text-[var(--foreground)]">
                    {d.delegator_name || d.delegator_user_id} → {d.delegate_name || d.delegate_user_id}
                  </div>
                  <div className="text-[var(--muted-foreground)] tabular-nums">
                    {formatDate(d.starts_at)} – {formatDate(d.ends_at)} · {d.scope}
                    {d.reason ? ` · ${d.reason}` : ''}
                  </div>
                </div>
                <button
                  type="button"
                  aria-label={t('common.delete')}
                  onClick={() => deleteDelegationM.mutate(d.id)}
                  className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 rounded-lg shrink-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
