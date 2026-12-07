import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useParams, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Ban, CheckCircle, ChevronDown, Download, FileText, GitCompare, Loader2, Lock, Mail, RotateCcw, Send, Trash2, TrendingUp } from 'lucide-react';
import { cancelPayrollRun, downloadEmployeePayslipPdf, downloadGlExport, downloadPaymentFile, emailRunPayslips, getJournalPreview, getPayrollRun, getPayrollRunAuditLogs, approvePayroll, lockPayroll, downloadRunPayslips, deletePayrollRun, returnPayrollForChanges, reversePayrollRun, submitPayrollForApproval, updatePayrollItemPcb } from '@/api/payroll';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import { formatDate, formatPeriod } from '@/lib/format';
import { PAYROLL_STATUS_STYLES, payrollStatusLabel } from './statusMeta';
import { useAuth } from '@/context/AuthContext';
import { SUPER_ADMIN_ROLES, hasAnyRole } from '@/lib/roles';
import { usePermissions } from '@/hooks/usePermissions';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { usePrompt } from '@/lib/prompt';
import { useToast } from '@/lib/toast';
import { PayrollLifecycleStepper } from './PayrollLifecycleStepper';
import type { GlExportFormat, JournalPreview, PaymentFileFormat, PayrollRun } from '@/types';
import { CalculationProvenance } from './CalculationProvenance';
import { PayrollAuditTimeline } from './PayrollAuditTimeline';
import { JournalPreviewModal } from './JournalPreviewModal';
import { ParallelValidateModal } from './ParallelValidateModal';
import { PayrollVarianceModal } from './PayrollVarianceModal';
import { PayrollDetailsTable } from './PayrollDetailsTable';
import { isPdfDownloadAborted } from '@/wasm/pdfClient';

const PayslipBreakdownDrawer = lazy(() =>
  import('./PayslipBreakdownDrawer').then((m) => ({ default: m.PayslipBreakdownDrawer }))
);

const canDeletePayrollRun = (run: PayrollRun) =>
  ['draft', 'processed'].includes(run.status) && !run.locked_at;
const canDownloadPayslips = (status: string) => ['approved', 'paid'].includes(status);
// Cancellation follows the four-eyes split the backend enforces: the preparer
// withdraws their own draft/processed run; once submitted, only an approver
// can cancel it.
const canCancelAsPreparer = (status: string) => ['draft', 'processed'].includes(status);
const canCancelAsApprover = (status: string) => ['pending_approval', 'approved'].includes(status);

