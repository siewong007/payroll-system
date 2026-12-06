import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useParams, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Ban, CheckCircle, ChevronDown, Download, FileText, GitCompare, Loader2, Lock, Mail, RotateCcw, Send, Trash2 } from 'lucide-react';
import { cancelPayrollRun, downloadEmployeePayslipPdf, downloadGlExport, downloadPaymentFile, emailRunPayslips, getJournalPreview, getPayrollRun, getPayrollRunAuditLogs, approvePayroll, lockPayroll, downloadRunPayslips, deletePayrollRun, returnPayrollForChanges, reversePayrollRun, submitPayrollForApproval, updatePayrollItemPcb } from '@/api/payroll';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import { formatDate, formatPeriod } from '@/lib/format';
import { PAYROLL_STATUS_STYLES, payrollStatusLabel } from './statusMeta';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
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
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const pcbInputRef = useRef<HTMLInputElement>(null);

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
          <Skeleton className="h-16 w-full rounded-xl" />
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-20 w-full rounded-xl" />
            ))}
          </div>
          <Skeleton className="h-72 w-full rounded-xl" />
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
    <div>
      <PageHeader
        title={t('payroll.detail.title', { period: periodLabel })}
        subtitle={
          <span className="inline-flex flex-wrap items-center gap-2">
            <span>{t('payroll.detail.employeesProcessed', { count: run.employee_count })}</span>
            {run.run_type && run.run_type !== 'regular' && (
              <span className="inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium bg-indigo-50 text-indigo-700 border border-indigo-200 dark:bg-indigo-500/15 dark:text-indigo-300 dark:border-indigo-500/30">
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
          isDesktop ? (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setShowParallelValidate(true)}
              className="no-print btn-secondary min-h-11"
            >
              <GitCompare className="w-4 h-4" aria-hidden="true" />
              {t('payroll.parallelValidate.button')}
            </button>
            {canDownloadPayslips(run.status) && (
              <>
                <button
                  type="button"
                  onClick={handleDownloadPayslips}
                  disabled={downloadingPayslips}
                  className="no-print btn-secondary min-h-11 disabled:opacity-50"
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
                    className="no-print btn-secondary min-h-11"
                  >
                    {t('common.cancel')}
                  </button>
                )}
                {canPay && (
                  <button
                    type="button"
                    onClick={() => void handleEmailPayslips()}
                    disabled={emailingPayslips}
                    className="no-print btn-secondary min-h-11 disabled:opacity-50"
                  >
                    {emailingPayslips ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Mail className="w-4 h-4" aria-hidden="true" />
                    )}
                    {emailingPayslips ? t('payroll.detail.emailingPayslips') : t('payroll.detail.emailPayslips')}
                  </button>
                )}
              </>
            )}
            {canManageDraft && canDeletePayrollRun(run) && (
              <button
                type="button"
                onClick={async () => {
                  const ok = await confirmDialog({
                    description: t('payroll.deleteConfirm', { period: periodLabel }),
                    variant: 'danger',
                  });
                  if (ok) {
                    deleteMutation.mutate();
                  }
                }}
                disabled={deleteMutation.isPending}
                className="no-print flex items-center gap-2 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/30 text-red-600 dark:text-red-400 px-4 py-2 min-h-[44px] rounded-xl hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                {deleteMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                )}
                {deleteMutation.isPending ? t('common.deleting') : t('common.delete')}
              </button>
            )}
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
                className="no-print btn-primary min-h-11"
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
              <>
                <button
                  type="button"
                  onClick={async () => {
                    const reason = await promptDialog({
                      title: t('payroll.detail.return'),
                      description: t('payroll.detail.returnPrompt'),
                      confirmLabel: t('payroll.detail.return'),
                      variant: 'warning',
                    });
                    if (reason !== null) returnMutation.mutate(reason || undefined);
                  }}
                  disabled={returnMutation.isPending}
                  className="no-print btn-secondary min-h-11"
                >
                  {returnMutation.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <RotateCcw className="w-4 h-4" aria-hidden="true" />
                  )}
                  {returnMutation.isPending ? t('payroll.detail.returning') : t('payroll.detail.return')}
                </button>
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
                  className="no-print flex items-center gap-2 bg-emerald-600 text-white px-4 py-2 min-h-[44px] rounded-xl hover:bg-emerald-700 disabled:opacity-50 text-sm font-semibold transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  {approveMutation.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <CheckCircle className="w-4 h-4" aria-hidden="true" />
                  )}
                  {approveMutation.isPending ? t('payroll.detail.approving') : t('payroll.detail.approve')}
                </button>
              </>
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
                className="no-print btn-primary min-h-11"
              >
                {lockMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Lock className="w-4 h-4" aria-hidden="true" />
                )}
                {lockMutation.isPending ? t('payroll.detail.locking') : t('payroll.detail.lockMarkPaid')}
              </button>
            )}
            {canPay && canDownloadPayslips(run.status) && (
              <>
                <div className="no-print inline-flex items-center gap-1.5">
                  <select
                    value={paymentFormat}
                    onChange={(e) => setPaymentFormat(e.target.value as PaymentFileFormat)}
                    aria-label={t('payroll.detail.paymentFormatLabel')}
                    className="form-input !w-auto min-h-11 text-sm"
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
                    className="form-input !w-auto min-h-11 text-sm"
                  />
                  <button
                    type="button"
                    onClick={handleDownloadPaymentFile}
                    disabled={downloadingPayment}
                    className="btn-secondary min-h-11 disabled:opacity-50"
                  >
                    {downloadingPayment ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Download className="w-4 h-4" aria-hidden="true" />
                    )}
                    {downloadingPayment ? t('common.downloading') : t('payroll.detail.paymentFile')}
                  </button>
                </div>
                <button
                  type="button"
                  onClick={() => journalMutation.mutate()}
                  disabled={journalMutation.isPending}
                  className="no-print btn-secondary min-h-11"
                >
                  {journalMutation.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <FileText className="w-4 h-4" aria-hidden="true" />
                  )}
                  {journalMutation.isPending ? t('common.loading') : t('payroll.detail.journalPreview')}
                </button>
              </>
            )}
            {showCancel && (
              <button
                type="button"
                onClick={async () => {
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
                className="no-print flex items-center gap-2 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/30 text-red-600 dark:text-red-400 px-4 py-2 min-h-[44px] rounded-xl hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                {cancelMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Ban className="w-4 h-4" aria-hidden="true" />
                )}
                {cancelMutation.isPending ? t('payroll.detail.cancelling') : t('payroll.detail.cancelRun')}
              </button>
            )}
            {canPay && run.status === 'paid' && (
              <button
                type="button"
                onClick={async () => {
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
                className="no-print flex items-center gap-2 bg-white dark:bg-slate-900 border border-red-200 dark:border-red-500/30 text-red-600 dark:text-red-400 px-4 py-2 min-h-[44px] rounded-xl hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                {reverseMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <RotateCcw className="w-4 h-4" aria-hidden="true" />
                )}
                {reverseMutation.isPending ? t('payroll.detail.reversing') : t('payroll.detail.reverseRun')}
              </button>
            )}
            <span className={`px-3 py-1 rounded-full text-sm font-medium ${PAYROLL_STATUS_STYLES[run.status] ?? 'bg-gray-100 text-gray-900 dark:bg-slate-800 dark:text-slate-200'}`}>
              {payrollStatusLabel(run.status)}
            </span>
          </div>
          ) : (() => {
            const hasSecondary = true;
            return (
              <div className="no-print w-full space-y-2">
                <div className="flex flex-wrap items-center gap-2">
                  <span className={`px-3 py-1 rounded-full text-xs font-medium ${PAYROLL_STATUS_STYLES[run.status] ?? 'bg-gray-100 text-gray-900 dark:bg-slate-800 dark:text-slate-200'}`}>
                    {payrollStatusLabel(run.status)}
                  </span>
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
                      className="btn-primary flex-1 min-h-11"
                    >
                      {submitMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Send className="w-4 h-4" aria-hidden="true" />}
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
                      className="flex-1 min-h-11 flex items-center justify-center gap-2 bg-emerald-600 text-white px-4 py-2 rounded-xl hover:bg-emerald-700 disabled:opacity-50 text-sm font-semibold"
                    >
                      {approveMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <CheckCircle className="w-4 h-4" aria-hidden="true" />}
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
                      className="btn-primary flex-1 min-h-11"
                    >
                      {lockMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Lock className="w-4 h-4" aria-hidden="true" />}
                      {lockMutation.isPending ? t('payroll.detail.locking') : t('payroll.detail.lockMarkPaid')}
                    </button>
                  )}
                  {hasSecondary && (
                    <button
                      type="button"
                      aria-expanded={showMoreActions}
                      onClick={() => setShowMoreActions((prev) => !prev)}
                      className="btn-secondary min-h-11 ml-auto"
                    >
                      <span>{t('nav.portal.more')}</span>
                      <ChevronDown className={`w-4 h-4 transition-transform ${showMoreActions ? 'rotate-180' : ''}`} aria-hidden="true" />
                    </button>
                  )}
                </div>
                {showMoreActions && hasSecondary && (
                  <div className="rounded-xl border border-[var(--border)] bg-[var(--card)] p-2 grid grid-cols-1 gap-2 shadow-sm">
                    <button
                      type="button"
                      onClick={() => {
                        setShowMoreActions(false);
                        setShowParallelValidate(true);
                      }}
                      className="btn-secondary w-full justify-start min-h-11"
                    >
                      <GitCompare className="w-4 h-4" aria-hidden="true" />
                      {t('payroll.parallelValidate.button')}
                    </button>
                    {canDownloadPayslips(run.status) && (
                      <>
                        <button
                          type="button"
                          onClick={handleDownloadPayslips}
                          disabled={downloadingPayslips}
                          className="btn-secondary w-full justify-start min-h-11"
                        >
                          {downloadingPayslips ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Download className="w-4 h-4" aria-hidden="true" />}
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
                            className="btn-secondary w-full justify-start min-h-11"
                          >
                            {t('common.cancel')}
                          </button>
                        )}
                        {canPay && (
                          <button
                            type="button"
                            onClick={() => void handleEmailPayslips()}
                            disabled={emailingPayslips}
                            className="btn-secondary w-full justify-start min-h-11"
                          >
                            {emailingPayslips ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Mail className="w-4 h-4" aria-hidden="true" />}
                            {emailingPayslips ? t('payroll.detail.emailingPayslips') : t('payroll.detail.emailPayslips')}
                          </button>
                        )}
                      </>
                    )}
                    {canPay && canDownloadPayslips(run.status) && (
                      <>
                        <div className="space-y-2 rounded-lg border border-gray-100 dark:border-slate-800 p-2">
                          <select
                            value={paymentFormat}
                            onChange={(e) => setPaymentFormat(e.target.value as PaymentFileFormat)}
                            aria-label={t('payroll.detail.paymentFormatLabel')}
                            className="form-input min-h-10 text-sm"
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
                            className="form-input min-h-10 text-sm"
                          />
                          <button
                            type="button"
                            onClick={handleDownloadPaymentFile}
                            disabled={downloadingPayment}
                            className="btn-secondary w-full justify-start min-h-11"
                          >
                            {downloadingPayment ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Download className="w-4 h-4" aria-hidden="true" />}
                            {downloadingPayment ? t('common.downloading') : t('payroll.detail.paymentFile')}
                          </button>
                        </div>
                        <button
                          type="button"
                          onClick={() => journalMutation.mutate()}
                          disabled={journalMutation.isPending}
                          className="btn-secondary w-full justify-start min-h-11"
                        >
                          {journalMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <FileText className="w-4 h-4" aria-hidden="true" />}
                          {journalMutation.isPending ? t('common.loading') : t('payroll.detail.journalPreview')}
                        </button>
                      </>
                    )}
                    {canApprove && run.status === 'pending_approval' && (
                      <button
                        type="button"
                        onClick={async () => {
                          const reason = await promptDialog({
                            title: t('payroll.detail.return'),
                            description: t('payroll.detail.returnPrompt'),
                            confirmLabel: t('payroll.detail.return'),
                            variant: 'warning',
                          });
                          if (reason !== null) returnMutation.mutate(reason || undefined);
                        }}
                        disabled={returnMutation.isPending}
                        className="btn-secondary w-full justify-start min-h-11"
                      >
                        {returnMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <RotateCcw className="w-4 h-4" aria-hidden="true" />}
                        {returnMutation.isPending ? t('payroll.detail.returning') : t('payroll.detail.return')}
                      </button>
                    )}
                    {showCancel && (
                      <button
                        type="button"
                        onClick={async () => {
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
                        className="btn-secondary w-full justify-start min-h-11 text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30"
                      >
                        {cancelMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Ban className="w-4 h-4" aria-hidden="true" />}
                        {cancelMutation.isPending ? t('payroll.detail.cancelling') : t('payroll.detail.cancelRun')}
                      </button>
                    )}
                    {canManageDraft && canDeletePayrollRun(run) && (
                      <button
                        type="button"
                        onClick={async () => {
                          const ok = await confirmDialog({
                            description: t('payroll.deleteConfirm', { period: periodLabel }),
                            variant: 'danger',
                          });
                          if (ok) deleteMutation.mutate();
                        }}
                        disabled={deleteMutation.isPending}
                        className="btn-secondary w-full justify-start min-h-11 text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30"
                      >
                        {deleteMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Trash2 className="w-4 h-4" aria-hidden="true" />}
                        {deleteMutation.isPending ? t('common.deleting') : t('common.delete')}
                      </button>
                    )}
                    {canPay && run.status === 'paid' && (
                      <button
                        type="button"
                        onClick={async () => {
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
                        className="btn-secondary w-full justify-start min-h-11 text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30"
                      >
                        {reverseMutation.isPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <RotateCcw className="w-4 h-4" aria-hidden="true" />}
                        {reverseMutation.isPending ? t('payroll.detail.reversing') : t('payroll.detail.reverseRun')}
                      </button>
                    )}
                  </div>
                )}
              </div>
            );
          })()
        }
      />

      <PayrollLifecycleStepper status={run.status} />
      {lifecycleError && (
        <div
          className="mb-6 rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
          role="alert"
        >
          {lifecycleError}
        </div>
      )}
      {canApprove && run.status === 'pending_approval' && selfApprovalBlocked && (
        <div
          className="no-print mb-6 rounded-xl border border-amber-200 dark:border-amber-900/50 bg-amber-50 dark:bg-amber-950/30 px-4 py-3 text-sm text-amber-800 dark:text-amber-200"
          role="alert"
        >
          {t('payroll.detail.selfApprovalBlocked')}
        </div>
      )}
      {canApprove && run.status === 'pending_approval' && selfApprovalOverride && (
        <div
          className="no-print mb-6 rounded-xl border border-amber-200 dark:border-amber-900/50 bg-amber-50 dark:bg-amber-950/30 px-4 py-3 text-sm text-amber-800 dark:text-amber-200"
          role="status"
        >
          {t('payroll.detail.selfApprovalOverrideNotice')}
        </div>
      )}
      {run.status === 'paid' && (
        <div className="mb-6 rounded-xl border border-emerald-200 dark:border-emerald-900/50 bg-emerald-50 dark:bg-emerald-950/30 px-4 py-3 text-sm text-emerald-700 dark:text-emerald-300">
          {t('payroll.detail.paidNotice')}
        </div>
      )}
      {run.status === 'pending_approval' && (
        <div className="mb-6 rounded-xl border border-blue-200 dark:border-blue-900/50 bg-blue-50 dark:bg-blue-950/30 px-4 py-3 text-sm text-blue-700 dark:text-blue-300">
          {t('payroll.detail.pendingNotice')}
        </div>
      )}
      {run.status === 'cancelled' && (
        <div className="mb-6 rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300">
          {t('payroll.detail.cancelledNotice', {
            reason: run.cancel_reason ? t('payroll.detail.cancelledReason', { reason: run.cancel_reason }) : '',
            date: run.cancelled_at ? t('payroll.detail.cancelledOn', { date: formatDate(run.cancelled_at) }) : '',
          })}
        </div>
      )}

      <PayrollAuditTimeline
        logs={auditLogs}
        isLoading={loadingAuditLogs}
        isError={auditLogsError}
        error={auditLogsErrorObj}
        onRetry={() => void refetchAuditLogs()}
      />

      {/* Summary Cards */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4 mb-6">
        <div className="card !p-3.5 sm:!p-4 min-w-0">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.totals.gross')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-gray-900 dark:text-slate-100">{formatMYR(run.total_gross)}</p>
        </div>
        <div className="card !p-3.5 sm:!p-4 min-w-0">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.totals.net')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-emerald-600 dark:text-emerald-400">{formatMYR(run.total_net)}</p>
        </div>
        <div className="card !p-3.5 sm:!p-4 min-w-0">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.totals.employerCost')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-gray-900 dark:text-slate-100">{formatMYR(run.total_employer_cost)}</p>
        </div>
        <div className="card !p-3.5 sm:!p-4 min-w-0">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.totals.pcb')}</p>
          <p className="text-base sm:text-lg font-bold mt-1 tabular-nums break-words text-gray-900 dark:text-slate-100">{formatMYR(run.total_pcb)}</p>
        </div>
      </div>

      {/* Statutory Summary */}
      <div className="grid grid-cols-1 sm:grid-cols-3 lg:grid-cols-5 gap-4 mb-6">
        <div className="card !p-4">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.preview.epfFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums text-gray-900 dark:text-slate-100">
            {formatMYR(run.total_epf_employee)} + {formatMYR(run.total_epf_employer)}
          </p>
        </div>
        <div className="card !p-4">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.preview.socsoFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums text-gray-900 dark:text-slate-100">
            {formatMYR(run.total_socso_employee)} + {formatMYR(run.total_socso_employer)}
          </p>
        </div>
        <div className="card !p-4">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.preview.eisFull')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums text-gray-900 dark:text-slate-100">
            {formatMYR(run.total_eis_employee)} + {formatMYR(run.total_eis_employer)}
          </p>
        </div>
        <div className="card !p-4">
          <p className="text-xs text-gray-500 dark:text-slate-400">{t('payroll.fields.lindung24hShort')}</p>
          <p className="text-sm font-bold mt-1 tabular-nums text-gray-900 dark:text-slate-100">
            {formatMYR(run.total_lindung_24h_employee)}
          </p>
        </div>
        <div className="card !p-4">
          <p className="text-xs text-gray-500 dark:text-slate-400">CP38</p>
          <p className="text-sm font-bold mt-1 tabular-nums text-gray-900 dark:text-slate-100">
            {formatMYR(run.total_cp38)}
          </p>
        </div>
      </div>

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
    </div>
  );
}
