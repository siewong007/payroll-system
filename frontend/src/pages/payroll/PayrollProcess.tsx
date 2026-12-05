import { useEffect, useId, useState } from 'react';
import { useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Calculator, Loader2, RefreshCw } from 'lucide-react';
import { createPayrollEntry, deletePayrollEntry, getPayrollEntries, getPayrollGroups, previewPayroll, processPayroll, updatePayrollEntry } from '@/api/payroll';
import { getJob } from '@/api/jobs';
import { formatEmployeeLabel } from '@/lib/employeeFields';
import { getErrorMessage, translateServerMessage } from '@/lib/utils';
import { monthName } from '@/lib/format';
import { PayrollPreviewPanel } from './PayrollPreviewPanel';
import { PayrollLifecycleStepper } from './PayrollLifecycleStepper';
import { FormField } from '@/components/ui/FormField';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { PageHeader } from '@/components/ui/PageHeader';
import { useToast } from '@/lib/toast';
import { usePermissions } from '@/hooks/usePermissions';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import type { PayrollEntryWithEmployee } from '@/types';
import { MONTH_VALUES, getEntryKind } from './payrollProcessUtils';
import { AttendanceStagingModal } from './AttendanceStagingModal';
import { StagedEntriesCard } from './StagedEntriesCard';