export function PayrollDetail() {
  const { t } = useTranslation();
  const confirmDialog = useConfirm();
  const promptDialog = usePrompt();
  const toast = useToast();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can } = usePermissions();
  const [breakdownEmployeeId, setBreakdownEmployeeId] = useState<string | null>(null);
  const [editingPcbEmployeeId, setEditingPcbEmployeeId] = useState<string | null>(null);
  const [pcbInput, setPcbInput] = useState('');
  const [pcbError, setPcbError] = useState('');
  const [lifecycleError, setLifecycleError] = useState('');
  const [journal, setJournal] = useState<JournalPreview | null>(null);
  const [downloadingPayslips, setDownloadingPayslips] = useState(false);
  const [payslipsProgress, setPayslipsProgress] = useState<{ done: number; total: number } | null>(null);
  const payslipsAbortRef = useRef<AbortController | null>(null);
  const [downloadingEmployeeId, setDownloadingEmployeeId] = useState<string | null>(null);
  const [downloadingPayment, setDownloadingPayment] = useState(false);
  const [paymentFormat, setPaymentFormat] = useState<PaymentFileFormat>('csv');
  const [paymentValueDate, setPaymentValueDate] = useState('');
  const [emailingPayslips, setEmailingPayslips] = useState(false);
  const [exportingGl, setExportingGl] = useState(false);
  const [showMoreActions, setShowMoreActions] = useState(false);
  const [showParallelValidate, setShowParallelValidate] = useState(false);
  const [showVarianceModal, setShowVarianceModal] = useState(false);
  const moreActionsRef = useRef<HTMLDivElement>(null);
  const pcbInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!showMoreActions) return;
    const onMouseDown = (e: MouseEvent) => {
      if (moreActionsRef.current && !moreActionsRef.current.contains(e.target as Node)) {
        setShowMoreActions(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setShowMoreActions(false);
    };
    document.addEventListener('mousedown', onMouseDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onMouseDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [showMoreActions]);

  useEffect(() => {
    if (editingPcbEmployeeId) {
      pcbInputRef.current?.focus();
    }
  }, [editingPcbEmployeeId]);

  useEffect(() => () => {
    payslipsAbortRef.current?.abort();
  }, []);

  const { data, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['payrollRun', id],
    queryFn: () => getPayrollRun(id!),
    enabled: !!id,
  });

  const {
    data: auditLogs = [],
    isLoading: loadingAuditLogs,
    isError: auditLogsError,
    error: auditLogsErrorObj,
    refetch: refetchAuditLogs,
  } = useQuery({
    queryKey: ['payrollRunAuditLogs', id],
    queryFn: () => getPayrollRunAuditLogs(id!),
    enabled: !!id,
  });

  const invalidateRunQueries = () => {
    queryClient.invalidateQueries({ queryKey: ['payrollRun', id] });
    queryClient.invalidateQueries({ queryKey: ['payrollRuns'] });
    queryClient.invalidateQueries({ queryKey: ['payrollRunAuditLogs', id] });
    queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
    queryClient.invalidateQueries({ queryKey: ['dashboard-summary'] });
  };

  const submitMutation = useMutation({
    mutationFn: () => submitPayrollForApproval(id!),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.submitSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.submitFailed')));
    },
  });

  const approveMutation = useMutation({
    mutationFn: () => approvePayroll(id!),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.approveSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.approveFailed')));
    },
  });

  const returnMutation = useMutation({
    mutationFn: (reason?: string) => returnPayrollForChanges(id!, reason),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.returnSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.returnFailed')));
    },
  });

  const lockMutation = useMutation({
    mutationFn: () => lockPayroll(id!),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.lockSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.lockFailed')));
    },
  });

  const cancelMutation = useMutation({
    mutationFn: (reason: string) => cancelPayrollRun(id!, reason),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.cancelSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.cancelFailed')));
    },
  });

  const reverseMutation = useMutation({
    mutationFn: (reason: string) => reversePayrollRun(id!, reason),
    onSuccess: () => {
      setLifecycleError('');
      invalidateRunQueries();
      toast.success(t('payroll.detail.reverseSuccess'));
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.reverseFailed')));
    },
  });

  const journalMutation = useMutation({
    mutationFn: () => getJournalPreview(id!),
    onSuccess: (preview) => {
      setLifecycleError('');
      setJournal(preview);
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.journalFailed')));
    },
  });

  const deleteMutation = useMutation({
    mutationFn: () => deletePayrollRun(id!),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['payrollRuns'] });
      queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
      queryClient.invalidateQueries({ queryKey: ['dashboard-summary'] });
      toast.success(t('payroll.deleteSuccess'));
      navigate('/payroll');
    },
    onError: (err: unknown) => {
      setLifecycleError(getErrorMessage(err, t('payroll.detail.deleteFailed')));
    },
  });

  const updatePcbMutation = useMutation({
    mutationFn: ({ employeeId, pcbAmount }: { employeeId: string; pcbAmount: number }) =>
      updatePayrollItemPcb(id!, employeeId, { pcb_amount: pcbAmount }),
    onSuccess: (summary, variables) => {
      queryClient.setQueryData(['payrollRun', id], summary);
      queryClient.invalidateQueries({ queryKey: ['payslipBreakdown', id, variables.employeeId] });
      queryClient.invalidateQueries({ queryKey: ['payrollRuns'] });
      queryClient.invalidateQueries({ queryKey: ['payrollRunAuditLogs', id] });
      queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
      queryClient.invalidateQueries({ queryKey: ['dashboard-summary'] });
      setEditingPcbEmployeeId(null);
      setPcbInput('');
      setPcbError('');
      toast.success(t('payroll.detail.pcbUpdated'));
    },
    onError: (err: unknown) => {
      setPcbError(getErrorMessage(err, t('payroll.detail.pcbFailed')));
    },
  });

  const baseBreadcrumbs = [
    { label: t('nav.payroll'), href: '/payroll' },
    { label: t('payroll.listTitle'), href: '/payroll/runs' },
  ];

  if (isLoading) {
    return (
      <div className="space-y-6">
        <PageHeader
          className="mb-0"
          title={t('payroll.listTitle')}
          breadcrumbs={baseBreadcrumbs}
        />
        <div role="status" aria-busy="true" aria-label={t('common.loading')} className="space-y-6">
          <Skeleton className="h-16 w-full rounded-lg" />
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-20 w-full rounded-lg" />
            ))}
          </div>
          <Skeleton className="h-72 w-full rounded-lg" />
        </div>
      </div>
    );
  }

  if (isError) {
    return (
      <div className="space-y-6">
        <PageHeader
          className="mb-0"
          title={t('payroll.listTitle')}
          breadcrumbs={baseBreadcrumbs}
        />
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('payroll.detail.loadFailed')}
            description={getErrorMessage(error, t('payroll.detail.loadFailed'))}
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

  if (!data) {
    return (
      <div className="space-y-6">
        <PageHeader
          className="mb-0"
          title={t('payroll.listTitle')}
          breadcrumbs={baseBreadcrumbs}
        />
        <div className="card">
          <EmptyState compact icon={FileText} title={t('payroll.detail.notFound')} />
        </div>
      </div>
    );
  }

  const { payroll_run: run, items } = data;
  const canManageDraft = can('manage_payroll_draft');
  const canSubmit = can('submit_payroll');
  const canApprove = can('approve_payroll');
  const canPay = can('mark_payroll_paid');
  const isSuperAdmin = hasAnyRole(user, SUPER_ADMIN_ROLES);
  const isOwnRun =
    Boolean(user?.id) &&
    (run.processed_by === user?.id || run.submitted_by === user?.id || run.updated_by === user?.id);
  const selfApprovalBlocked = isOwnRun && !isSuperAdmin;
  const selfApprovalOverride = isOwnRun && isSuperAdmin;
  const showCancel =
    (canManageDraft && canCancelAsPreparer(run.status)) ||
    (canApprove && canCancelAsApprover(run.status));
  const canEditPcb =
    canManageDraft &&
    run.status === 'processed' &&
    run.calculation_mode !== 'external_verified';
  const periodLabel = formatPeriod(run.period_year, run.period_month);

  const handleDownloadPayslips = async () => {
    payslipsAbortRef.current?.abort();
    const controller = new AbortController();
    payslipsAbortRef.current = controller;
    setDownloadingPayslips(true);
    setPayslipsProgress(null);
    try {
      await downloadRunPayslips(id!, {
        signal: controller.signal,
        onProgress: (done, total) => setPayslipsProgress({ done, total }),
      });
    } catch (err) {
      if (!controller.signal.aborted && !isPdfDownloadAborted(err)) {
        toast.error(getErrorMessage(err, t('payroll.detail.downloadFailed')));
      }
    } finally {
      if (payslipsAbortRef.current === controller) {
        payslipsAbortRef.current = null;
      }
      setDownloadingPayslips(false);
      setPayslipsProgress(null);
    }
  };

  const handleDownloadPaymentFile = async () => {
    setDownloadingPayment(true);
    try {
      await downloadPaymentFile(id!, paymentFormat, paymentValueDate || undefined);
    } catch (err) {
      toast.error(getErrorMessage(err, t('payroll.detail.downloadFailed')));
    } finally {
      setDownloadingPayment(false);
    }
  };

  const handleDownloadEmployeePayslip = async (employeeId: string) => {
    setDownloadingEmployeeId(employeeId);
    try {
      await downloadEmployeePayslipPdf(id!, employeeId);
    } catch (err) {
      toast.error(getErrorMessage(err, t('payroll.detail.downloadFailed')));
    } finally {
      setDownloadingEmployeeId(null);
    }
  };

  const handleEmailPayslips = async () => {
    const ok = await confirmDialog({
      title: t('payroll.detail.emailPayslips'),
      description: t('payroll.detail.emailPayslipsConfirm', { period: periodLabel }),
      confirmLabel: t('payroll.detail.emailPayslips'),
      variant: 'primary',
    });
    if (!ok) return;
    setEmailingPayslips(true);
    try {
      const res = await emailRunPayslips(id!);
      if (res.smtp_disabled) {
        toast.warning(t('payroll.detail.emailPayslipsSmtpDisabled'));
      } else {
        toast.success(
          t('payroll.detail.emailPayslipsQueued', {
            queued: res.queued,
            skipped: res.skipped_no_email,
          }),
        );
      }
    } catch (err) {
      toast.error(getErrorMessage(err, t('payroll.detail.emailPayslipsFailed')));
    } finally {
      setEmailingPayslips(false);
    }
  };

  const handleExportGl = async (format: GlExportFormat) => {
    setExportingGl(true);
    try {
      await downloadGlExport(id!, format);
    } catch (err) {
      toast.error(getErrorMessage(err, t('payroll.detail.downloadFailed')));
    } finally {
      setExportingGl(false);
    }
  };

  const startEditPcb = (employeeId: string, pcbAmount: number) => {
    setEditingPcbEmployeeId(employeeId);
    setPcbInput((pcbAmount / 100).toFixed(2));
    setPcbError('');
  };

  const cancelEditPcb = () => {
    setEditingPcbEmployeeId(null);
    setPcbInput('');
    setPcbError('');
  };

  const savePcb = (employeeId: string) => {
    const sen = parseRmToSen(pcbInput);
    if (sen === null) {
      setPcbError(t('payroll.detail.pcbInvalid'));
      return;
    }
    updatePcbMutation.mutate({ employeeId, pcbAmount: sen });
  };

  return (
    <div className="space-y-6">
      <PageHeader
        className="mb-0"
        title={t('payroll.detail.title', { period: periodLabel })}
        subtitle={
          <span className="inline-flex flex-wrap items-center gap-2">
            <span className={`badge ${PAYROLL_STATUS_STYLES[run.status] ?? 'badge-draft'}`}>
              {payrollStatusLabel(run.status)}
            </span>
            <span className="tabular-nums">{t('payroll.detail.employeesProcessed', { count: run.employee_count })}</span>
            {run.run_type && run.run_type !== 'regular' && (
              <span className="badge badge-processed">
                {t(`payroll.runTypes.${run.run_type}`, { defaultValue: run.run_type })}
                {(run.run_sequence ?? 1) > 1 ? ` #${run.run_sequence}` : ''}
              </span>
            )}
          </span>
        }
        breadcrumbs={[
          { label: t('nav.payroll'), href: '/payroll' },
          { label: t('payroll.listTitle'), href: '/payroll/runs' },
          { label: periodLabel },
        ]}
        actions={
          <div className="no-print flex flex-wrap items-center gap-2 w-full sm:w-auto">
            {canSubmit && run.status === 'processed' && (
              <button
                type="button"
                onClick={async () => {
                  const ok = await confirmDialog({
                    title: t('payroll.detail.submitForApproval'),
                    description: t('payroll.detail.submitConfirm', { period: periodLabel }),
                    confirmLabel: t('payroll.detail.submitForApproval'),
                    variant: 'primary',
                  });
                  if (ok) submitMutation.mutate();
                }}
                disabled={submitMutation.isPending}
                className="btn-primary flex-1 sm:flex-initial"
              >
                {submitMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Send className="w-4 h-4" aria-hidden="true" />
                )}
                {submitMutation.isPending ? t('payroll.detail.submitting') : t('payroll.detail.submitForApproval')}
              </button>
            )}
            {canApprove && run.status === 'pending_approval' && (
              <button
                type="button"
                onClick={async () => {
                  if (selfApprovalBlocked) return;
                  const ok = await confirmDialog({
                    title: t('payroll.detail.approve'),
                    description: selfApprovalOverride
                      ? t('payroll.detail.approveOverrideConfirm', { period: periodLabel })
                      : t('payroll.detail.approveConfirm', { period: periodLabel }),
                    confirmLabel: t('payroll.detail.approve'),
                    variant: selfApprovalOverride ? 'warning' : 'primary',
                  });
                  if (ok) approveMutation.mutate();
                }}
                disabled={approveMutation.isPending || selfApprovalBlocked}
                title={selfApprovalBlocked ? t('payroll.detail.selfApprovalBlocked') : undefined}
                className="btn-primary bg-emerald-600 hover:bg-emerald-700 text-white flex-1 sm:flex-initial"
              >
                {approveMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <CheckCircle className="w-4 h-4" aria-hidden="true" />
                )}
                {approveMutation.isPending ? t('payroll.detail.approving') : t('payroll.detail.approve')}
              </button>
            )}
            {canPay && run.status === 'approved' && (
              <button
                type="button"
                onClick={async () => {
                  const ok = await confirmDialog({
                    title: t('payroll.detail.lockMarkPaid'),
                    description: t('payroll.detail.lockConfirm', { period: periodLabel }),
                    confirmLabel: t('payroll.detail.lockMarkPaid'),
                    variant: 'primary',
                  });
                  if (ok) lockMutation.mutate();
                }}
                disabled={lockMutation.isPending}
                className="btn-primary flex-1 sm:flex-initial"
              >
                {lockMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Lock className="w-4 h-4" aria-hidden="true" />
                )}
                {lockMutation.isPending ? t('payroll.detail.locking') : t('payroll.detail.lockMarkPaid')}
              </button>
            )}

            <div ref={moreActionsRef} className="relative ml-auto sm:ml-0">
              <button
                type="button"
                aria-expanded={showMoreActions}
                aria-haspopup="menu"
                onClick={() => setShowMoreActions((prev) => !prev)}
                className="btn-secondary"
              >
                <span>{t('common.actions')}</span>
                <ChevronDown className={`w-4 h-4 transition-transform ${showMoreActions ? 'rotate-180' : ''}`} aria-hidden="true" />
              </button>
              {showMoreActions && (
                <div
                  role="menu"
                  className="animate-drop-in absolute right-0 mt-1.5 w-56 rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-30 py-1 overflow-hidden"
                >
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setShowMoreActions(false);
                      setShowParallelValidate(true);
                    }}
                    className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] transition-colors text-left"
                  >
                    <GitCompare className="w-4 h-4 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
                    <span className="truncate">{t('payroll.parallelValidate.button')}</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setShowMoreActions(false);
                      setShowVarianceModal(true);
                    }}
                    className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] transition-colors text-left"
                  >
                    <TrendingUp className="w-4 h-4 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
                    <span className="truncate">{t('payroll.intelligence.varianceButton')}</span>
                  </button>
                  {canPay && canDownloadPayslips(run.status) && (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setShowMoreActions(false);
                        journalMutation.mutate();
                      }}
                      disabled={journalMutation.isPending}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] disabled:opacity-50 transition-colors text-left"
                    >
                      {journalMutation.isPending ? (
                        <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                      ) : (
                        <FileText className="w-4 h-4 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
                      )}
                      <span className="truncate">
                        {journalMutation.isPending ? t('common.loading') : t('payroll.detail.journalPreview')}
                      </span>
                    </button>
                  )}
                  {canApprove && run.status === 'pending_approval' && (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setShowMoreActions(false);
                        const reason = await promptDialog({
                          title: t('payroll.detail.return'),
                          description: t('payroll.detail.returnPrompt'),
                          confirmLabel: t('payroll.detail.return'),
                          variant: 'warning',
                        });
                        if (reason !== null) returnMutation.mutate(reason || undefined);
                      }}
                      disabled={returnMutation.isPending}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] disabled:opacity-50 transition-colors text-left"
                    >
                      {returnMutation.isPending ? (
                        <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                      ) : (
                        <RotateCcw className="w-4 h-4 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
                      )}
                      <span className="truncate">
                        {returnMutation.isPending ? t('payroll.detail.returning') : t('payroll.detail.return')}
                      </span>
                    </button>
                  )}
                  {(showCancel || (canManageDraft && canDeletePayrollRun(run)) || (canPay && run.status === 'paid')) && (
                    <div className="my-1 border-t border-[var(--border)]" />
                  )}
                  {showCancel && (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setShowMoreActions(false);
                        const reason = await promptDialog({
                          title: t('payroll.detail.cancelRun'),
                          description: t('payroll.detail.cancelPrompt'),
                          confirmLabel: t('payroll.detail.cancelRun'),
                          required: true,
                          variant: 'danger',
                        });
                        if (reason) cancelMutation.mutate(reason);
                      }}
                      disabled={cancelMutation.isPending}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 transition-colors text-left"
                    >
                      {cancelMutation.isPending ? (
                        <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                      ) : (
                        <Ban className="w-4 h-4 shrink-0" aria-hidden="true" />
                      )}
                      <span className="truncate">
                        {cancelMutation.isPending ? t('payroll.detail.cancelling') : t('payroll.detail.cancelRun')}
                      </span>
                    </button>
                  )}
                  {canManageDraft && canDeletePayrollRun(run) && (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setShowMoreActions(false);
                        const ok = await confirmDialog({
                          description: t('payroll.deleteConfirm', { period: periodLabel }),
                          variant: 'danger',
                        });
                        if (ok) deleteMutation.mutate();
                      }}
                      disabled={deleteMutation.isPending}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 transition-colors text-left"
                    >
                      {deleteMutation.isPending ? (
                        <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                      ) : (
                        <Trash2 className="w-4 h-4 shrink-0" aria-hidden="true" />
                      )}
                      <span className="truncate">
                        {deleteMutation.isPending ? t('common.deleting') : t('common.delete')}
                      </span>
                    </button>
                  )}
                  {canPay && run.status === 'paid' && (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setShowMoreActions(false);
                        const reason = await promptDialog({
                          title: t('payroll.detail.reverseRun'),
                          description: t('payroll.detail.reversePrompt'),
                          confirmLabel: t('payroll.detail.reverseRun'),
                          required: true,
                          variant: 'danger',
                        });
                        if (reason) reverseMutation.mutate(reason);
                      }}
                      disabled={reverseMutation.isPending}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 transition-colors text-left"
                    >
                      {reverseMutation.isPending ? (
                        <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                      ) : (
                        <RotateCcw className="w-4 h-4 shrink-0" aria-hidden="true" />
                      )}
                      <span className="truncate">
                        {reverseMutation.isPending ? t('payroll.detail.reversing') : t('payroll.detail.reverseRun')}
                      </span>
                    </button>
                  )}
                </div>
              )}
            </div>
          </div>
        }
      />

      <PayrollLifecycleStepper status={run.status} />
      {lifecycleError && (
        <div
          className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-4 py-3 text-sm text-red-700 dark:text-red-300"
          role="alert"
        >
          {lifecycleError}
        </div>
      )}
      {canApprove && run.status === 'pending_approval' && selfApprovalBlocked && (
        <div
          className="no-print rounded-lg border border-amber-200 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-4 py-3 text-sm text-amber-800 dark:text-amber-200"
          role="alert"
        >
          {t('payroll.detail.selfApprovalBlocked')}
        </div>
      )}
      {canApprove && run.status === 'pending_approval' && selfApprovalOverride && (
        <div
          className="no-print rounded-lg border border-amber-200 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-4 py-3 text-sm text-amber-800 dark:text-amber-200"
          role="status"
        >
          {t('payroll.detail.selfApprovalOverrideNotice')}
        </div>
      )}
      {run.status === 'paid' && (
        <div className="rounded-lg border border-emerald-200 dark:border-emerald-500/30 bg-emerald-50 dark:bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700 dark:text-emerald-300">
          {t('payroll.detail.paidNotice')}
        </div>
      )}
      {run.status === 'pending_approval' && (
        <div className="rounded-lg border border-blue-200 dark:border-blue-500/30 bg-blue-50 dark:bg-blue-500/10 px-4 py-3 text-sm text-blue-700 dark:text-blue-300">
          {t('payroll.detail.pendingNotice')}
        </div>
      )}
      {run.status === 'cancelled' && (
        <div className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-4 py-3 text-sm text-red-700 dark:text-red-300">
          {t('payroll.detail.cancelledNotice', {
            reason: run.cancel_reason ? t('payroll.detail.cancelledReason', { reason: run.cancel_reason }) : '',
            date: run.cancelled_at ? t('payroll.detail.cancelledOn', { date: formatDate(run.cancelled_at) }) : '',
          })}
        </div>
      )}

      {/* Summary Cards */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4">
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.totals.gross')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">{formatMYR(run.total_gross)}</p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.totals.net')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-emerald-600 dark:text-emerald-400">{formatMYR(run.total_net)}</p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.totals.employerCost')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">{formatMYR(run.total_employer_cost)}</p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.totals.pcb')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">{formatMYR(run.total_pcb)}</p>
        </div>
      </div>

      {/* Statutory Summary */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3 sm:gap-4">
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.preview.epfFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">
            {formatMYR(run.total_epf_employee)} + {formatMYR(run.total_epf_employer)}
          </p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.preview.socsoFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">
            {formatMYR(run.total_socso_employee)} + {formatMYR(run.total_socso_employer)}
          </p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.preview.eisFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">
            {formatMYR(run.total_eis_employee)} + {formatMYR(run.total_eis_employer)}
          </p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">{t('payroll.fields.lindung24hShort')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">
            {formatMYR(run.total_lindung_24h_employee)}
          </p>
        </div>
        <div className="kpi-card min-w-0">
          <p className="text-xs text-[var(--muted-foreground)]">CP38</p>
          <p className="text-sm font-bold mt-1 tabular-nums break-words text-[var(--foreground)]">
            {formatMYR(run.total_cp38)}
          </p>
        </div>
      </div>

      {/* Disbursement & Documents Bar */}
      {canDownloadPayslips(run.status) && (
        <div className="no-print filter-bar flex flex-col lg:flex-row lg:items-center lg:justify-between gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={handleDownloadPayslips}
              disabled={downloadingPayslips}
              className="btn-secondary w-full sm:w-auto"
            >
              {downloadingPayslips ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Download className="w-4 h-4" aria-hidden="true" />
              )}
              {downloadingPayslips
                ? payslipsProgress
                  ? t('common.generatingProgress', payslipsProgress)
                  : t('common.downloading')
                : t('payroll.detail.downloadPayslips')}
            </button>
            {downloadingPayslips && (
              <button
                type="button"
                onClick={() => payslipsAbortRef.current?.abort()}
                className="btn-ghost"
              >
                {t('common.cancel')}
              </button>
            )}
            {canPay && (
              <button
                type="button"
                onClick={() => void handleEmailPayslips()}
                disabled={emailingPayslips}
                className="btn-secondary w-full sm:w-auto"
              >
                {emailingPayslips ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Mail className="w-4 h-4" aria-hidden="true" />
                )}
                {emailingPayslips ? t('payroll.detail.emailingPayslips') : t('payroll.detail.emailPayslips')}
              </button>
            )}
          </div>
          {canPay && (
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={paymentFormat}
                onChange={(e) => setPaymentFormat(e.target.value as PaymentFileFormat)}
                aria-label={t('payroll.detail.paymentFormatLabel')}
                className="form-input sm:!w-auto sm:text-xs"
              >
                <option value="csv">{t('payroll.detail.paymentFormats.csv')}</option>
                <option value="maybank_m2e">{t('payroll.detail.paymentFormats.maybank_m2e')}</option>
                <option value="cimb_bizchannel">{t('payroll.detail.paymentFormats.cimb_bizchannel')}</option>
                <option value="public_bank">{t('payroll.detail.paymentFormats.public_bank')}</option>
                <option value="rhb_reflex">{t('payroll.detail.paymentFormats.rhb_reflex')}</option>
                <option value="duitnow_bulk">{t('payroll.detail.paymentFormats.duitnow_bulk')}</option>
              </select>
              <input
                type="date"
                value={paymentValueDate}
                onChange={(e) => setPaymentValueDate(e.target.value)}
                aria-label={t('payroll.detail.paymentValueDateLabel')}
                title={t('payroll.detail.paymentValueDateLabel')}
                className="form-input sm:!w-auto sm:text-xs min-w-0 max-w-full tabular-nums"
              />
              <button
                type="button"
                onClick={handleDownloadPaymentFile}
                disabled={downloadingPayment}
                className="btn-secondary w-full sm:w-auto"
              >
                {downloadingPayment ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Download className="w-4 h-4" aria-hidden="true" />
                )}
                {downloadingPayment ? t('common.downloading') : t('payroll.detail.paymentFile')}
              </button>
            </div>
          )}
        </div>
      )}

      <PayrollDetailsTable
        items={items}
        canEditPcb={canEditPcb}
        pcbError={pcbError}
        editingPcbEmployeeId={editingPcbEmployeeId}
        pcbInputRef={pcbInputRef}
        pcbInput={pcbInput}
        setPcbInput={setPcbInput}
        updatePcbPending={updatePcbMutation.isPending}
        onSelectEmployee={setBreakdownEmployeeId}
        onStartEditPcb={startEditPcb}
        onSavePcb={savePcb}
        onCancelEditPcb={cancelEditPcb}
        canDownloadPayslip={canDownloadPayslips(run.status)}
        downloadingEmployeeId={downloadingEmployeeId}
        onDownloadPayslip={(empId) => void handleDownloadEmployeePayslip(empId)}
      />

      <PayrollAuditTimeline
        logs={auditLogs}
        isLoading={loadingAuditLogs}
        isError={auditLogsError}
        error={auditLogsErrorObj}
        onRetry={() => void refetchAuditLogs()}
      />

      <CalculationProvenance snapshot={data.calculation_snapshot} />

      {breakdownEmployeeId && (
        <Suspense fallback={null}>
          <PayslipBreakdownDrawer
            runId={id!}
            employeeId={breakdownEmployeeId}
            onClose={() => setBreakdownEmployeeId(null)}
          />
        </Suspense>
      )}
      <JournalPreviewModal
        journal={journal}
        onClose={() => setJournal(null)}
        onExportGl={handleExportGl}
        exportingGl={exportingGl}
      />
      <ParallelValidateModal
        runId={id!}
        open={showParallelValidate}
        onClose={() => setShowParallelValidate(false)}
      />
      <PayrollVarianceModal
        runId={id!}
        open={showVarianceModal}
        onClose={() => setShowVarianceModal(false)}
      />
    </div>
  );
}
