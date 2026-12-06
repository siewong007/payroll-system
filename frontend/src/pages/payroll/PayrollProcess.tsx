import { useEffect, useId, useState } from 'react';
import { useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Calculator, Loader2, RefreshCw } from 'lucide-react';
import { createPayrollEntry, deletePayrollEntry, getPayrollEntries, getPayrollGroups, previewPayroll, processPayroll, updatePayrollEntry } from '@/api/payroll';
import { getPayComponents } from '@/api/payComponents';
import { getJob } from '@/api/jobs';
import { fetchAllEmployees, formatEmployeeLabel } from '@/lib/employeeFields';
import { getErrorMessage, parseRmToSen, translateServerMessage } from '@/lib/utils';
import { monthName } from '@/lib/format';
import { PayrollPreviewPanel } from './PayrollPreviewPanel';
import { PayrollLifecycleStepper } from './PayrollLifecycleStepper';
import { FormField } from '@/components/ui/FormField';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { PageHeader } from '@/components/ui/PageHeader';
import { useToast } from '@/lib/toast';
import { usePermissions } from '@/hooks/usePermissions';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import type { PayrollEntryWithEmployee, PayrollRunType } from '@/types';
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
  const [runType, setRunType] = useState<PayrollRunType>('regular');
  const [selectedEmployeeIds, setSelectedEmployeeIds] = useState<string[]>([]);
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
    pay_component_id: '',
    category: 'earning' as 'earning' | 'deduction',
    item_type: 'monthly_allowance',
    description: defaultDesc,
    amount: '',
    quantity: '',
    rate: '',
    is_taxable: true,
  });

  const { data: payComponents = [] } = useQuery({
    queryKey: ['pay-components', { includeInactive: false }],
    queryFn: () => getPayComponents(),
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

  const { data: activeEmployees = [] } = useQuery({
    queryKey: ['payroll-offcycle-employees', groupId],
    queryFn: () => fetchAllEmployees({ is_active: true }),
    enabled: runType !== 'regular',
  });
  const eligibleOffCycleEmployees = activeEmployees.filter(
    (emp) => !groupId || emp.payroll_group_id === groupId,
  );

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
      const amount = parseRmToSen(entryForm.amount);
      if (amount === null) {
        throw new Error(t('payroll.process.saveEntryFailed'));
      }
      const rate = entryForm.rate.trim() ? parseRmToSen(entryForm.rate) : undefined;
      if (rate === null) {
        throw new Error(t('payroll.process.saveEntryFailed'));
      }
      const payload = {
        employee_id: entryForm.employee_id,
        period_year: year,
        period_month: month,
        category: entryForm.category,
        item_type: entryForm.item_type,
        description: entryForm.description,
        amount,
        quantity: entryForm.quantity ? Number(entryForm.quantity) : undefined,
        rate,
        clear_quantity: editingEntry ? Boolean(editingEntry.quantity && !entryForm.quantity.trim()) : undefined,
        clear_rate: editingEntry ? Boolean(editingEntry.rate && !entryForm.rate.trim()) : undefined,
        pay_component_id: entryForm.pay_component_id || undefined,
        clear_pay_component: editingEntry
          ? Boolean(editingEntry.pay_component_id && !entryForm.pay_component_id)
          : undefined,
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
    run_type: runType,
    employee_ids:
      runType !== 'regular' && selectedEmployeeIds.length > 0 ? selectedEmployeeIds : undefined,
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
      pay_component_id: '',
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
      pay_component_id: entry.pay_component_id ?? '',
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

      <div className={`card space-y-5 ${preview ? 'hidden' : ''}`}>
        <div className="section-header !mb-0">
          <h2 className="section-title">{t('payroll.process.title')}</h2>
        </div>
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-start">
          <div className="space-y-4">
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
                className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-4 py-3 text-sm text-red-700 dark:text-red-300 flex items-center justify-between gap-2"
              >
                <span>{getErrorMessage(groupsErrorObj, t('common.error'))}</span>
                <button type="button" onClick={() => void refetchGroups()} className="btn-secondary shrink-0">
                  {t('common.retry')}
                </button>
              </div>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 sm:gap-4">
              <FormField label={t('payroll.process.runTypeLabel')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={runType}
                    onChange={(e) => {
                      const nextType = e.target.value as PayrollRunType;
                      setRunType(nextType);
                      if (nextType === 'regular') {
                        setSelectedEmployeeIds([]);
                      }
                      invalidatePreview();
                    }}
                    className="form-input"
                  >
                    <option value="regular">{t('payroll.runTypes.regular')}</option>
                    <option value="bonus">{t('payroll.runTypes.bonus')}</option>
                    <option value="commission">{t('payroll.runTypes.commission')}</option>
                    <option value="off_cycle">{t('payroll.runTypes.off_cycle')}</option>
                    <option value="final_settlement">{t('payroll.runTypes.final_settlement')}</option>
                  </select>
                )}
              </FormField>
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
                    className="form-input tabular-nums"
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

            {runType !== 'regular' && (
              <div className="space-y-3 rounded-lg border border-blue-200 dark:border-blue-500/30 bg-blue-50/70 dark:bg-blue-500/10 p-4">
                <p className="text-xs text-blue-800 dark:text-blue-200">
                  {t('payroll.process.offCycleNotice')}
                </p>
                <div className="space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-[var(--foreground)]">
                      {t('payroll.process.employeeFilterLabel')}
                    </span>
                    {selectedEmployeeIds.length > 0 && (
                      <button
                        type="button"
                        onClick={() => {
                          setSelectedEmployeeIds([]);
                          invalidatePreview();
                        }}
                        className="btn-ghost min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2 text-xs text-blue-700 dark:text-blue-300"
                      >
                        {t('payroll.process.clearEmployeeFilter')}
                      </button>
                    )}
                  </div>
                  <div className="max-h-36 overflow-y-auto rounded-lg border border-[var(--border)] bg-[var(--card)] p-2 space-y-1">
                    {eligibleOffCycleEmployees.length === 0 ? (
                      <p className="text-xs text-[var(--muted-foreground)] px-1 py-1">
                        {t('payroll.process.allGroupEmployeesHint')}
                      </p>
                    ) : (
                      eligibleOffCycleEmployees.map((emp) => {
                        const checked = selectedEmployeeIds.includes(emp.id);
                        return (
                          <label
                            key={emp.id}
                            className="flex min-h-11 sm:min-h-8 items-center gap-2 px-2 py-1 rounded hover:bg-[var(--surface-subtle)] text-xs cursor-pointer"
                          >
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={(e) => {
                                const next = e.target.checked
                                  ? [...selectedEmployeeIds, emp.id]
                                  : selectedEmployeeIds.filter((id) => id !== emp.id);
                                setSelectedEmployeeIds(next);
                                invalidatePreview();
                              }}
                              className="h-4 w-4 rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
                            />
                            <span className="font-medium text-[var(--foreground)]">
                              {emp.full_name}
                            </span>
                            <span className="text-[var(--muted-foreground)] tabular-nums">
                              ({emp.employee_number})
                            </span>
                          </label>
                        );
                      })
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>

          <div className="space-y-4">
            <FormField label={t('payroll.process.notesLabel')}>
              {(aria) => (
                <textarea
                  {...aria}
                  value={notes}
                  onChange={(e) => setNotes(e.target.value)}
                  rows={4}
                  className="form-input"
                  placeholder={t('payroll.process.notesPlaceholder')}
                />
              )}
            </FormField>

            <div className="rounded-lg border border-amber-200 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 p-4 text-sm text-amber-800 dark:text-amber-200">
              {t('payroll.process.previewNotice')}
            </div>

            <div className="flex justify-end">
              <button
                type="button"
                onClick={handleReview}
                disabled={!groupId || previewMutation.isPending}
                className="btn-primary w-full sm:w-auto px-6"
              >
                {previewMutation.isPending ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Calculator className="w-4 h-4" aria-hidden="true" />
                )}
                {previewMutation.isPending ? t('payroll.process.calculating') : t('payroll.process.reviewButton')}
              </button>
            </div>
          </div>
        </div>
      </div>
      <StagedEntriesCard
        year={year}
        month={month}
        entries={entries}
        payComponents={payComponents}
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
