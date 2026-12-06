import { useState, type Dispatch, type SetStateAction } from 'react';
import { useTranslation } from 'react-i18next';
import { CalendarClock, ChevronDown, Loader2, Lock, Pencil, Plus, Trash2, X } from 'lucide-react';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatMYR } from '@/lib/utils';
import { formatPeriod } from '@/lib/format';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { useConfirm } from '@/lib/confirm';
import type { PayComponent, PayrollEntryWithEmployee } from '@/types';
import { formatEntryItemType, getEntryKindLabel, type EntryKind } from './payrollProcessUtils';

export interface StagedEntryFormState {
  employee_id: string;
  employee_label: string;
  pay_component_id: string;
  category: 'earning' | 'deduction';
  item_type: string;
  description: string;
  amount: string;
  quantity: string;
  rate: string;
  is_taxable: boolean;
}

export function StagedEntriesCard({
  year,
  month,
  entries,
  payComponents,
  editingEntry,
  entryForm,
  setEntryForm,
  selectedEntryKind,
  adjustmentsLocked,
  jobRunning,
  entryError,
  entriesError,
  entriesErrorMessage,
  taxableCheckboxId,
  savePending,
  deletingEntryId,
  deletePending,
  onRefetchEntries,
  onResetEntryForm,
  onSaveEntry,
  onStartEditEntry,
  onDeleteEntry,
  onOpenAttendanceStaging,
}: {
  year: number;
  month: number;
  entries: PayrollEntryWithEmployee[];
  payComponents: PayComponent[];
  editingEntry: PayrollEntryWithEmployee | null;
  entryForm: StagedEntryFormState;
  setEntryForm: Dispatch<SetStateAction<StagedEntryFormState>>;
  selectedEntryKind: EntryKind;
  adjustmentsLocked: boolean;
  jobRunning: boolean;
  entryError: string;
  entriesError: boolean;
  entriesErrorMessage: string;
  taxableCheckboxId: string;
  savePending: boolean;
  deletingEntryId: string | null;
  deletePending: boolean;
  onRefetchEntries: () => void;
  onResetEntryForm: () => void;
  onSaveEntry: () => void;
  onStartEditEntry: (entry: PayrollEntryWithEmployee) => void;
  onDeleteEntry: (id: string) => void;
  onOpenAttendanceStaging?: () => void;
}) {
  const { t } = useTranslation();
  const confirmDialog = useConfirm();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const [mobileExpanded, setMobileExpanded] = useState(false);
  const showBody = isDesktop || mobileExpanded || entries.length > 0 || Boolean(editingEntry) || adjustmentsLocked;
  const selectedComponent = payComponents.find((c) => c.id === entryForm.pay_component_id);

  const handlePayComponentChange = (componentId: string) => {
    const comp = payComponents.find((c) => c.id === componentId);
    if (!comp) {
      setEntryForm((prev) => ({
        ...prev,
        pay_component_id: '',
      }));
      return;
    }
    setEntryForm((prev) => {
      const prevComp = payComponents.find((c) => c.id === prev.pay_component_id);
      const shouldReplaceDesc =
        !prev.description.trim() ||
        prev.description === t('payroll.process.defaultDescription') ||
        (prevComp && prev.description === prevComp.name);
      return {
        ...prev,
        pay_component_id: comp.id,
        category: comp.category,
        item_type: comp.item_type,
        is_taxable: comp.category === 'earning' ? comp.subject_to_pcb : false,
        description: shouldReplaceDesc ? comp.name : prev.description,
      };
    });
  };
  return (
      <div className="card overflow-hidden !p-0">
        <div className="flex flex-col gap-2 border-b border-gray-100 dark:border-slate-800 px-4 sm:px-6 py-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start justify-between gap-2">
            <div>
              <h2 className="font-semibold text-gray-900 dark:text-slate-100">
                {t('payroll.process.adjustmentsTitle')}
                {entries.length > 0 && (
                  <span className="ml-2 text-xs font-medium text-[var(--muted-foreground)] tabular-nums">
                    ({entries.length})
                  </span>
                )}
              </h2>
              <p className="text-sm text-[var(--muted-foreground)]">
                {t('payroll.process.adjustmentsBody')}
              </p>
            </div>
            {!isDesktop && !showBody && (
              <button
                type="button"
                onClick={() => setMobileExpanded(true)}
                aria-expanded={false}
                aria-label={t('payroll.process.adjustmentsTitle')}
                className="btn-secondary shrink-0"
              >
                <Plus className="w-4 h-4" aria-hidden="true" />
                {t('common.add')}
              </button>
            )}
            {!isDesktop && showBody && entries.length === 0 && !editingEntry && !adjustmentsLocked && (
              <button
                type="button"
                onClick={() => setMobileExpanded(false)}
                aria-expanded={true}
                aria-label={t('payroll.process.adjustmentsTitle')}
                className="btn-ghost min-w-11 !p-0"
              >
                <ChevronDown className="w-4 h-4 rotate-180" aria-hidden="true" />
              </button>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {onOpenAttendanceStaging && !adjustmentsLocked && !jobRunning && (
              <button
                type="button"
                onClick={onOpenAttendanceStaging}
                className="btn-secondary w-full sm:w-auto"
              >
                <CalendarClock className="w-4 h-4" aria-hidden="true" />
                {t('payroll.process.stageFromAttendance')}
              </button>
            )}
          </div>
        </div>

        {showBody && (
        <>

        {adjustmentsLocked && (
          <div className="flex items-center gap-2 border-b border-amber-200 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-6 py-3 text-xs text-amber-800 dark:text-amber-200">
            <Lock className="w-4 h-4 shrink-0" aria-hidden="true" />
            <span>
              {jobRunning
                ? t('payroll.process.adjustmentsLockedRunning')
                : t('payroll.process.adjustmentsLockedPreview')}
            </span>
          </div>
        )}

        <fieldset
          disabled={adjustmentsLocked}
          className="grid grid-cols-1 gap-4 border-b border-[var(--border)] p-4 sm:p-6 md:grid-cols-2 xl:grid-cols-6 disabled:opacity-60"
        >
          <div className="md:col-span-2 xl:col-span-2">
            <FormField label={t('employees.columns.employee')} required>
              {(aria) => (
                /* Keyed on the entry so switching between two edits cannot leave the
                   previous employee's name in the box. */
                <EmployeePicker
                  key={editingEntry?.id ?? 'new'}
                  id={aria.id}
                  aria-describedby={aria['aria-describedby']}
                  value={entryForm.employee_id}
                  onChange={(id, label) => setEntryForm((prev) => ({ ...prev, employee_id: id, employee_label: label }))}
                  initialLabel={entryForm.employee_label || undefined}
                />
              )}
            </FormField>
          </div>
          <div className="md:col-span-2 xl:col-span-2">
            <FormField label={t('payroll.process.payComponent')}>
              {(aria) => (
                <select
                  {...aria}
                  value={entryForm.pay_component_id}
                  onChange={(e) => handlePayComponentChange(e.target.value)}
                  className="form-input"
                >
                  <option value="">{t('payroll.process.payComponentCustom')}</option>
                  {payComponents.map((comp) => (
                    <option key={comp.id} value={comp.id}>
                      {comp.code} — {comp.name}
                    </option>
                  ))}
                </select>
              )}
            </FormField>
            {selectedComponent && selectedComponent.category === 'earning' && (
              <div className="mt-1.5 flex flex-wrap items-center gap-1 text-[11px]">
                {selectedComponent.subject_to_epf && (
                  <span className="rounded bg-emerald-50 dark:bg-emerald-500/15 px-1.5 py-0.5 font-medium text-emerald-700 dark:text-emerald-300">
                    {t('platformAdmin.statutory.domains.epf')}
                  </span>
                )}
                {selectedComponent.subject_to_socso && (
                  <span className="rounded bg-blue-50 dark:bg-blue-500/15 px-1.5 py-0.5 font-medium text-blue-700 dark:text-blue-300">
                    {t('platformAdmin.statutory.domains.socso')}
                  </span>
                )}
                {selectedComponent.subject_to_eis && (
                  <span className="rounded bg-indigo-50 dark:bg-indigo-500/15 px-1.5 py-0.5 font-medium text-indigo-700 dark:text-indigo-300">
                    {t('platformAdmin.statutory.domains.eis')}
                  </span>
                )}
                {selectedComponent.subject_to_pcb && (
                  <span className="rounded bg-amber-50 dark:bg-amber-500/15 px-1.5 py-0.5 font-medium text-amber-700 dark:text-amber-300">
                    {t('platformAdmin.statutory.domains.pcb')}
                  </span>
                )}
              </div>
            )}
          </div>
          <div>
            <FormField label={t('payroll.process.entryKind')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={selectedEntryKind}
                  disabled={Boolean(selectedComponent) || adjustmentsLocked}
                  onChange={(e) => {
                    const kind = e.target.value as EntryKind;
                    setEntryForm((prev) => ({
                      ...prev,
                      category: kind === 'deduction' ? 'deduction' : 'earning',
                      item_type: kind === 'monthly_allowance'
                        ? 'monthly_allowance'
                        : kind === 'deduction'
                          ? 'manual_deduction'
                          : 'other_earning',
                      description: kind === 'monthly_allowance' && !prev.description
                        ? t('payroll.process.entryKinds.monthly_allowance')
                        : prev.description,
                    }));
                  }}
                  className="form-input disabled:bg-[var(--surface-subtle)] disabled:text-[var(--muted-foreground)]"
                >
                  <option value="monthly_allowance">{t('payroll.process.entryKinds.monthly_allowance')}</option>
                  <option value="other_earning">{t('payroll.process.entryKinds.other_earning')}</option>
                  <option value="deduction">{t('payroll.process.entryKinds.deduction')}</option>
                </select>
              )}
            </FormField>
          </div>
          <div>
            <FormField label={t('payroll.process.itemType')} required>
              {(aria) => (
                <input
                  {...aria}
                  value={entryForm.item_type}
                  onChange={(e) => setEntryForm((prev) => ({ ...prev, item_type: e.target.value }))}
                  disabled={Boolean(selectedComponent) || selectedEntryKind === 'monthly_allowance' || adjustmentsLocked}
                  className="form-input disabled:bg-[var(--surface-subtle)] disabled:text-[var(--muted-foreground)]"
                  placeholder="monthly_allowance"
                />
              )}
            </FormField>
          </div>
          <div className="md:col-span-2 xl:col-span-2">
            <FormField label={t('payroll.process.description')} required>
              {(aria) => (
                <input
                  {...aria}
                  value={entryForm.description}
                  onChange={(e) => setEntryForm((prev) => ({ ...prev, description: e.target.value }))}
                  className="form-input"
                  placeholder={t('payroll.process.descriptionPlaceholder')}
                />
              )}
            </FormField>
          </div>
          <div>
            <FormField label={t('payroll.process.amountRm')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  inputMode="decimal"
                  min="0"
                  step="0.01"
                  value={entryForm.amount}
                  onChange={(e) => setEntryForm((prev) => ({ ...prev, amount: e.target.value }))}
                  className="form-input tabular-nums"
                  placeholder="0.00"
                />
              )}
            </FormField>
          </div>
          <div>
            <FormField label={t('payroll.process.quantity')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  inputMode="decimal"
                  min="0"
                  step="0.01"
                  value={entryForm.quantity}
                  onChange={(e) => setEntryForm((prev) => ({ ...prev, quantity: e.target.value }))}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>
          <div>
            <FormField label={t('payroll.process.rateRm')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  inputMode="decimal"
                  min="0"
                  step="0.01"
                  value={entryForm.rate}
                  onChange={(e) => setEntryForm((prev) => ({ ...prev, rate: e.target.value }))}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>
          <label
            htmlFor={taxableCheckboxId}
            className="min-h-11 sm:min-h-9 flex items-center gap-2.5 pt-1 xl:pt-6 text-sm font-medium text-[var(--foreground)] cursor-pointer"
          >
            <input
              id={taxableCheckboxId}
              type="checkbox"
              checked={entryForm.is_taxable}
              onChange={(e) => setEntryForm((prev) => ({ ...prev, is_taxable: e.target.checked }))}
              className="h-4 w-4 rounded border-[var(--border-strong)] accent-[var(--accent-1)] focus:ring-[var(--ring)]"
            />
            {t('payroll.process.taxable')}
          </label>
          {entryError && (
            <div
              className="md:col-span-2 xl:col-span-6 rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-4 py-3 text-sm text-red-700 dark:text-red-300"
              role="alert"
            >
              {entryError}
            </div>
          )}
          <div className="md:col-span-2 xl:col-span-6 flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
            {editingEntry && (
              <button
                type="button"
                onClick={onResetEntryForm}
                disabled={adjustmentsLocked || savePending}
                className="btn-secondary w-full sm:w-auto"
              >
                <X className="w-4 h-4" aria-hidden="true" />
                {t('payroll.process.cancelEdit')}
              </button>
            )}
            <button
              type="button"
              onClick={onSaveEntry}
              disabled={adjustmentsLocked || savePending}
              className="btn-secondary w-full sm:w-auto"
            >
              {savePending ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Plus className="w-4 h-4" aria-hidden="true" />
              )}
              {savePending ? t('common.saving') : editingEntry ? t('common.update') : t('common.add')}
            </button>
          </div>
        </fieldset>

        {entriesError && (
          <div
            role="alert"
            className="mx-6 mb-4 rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-4 py-3 text-sm text-red-700 dark:text-red-300 flex items-center justify-between gap-2"
          >
            <span>{entriesErrorMessage}</span>
            <button type="button" onClick={() => void onRefetchEntries()} className="btn-secondary shrink-0">
              {t('common.retry')}
            </button>
          </div>
        )}

        {entries.length === 0 ? (
          <EmptyState
            compact
            icon={CalendarClock}
            title={t('payroll.process.noAdjustments', { period: formatPeriod(year, month) })}
          />
        ) : (
          <>
            <div className="md:hidden divide-y divide-[var(--border)]">
              {entries.map((entry) => {
                const isAutoManaged = Boolean(
                  entry.overtime_application_id ||
                    entry.leave_request_id ||
                    entry.item_type === 'overtime' ||
                    entry.item_type === 'claim_reimbursement',
                );
                const isDeletingThis = deletingEntryId === entry.id && deletePending;
                return (
                  <div key={entry.id} className="p-4 space-y-2.5">
                    <div className="flex items-start justify-between gap-3">
                      <div className="min-w-0">
                        <div className="font-medium text-sm text-[var(--foreground)] truncate">
                          {entry.employee_name}
                        </div>
                        <div className="text-xs text-[var(--muted-foreground)] tabular-nums">{entry.employee_number}</div>
                      </div>
                      <span className="text-sm font-semibold tabular-nums whitespace-nowrap text-[var(--foreground)] shrink-0">
                        {formatMYR(entry.amount)}
                      </span>
                    </div>
                    <p className="text-sm text-[var(--muted-foreground)] break-words">{entry.description}</p>
                    <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                      <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--muted-foreground)]">
                        <span className={`badge ${entry.category === 'earning' ? 'badge-approved' : 'badge-rejected'}`}>
                          {getEntryKindLabel(entry, t)}
                        </span>
                        {entry.pay_component_code && (
                          <span className="rounded bg-[var(--surface-subtle)] border border-[var(--border)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--foreground)]">
                            {entry.pay_component_code}
                          </span>
                        )}
                        <span>{formatEntryItemType(entry.item_type, t)}</span>
                        <span>· {t('payroll.process.taxable')}: {entry.is_taxable ? t('common.yes') : t('common.no')}</span>
                      </div>
                      {isAutoManaged ? (
                        <span className="text-xs text-[var(--muted-foreground)] shrink-0">
                          {t('payroll.process.approvalManaged')}
                        </span>
                      ) : (
                        <div className="flex items-center gap-1 shrink-0">
                          <button
                            type="button"
                            onClick={() => onStartEditEntry(entry)}
                            disabled={adjustmentsLocked}
                            className="btn-ghost min-w-11 !p-0 text-[var(--muted-foreground)]"
                            aria-label={`${t('common.edit')} \u2014 ${entry.employee_name}`}
                            title={t('common.edit')}
                          >
                            <Pencil className="w-4 h-4" aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            onClick={async () => {
                              if (adjustmentsLocked) return;
                              const ok = await confirmDialog({
                                description: t('payroll.process.deleteEntryConfirm'),
                                variant: 'danger',
                              });
                              if (ok) onDeleteEntry(entry.id);
                            }}
                            disabled={adjustmentsLocked || isDeletingThis}
                            className="btn-ghost min-w-11 !p-0 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                            aria-label={t('common.deleteName', { name: entry.description })}
                            title={t('common.delete')}
                          >
                            {isDeletingThis ? (
                              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                            ) : (
                              <Trash2 className="w-4 h-4" aria-hidden="true" />
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>

            <div className="hidden md:block overflow-x-auto">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>{t('employees.columns.employee')}</th>
                    <th>{t('payroll.process.colType')}</th>
                    <th>{t('payroll.process.description')}</th>
                    <th className="!text-right">{t('common.amount')}</th>
                    <th className="!text-center">{t('payroll.process.taxable')}</th>
                    <th className="!text-center">{t('common.actions')}</th>
                  </tr>
                </thead>
                <tbody>
                  {entries.map((entry) => {
                    const isAutoManaged = Boolean(
                      entry.overtime_application_id ||
                        entry.leave_request_id ||
                        entry.item_type === 'overtime' ||
                        entry.item_type === 'claim_reimbursement',
                    );
                    const isDeletingThis = deletingEntryId === entry.id && deletePending;
                    return (
                      <tr key={entry.id}>
                        <td>
                          <div className="font-medium text-[var(--foreground)]">{entry.employee_name}</div>
                          <div className="text-xs text-[var(--muted-foreground)] tabular-nums">{entry.employee_number}</div>
                        </td>
                        <td>
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className={`badge ${entry.category === 'earning' ? 'badge-approved' : 'badge-rejected'}`}>
                              {getEntryKindLabel(entry, t)}
                            </span>
                            {entry.pay_component_code && (
                              <span className="rounded bg-[var(--surface-subtle)] border border-[var(--border)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--foreground)]">
                                {entry.pay_component_code}
                              </span>
                            )}
                          </div>
                          <div className="mt-1 text-xs text-[var(--muted-foreground)]">
                            {formatEntryItemType(entry.item_type, t)}
                          </div>
                        </td>
                        <td className="text-[var(--foreground)]">{entry.description}</td>
                        <td className="text-right font-semibold tabular-nums whitespace-nowrap text-[var(--foreground)]">
                          {formatMYR(entry.amount)}
                        </td>
                        <td className="text-center text-[var(--muted-foreground)]">
                          {entry.is_taxable ? t('common.yes') : t('common.no')}
                        </td>
                        <td className="text-center">
                          {isAutoManaged ? (
                            <span className="text-xs text-[var(--muted-foreground)]">
                              {t('payroll.process.approvalManaged')}
                            </span>
                          ) : (
                            <div className="flex items-center justify-center gap-1">
                              <button
                                type="button"
                                onClick={() => onStartEditEntry(entry)}
                                disabled={adjustmentsLocked}
                                className="btn-ghost min-w-11 sm:min-w-8 !p-0 text-[var(--muted-foreground)]"
                                aria-label={`${t('common.edit')} \u2014 ${entry.employee_name}`}
                                title={t('common.edit')}
                              >
                                <Pencil className="w-4 h-4" aria-hidden="true" />
                              </button>
                              <button
                                type="button"
                                onClick={async () => {
                                  if (adjustmentsLocked) return;
                                  const ok = await confirmDialog({
                                    description: t('payroll.process.deleteEntryConfirm'),
                                    variant: 'danger',
                                  });
                                  if (ok) onDeleteEntry(entry.id);
                                }}
                                disabled={adjustmentsLocked || isDeletingThis}
                                className="btn-ghost min-w-11 sm:min-w-8 !p-0 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                                aria-label={t('common.deleteName', { name: entry.description })}
                                title={t('common.delete')}
                              >
                                {isDeletingThis ? (
                                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                                ) : (
                                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                                )}
                              </button>
                            </div>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </>
        )}
        </>
        )}
      </div>
  );
}