export function PayrollProcess() {
  const { t } = useTranslation();
  const toast = useToast();
  const { can } = usePermissions();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const now = new Date();
  const taxableCheckboxId = useId();
  const defaultDesc = t('payroll.process.defaultDescription');
  const [attendanceStagingOpen, setAttendanceStagingOpen] = useState(false);

  const [groupId, setGroupId] = useState('');
  const [year, setYear] = useState(now.getFullYear());
  const [month, setMonth] = useState(now.getMonth() + 1);
  const [notes, setNotes] = useState('');
  const [processError, setProcessError] = useState('');
  const [editingEntry, setEditingEntry] = useState<PayrollEntryWithEmployee | null>(null);
  const [deletingEntryId, setDeletingEntryId] = useState<string | null>(null);
  const [entryError, setEntryError] = useState('');
  const [entryForm, setEntryForm] = useState({
    employee_id: '',
    // Carried alongside the id so editing an entry can show the employee's name
    // without the picker having to find them in a page of results.
    employee_label: '',
    category: 'earning' as 'earning' | 'deduction',
    item_type: 'monthly_allowance',
    description: defaultDesc,
    amount: '',
    quantity: '',
    rate: '',
    is_taxable: true,
  });

  const {
    data: groups,
    isError: groupsError,
    error: groupsErrorObj,
    refetch: refetchGroups,
  } = useQuery({
    queryKey: ['payrollGroups'],
    queryFn: getPayrollGroups,
  });

  const {
    data: entries = [],
    isError: entriesError,
    error: entriesErrorObj,
    refetch: refetchEntries,
  } = useQuery({
    queryKey: ['payrollEntries', year, month],
    queryFn: () => getPayrollEntries({ period_year: year, period_month: month }),
  });

  // Processing is now a two-step review: the preview holds the projected run so
  // the operator confirms figures rather than discovering them afterwards.
  const previewMutation = useMutation({
    mutationFn: previewPayroll,
    onError: (err: unknown) => {
      setProcessError(getErrorMessage(err, t('payroll.process.previewFailed')));
    },
    onSuccess: () => setProcessError(''),
  });

  // Processing is detached: submit returns a job, and this poll follows it to
  // the terminal state — `result.run_id` on success, `error` on failure.
  const [jobId, setJobId] = useState<string | null>(null);
  const mutation = useMutation({
    mutationFn: processPayroll,
    onSuccess: (job) => {
      setProcessError('');
      setJobId(job.id);
    },
    onError: (err: unknown) => {
      setProcessError(getErrorMessage(err, t('payroll.process.processFailed')));
    },
  });

  const {
    data: processJob,
    isError: jobPollError,
    error: jobPollErrorObj,
    refetch: refetchJob,
  } = useQuery({
    queryKey: ['payrollProcessJob', jobId],
    queryFn: () => getJob(jobId as string),
    enabled: jobId !== null,
    refetchInterval: (query) =>
      query.state.status !== 'error' &&
      (query.state.data?.status === 'pending' || query.state.data?.status === 'running')
        ? 1_000
        : false,
  });

  const jobRunning =
    jobId !== null &&
    processJob?.status !== 'succeeded' &&
    processJob?.status !== 'failed';

  const preview = previewMutation.data;
  const adjustmentsLocked = Boolean(preview) || jobRunning;

  const entryDirty = Boolean(
    editingEntry ||
      entryForm.employee_id ||
      entryForm.amount.trim() ||
      entryForm.quantity.trim() ||
      entryForm.rate.trim() ||
      entryForm.description.trim() !== defaultDesc ||
      notes.trim(),
  );
  useUnsavedChanges(jobRunning || entryDirty);

  useEffect(() => {
    if (!processJob) return;
    if (processJob.status === 'succeeded') {
      const runId = (processJob.result as { run_id?: string } | null)?.run_id;
      queryClient.invalidateQueries({ queryKey: ['payrollRuns'] });
      queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
      queryClient.invalidateQueries({ queryKey: ['dashboard-summary'] });
      setJobId(null);
      if (runId) navigate(`/payroll/${runId}`);
    } else if (processJob.status === 'failed') {
      setProcessError(
        processJob.error
          ? translateServerMessage(processJob.error)
          : t('payroll.process.processFailed'),
      );
      setJobId(null);
    }
  }, [processJob, navigate, queryClient, t]);

  const saveEntryMutation = useMutation({
    mutationFn: () => {
      const amount = Math.round(Number(entryForm.amount) * 100);
      const payload = {
        employee_id: entryForm.employee_id,
        period_year: year,
        period_month: month,
        category: entryForm.category,
        item_type: entryForm.item_type,
        description: entryForm.description,
        amount,
        quantity: entryForm.quantity ? Number(entryForm.quantity) : undefined,
        rate: entryForm.rate ? Math.round(Number(entryForm.rate) * 100) : undefined,
        clear_quantity: editingEntry ? Boolean(editingEntry.quantity && !entryForm.quantity.trim()) : undefined,
        clear_rate: editingEntry ? Boolean(editingEntry.rate && !entryForm.rate.trim()) : undefined,
        is_taxable: entryForm.is_taxable,
      };

      return editingEntry
        ? updatePayrollEntry(editingEntry.id, payload)
        : createPayrollEntry(payload);
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['payrollEntries'] });
      invalidatePreview();
      resetEntryForm();
    },
    onError: (err: unknown) => {
      setEntryError(getErrorMessage(err, t('payroll.process.saveEntryFailed')));
    },
  });

  const deleteEntryMutation = useMutation({
    mutationFn: deletePayrollEntry,
    onMutate: (entryId) => setDeletingEntryId(entryId),
    onSuccess: (_data, deletedId) => {
      queryClient.invalidateQueries({ queryKey: ['payrollEntries'] });
      invalidatePreview();
      if (editingEntry?.id === deletedId) {
        resetEntryForm();
      }
    },
    onError: (err: unknown) => {
      toast.error(getErrorMessage(err, t('payroll.process.deleteEntryFailed')));
    },
    onSettled: () => setDeletingEntryId(null),
  });

  const runRequest = () => ({
    payroll_group_id: groupId,
    period_year: year,
    period_month: month,
    notes: notes || undefined,
  });

  const handleReview = () => {
    if (!groupId) return;
    setProcessError('');
    previewMutation.mutate(runRequest());
  };

  const handleProcess = () => {
    if (!groupId) return;
    mutation.mutate(runRequest());
  };

  /// Any change to the period, the group, or the staged entries makes the
  /// reviewed figures stale, so the preview is discarded rather than left
  /// showing numbers that no longer describe what would be committed.
  const invalidatePreview = () => {
    if (previewMutation.data || previewMutation.isError) previewMutation.reset();
  };

  const resetEntryForm = () => {
    setEditingEntry(null);
    setEntryError('');
    setEntryForm({
      employee_id: '',
      employee_label: '',
      category: 'earning',
      item_type: 'monthly_allowance',
      description: t('payroll.process.defaultDescription'),
      amount: '',
      quantity: '',
      rate: '',
      is_taxable: true,
    });
  };

  const startEditEntry = (entry: PayrollEntryWithEmployee) => {
    if (adjustmentsLocked) return;
    setEditingEntry(entry);
    setEntryError('');
    setEntryForm({
      employee_id: entry.employee_id,
      employee_label: formatEmployeeLabel(entry.employee_name, entry.employee_number) ?? '',
      category: entry.category,
      item_type: entry.item_type,
      description: entry.description,
      amount: (entry.amount / 100).toFixed(2),
      quantity: entry.quantity ? String(entry.quantity) : '',
      rate: entry.rate ? (entry.rate / 100).toFixed(2) : '',
      is_taxable: entry.is_taxable ?? true,
    });
  };

  const handleSaveEntry = () => {
    if (adjustmentsLocked) return;
    setEntryError('');
    if (!entryForm.employee_id || !entryForm.description.trim() || !entryForm.amount.trim()) {
      setEntryError(t('payroll.process.entryRequired'));
      return;
    }
    const parsedAmount = Number(entryForm.amount);
    if (!Number.isFinite(parsedAmount) || parsedAmount <= 0) {
      setEntryError(t('payroll.process.amountPositive'));
      return;
    }
    if (entryForm.quantity.trim()) {
      const parsedQuantity = Number(entryForm.quantity);
      if (!Number.isFinite(parsedQuantity) || parsedQuantity < 0) {
        setEntryError(t('payroll.process.quantityInvalid'));
        return;
      }
    }
    if (entryForm.rate.trim()) {
      const parsedRate = Number(entryForm.rate);
      if (!Number.isFinite(parsedRate) || parsedRate < 0) {
        setEntryError(t('payroll.process.rateInvalid'));
        return;
      }
    }
    saveEntryMutation.mutate();
  };

  const selectedEntryKind = getEntryKind(entryForm);

  return (
    <div className="max-w-6xl space-y-6">
      <PageHeader
        title={t('payroll.process.title')}
        actions={<HelpArticleLink slug={preview?.blocking.length ? 'blocked-payroll' : 'preview-payroll'} />}
        breadcrumbs={[
          { label: t('nav.payroll'), href: '/payroll' },
          { label: t('payroll.process.title') },
        ]}
      />

      <PayrollLifecycleStepper status={preview ? 'processed' : 'draft'} />

      {jobId !== null && jobPollError && (
        <div
          className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between"
          role="alert"
        >
          <span>{getErrorMessage(jobPollErrorObj, t('payroll.process.jobPollFailed'))}</span>
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => void refetchJob()}
              className="btn-secondary"
            >
              <RefreshCw className="w-4 h-4" aria-hidden="true" />
              {t('common.retry')}
            </button>
            <button
              type="button"
              onClick={() => setJobId(null)}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
          </div>
        </div>
      )}

      {preview && (
        <PayrollPreviewPanel
          preview={preview}
          onProcess={handleProcess}
          onBack={() => previewMutation.reset()}
          isProcessing={mutation.isPending || jobRunning}
          processingNote={
            jobRunning
              ? processJob?.progress_total
                ? t('payroll.process.progressLine', {
                    done: processJob.progress_done,
                    total: processJob.progress_total,
                  })
                : t('payroll.process.queuedNote')
              : undefined
          }
        />
      )}

      {processError && (
        <div
          className="whitespace-pre-line rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
          role="alert"
        >
          {processError}
        </div>
      )}

      <div className={`card space-y-6 max-w-2xl ${preview ? 'hidden' : ''}`}>
        <FormField label={t('employees.form.payrollGroup')} required>
          {(aria) => (
            <select
              {...aria}
              value={groupId}
              onChange={(e) => {
                setGroupId(e.target.value);
                invalidatePreview();
              }}
              className="form-input"
            >
              <option value="">{t('payroll.process.selectGroup')}</option>
              {groups?.map((g) => (
                <option key={g.id} value={g.id}>
                  {t('payroll.process.groupOption', { name: g.name, cutoff: g.cutoff_day, pay: g.payment_day })}
                </option>
              ))}
            </select>
          )}
        </FormField>
        {groupsError && (
          <div
            role="alert"
            className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300 flex items-center justify-between gap-2"
          >
            <span>{getErrorMessage(groupsErrorObj, t('common.error'))}</span>
            <button type="button" onClick={() => void refetchGroups()} className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 text-xs shrink-0">
              {t('common.retry')}
            </button>
          </div>
        )}

        <div className="grid grid-cols-2 gap-3 sm:gap-4">
          <FormField label={t('payroll.process.year')} required>
            {(aria) => (
              <select
                {...aria}
                value={year}
                onChange={(e) => {
                  setYear(parseInt(e.target.value, 10));
                  invalidatePreview();
                  if (editingEntry) resetEntryForm();
                }}
                className="form-input"
              >
                {[year - 1, year, year + 1].map((y) => (
                  <option key={y} value={y}>{y}</option>
                ))}
              </select>
            )}
          </FormField>
          <FormField label={t('payroll.process.month')} required>
            {(aria) => (
              <select
                {...aria}
                value={month}
                onChange={(e) => {
                  setMonth(parseInt(e.target.value, 10));
                  invalidatePreview();
                  if (editingEntry) resetEntryForm();
                }}
                className="form-input"
              >
                {MONTH_VALUES.map((m) => (
                  <option key={m} value={m}>{monthName(m)}</option>
                ))}
              </select>
            )}
          </FormField>
        </div>

        <FormField label={t('payroll.process.notesLabel')}>
          {(aria) => (
            <textarea
              {...aria}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              rows={3}
              className="form-input"
              placeholder={t('payroll.process.notesPlaceholder')}
            />
          )}
        </FormField>

        <div className="rounded-xl border border-amber-200 dark:border-amber-900/50 bg-amber-50 dark:bg-amber-950/30 p-4 text-sm text-amber-800 dark:text-amber-200">
          {t('payroll.process.previewNotice')}
        </div>

        <button
          type="button"
          onClick={handleReview}
          disabled={!groupId || previewMutation.isPending}
          className="btn-primary min-h-11 w-full sm:w-auto justify-center px-6"
        >
          {previewMutation.isPending ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <Calculator className="w-4 h-4" aria-hidden="true" />
          )}
          {previewMutation.isPending ? t('payroll.process.calculating') : t('payroll.process.reviewButton')}
        </button>
      </div>
      <StagedEntriesCard
        year={year}
        month={month}
        entries={entries}
        editingEntry={editingEntry}
        entryForm={entryForm}
        setEntryForm={setEntryForm}
        selectedEntryKind={selectedEntryKind}
        adjustmentsLocked={adjustmentsLocked}
        jobRunning={jobRunning}
        entryError={entryError}
        entriesError={entriesError}
        entriesErrorMessage={entriesError ? getErrorMessage(entriesErrorObj, t('common.error')) : ''}
        taxableCheckboxId={taxableCheckboxId}
        savePending={saveEntryMutation.isPending}
        deletingEntryId={deletingEntryId}
        deletePending={deleteEntryMutation.isPending}
        onRefetchEntries={() => void refetchEntries()}
        onResetEntryForm={resetEntryForm}
        onSaveEntry={handleSaveEntry}
        onStartEditEntry={startEditEntry}
        onDeleteEntry={(id) => deleteEntryMutation.mutate(id)}
        onOpenAttendanceStaging={can('manage_payroll_draft') ? () => setAttendanceStagingOpen(true) : undefined}
      />
      <AttendanceStagingModal
        open={attendanceStagingOpen}
        onClose={() => setAttendanceStagingOpen(false)}
        year={year}
        month={month}
      />
    </div>
  );
}
