import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertTriangle } from 'lucide-react';
import { FormField } from '@/components/ui/FormField';
import { localizeCodeLabel, useCodeItems } from '@/hooks/useCodeItems';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { type EmployeeFormState, parseOptionalMoneyToSen } from './employeeFormConfig';

export function EmployeeStatutorySections({
  mode,
  employeeId,
  form,
  updateField,
  payrollGroups,
  initialManagerLabel,
  canViewPayroll,
  salaryDisplay,
  handleSalaryChange,
  hourlyRateDisplay,
  handleHourlyRateChange,
  dailyRateDisplay,
  handleDailyRateChange,
  zakatDisplay,
  setZakatDisplay,
  handleZakatChange,
  ptptnDisplay,
  handlePtptnChange,
  tabungHajiDisplay,
  handleTabungHajiChange,
  bikDisplay,
  handleBikChange,
  volaDisplay,
  handleVolaChange,
  sectionClass,
  sectionTitleClass,
  employmentSectionId,
  statutorySectionId,
}: {
  mode: 'create' | 'edit';
  employeeId?: string;
  form: EmployeeFormState;
  updateField: <K extends keyof EmployeeFormState>(field: K, value: EmployeeFormState[K]) => void;
  payrollGroups?: { id: string; name: string }[];
  initialManagerLabel?: string;
  canViewPayroll?: boolean;
  salaryDisplay: string;
  handleSalaryChange: (value: string) => void;
  hourlyRateDisplay?: string;
  handleHourlyRateChange?: (value: string) => void;
  dailyRateDisplay?: string;
  handleDailyRateChange?: (value: string) => void;
  zakatDisplay: string;
  setZakatDisplay: (value: string) => void;
  handleZakatChange: (value: string) => void;
  ptptnDisplay: string;
  handlePtptnChange: (value: string) => void;
  tabungHajiDisplay?: string;
  handleTabungHajiChange?: (value: string) => void;
  bikDisplay?: string;
  handleBikChange?: (value: string) => void;
  volaDisplay?: string;
  handleVolaChange?: (value: string) => void;
  sectionClass: string;
  sectionTitleClass: string;
  employmentSectionId?: string;
  statutorySectionId?: string;
}) {
  const { t, i18n } = useTranslation();
  const deptListId = useId();
  const desigListId = useId();
  const costCentreListId = useId();
  const branchListId = useId();
  const resignListId = useId();
  const { getGroup } = useCodeItems([
    'MY_BANK',
    'DEPARTMENT',
    'DESIGNATION',
    'COST_CENTRE',
    'BRANCH',
    'RESIGNATION_REASON',
  ]);
  const bankItems = getGroup('MY_BANK');
  const hasCustomBank =
    Boolean(form.bank_name) && !bankItems.some((b) => b.label === form.bank_name);

  return (
    <>
        {/* Employment Details */}
        <section id={employmentSectionId} className={sectionClass}>
          <h3 className={sectionTitleClass}>{t('employees.form.employmentDetails')}</h3>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
            <FormField label={t('employees.fields.department')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={deptListId}
                    value={form.department || ''}
                    onChange={(e) => updateField('department', e.target.value || undefined)}
                    className="form-input"
                  />
                  <datalist id={deptListId}>
                    {getGroup('DEPARTMENT').map((item) => (
                      <option key={item.id} value={item.label} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            <FormField label={t('employees.fields.designation')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={desigListId}
                    value={form.designation || ''}
                    onChange={(e) => updateField('designation', e.target.value || undefined)}
                    className="form-input"
                  />
                  <datalist id={desigListId}>
                    {getGroup('DESIGNATION').map((item) => (
                      <option key={item.id} value={item.label} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            <FormField label={t('employees.fields.employmentType')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.employment_type || 'permanent'}
                  onChange={(e) => updateField('employment_type', e.target.value)}
                  className="form-input"
                >
                  <option value="permanent">{t('enums.employmentType.permanent')}</option>
                  <option value="contract">{t('enums.employmentType.contract')}</option>
                  <option value="part_time">{t('enums.employmentType.part_time')}</option>
                  <option value="intern">{t('enums.employmentType.intern')}</option>
                  <option value="daily_rated">{t('enums.employmentType.daily_rated')}</option>
                  <option value="hourly_rated">{t('enums.employmentType.hourly_rated')}</option>
                </select>
              )}
            </FormField>
            <FormField
              label={t('employees.fields.dateJoined')}
              required={mode === 'create'}
              hint={mode === 'edit' ? t('employees.form.editReadOnlyHint') : undefined}
            >
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.date_joined}
                  onChange={(e) => updateField('date_joined', e.target.value)}
                  disabled={mode === 'edit'}
                  className="form-input min-w-0 max-w-full tabular-nums disabled:opacity-60 disabled:cursor-not-allowed"
                  required={mode === 'create'}
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.probationStart')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.probation_start || ''}
                  min={form.date_joined}
                  onChange={(e) => updateField('probation_start', e.target.value || undefined)}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.probationEnd')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.probation_end || ''}
                  min={form.probation_start || form.date_joined}
                  onChange={(e) => updateField('probation_end', e.target.value || undefined)}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              )}
            </FormField>
            {mode === 'edit' && (
              <FormField label={t('employees.fields.confirmationDate')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="date"
                    value={form.confirmation_date || ''}
                    min={form.date_joined}
                    onChange={(e) => updateField('confirmation_date', e.target.value || undefined)}
                    className="form-input min-w-0 max-w-full tabular-nums"
                  />
                )}
              </FormField>
            )}
            {canViewPayroll && (
              <>
                <FormField label={t('employees.form.basicSalaryRm')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="0.01"
                      value={salaryDisplay}
                      onChange={(e) => handleSalaryChange(e.target.value)}
                      className="form-input tabular-nums"
                      required
                      placeholder={t('employees.form.salaryPlaceholder')}
                    />
                  )}
                </FormField>
                {mode === 'edit' && (
                  <>
                    <FormField label={t('employees.form.salaryEffectiveDate')}>
                      {(aria) => (
                        <input
                          {...aria}
                          type="date"
                          value={form.salary_effective_date || ''}
                          onChange={(e) =>
                            updateField('salary_effective_date', e.target.value || undefined)
                          }
                          className="form-input min-w-0 max-w-full tabular-nums"
                        />
                      )}
                    </FormField>
                    <FormField label={t('employees.form.salaryChangeReason')}>
                      {(aria) => (
                        <input
                          {...aria}
                          type="text"
                          maxLength={255}
                          value={form.salary_change_reason || ''}
                          onChange={(e) =>
                            updateField('salary_change_reason', e.target.value || undefined)
                          }
                          placeholder={t('employees.form.salaryChangeReasonPlaceholder')}
                          className="form-input"
                        />
                      )}
                    </FormField>
                  </>
                )}
                <FormField label={t('employees.form.payrollGroup')}>
                  {(aria) => (
                    <select
                      {...aria}
                      value={form.payroll_group_id || ''}
                      onChange={(e) => updateField('payroll_group_id', e.target.value || undefined)}
                      className="form-input"
                    >
                      <option value="">{t('common.select')}</option>
                      {payrollGroups?.map((g) => (
                        <option key={g.id} value={g.id}>
                          {g.name}
                        </option>
                      ))}
                    </select>
                  )}
                </FormField>
                <FormField label={t('employees.fields.hourlyRate')}>
                  {(aria) => (
                    <input
                      {...aria}
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="0.01"
                      value={hourlyRateDisplay ?? (form.hourly_rate ? (form.hourly_rate / 100).toFixed(2) : '')}
                      onChange={(e) =>
                        handleHourlyRateChange
                          ? handleHourlyRateChange(e.target.value)
                          : updateField('hourly_rate', parseOptionalMoneyToSen(e.target.value, mode === 'edit'))
                      }
                      placeholder="0.00"
                      className="form-input tabular-nums"
                    />
                  )}
                </FormField>
                <FormField label={t('employees.fields.dailyRate')}>
                  {(aria) => (
                    <input
                      {...aria}
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="0.01"
                      value={dailyRateDisplay ?? (form.daily_rate ? (form.daily_rate / 100).toFixed(2) : '')}
                      onChange={(e) =>
                        handleDailyRateChange
                          ? handleDailyRateChange(e.target.value)
                          : updateField('daily_rate', parseOptionalMoneyToSen(e.target.value, mode === 'edit'))
                      }
                      placeholder="0.00"
                      className="form-input tabular-nums"
                    />
                  )}
                </FormField>
                <FormField label={t('employees.fields.salaryGroup')}>
                  {(aria) => (
                    <input
                      {...aria}
                      type="text"
                      maxLength={50}
                      value={form.salary_group || ''}
                      onChange={(e) => updateField('salary_group', e.target.value || undefined)}
                      placeholder="standard"
                      className="form-input"
                    />
                  )}
                </FormField>
              </>
            )}
            <FormField label={t('employees.fields.costCentre')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={costCentreListId}
                    value={form.cost_centre || ''}
                    onChange={(e) => updateField('cost_centre', e.target.value || undefined)}
                    className="form-input"
                  />
                  <datalist id={costCentreListId}>
                    {getGroup('COST_CENTRE').map((item) => (
                      <option key={item.id} value={item.label} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            <FormField label={t('employees.fields.branch')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={branchListId}
                    value={form.branch || ''}
                    onChange={(e) => updateField('branch', e.target.value || undefined)}
                    className="form-input"
                  />
                  <datalist id={branchListId}>
                    {getGroup('BRANCH').map((item) => (
                      <option key={item.id} value={item.label} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            <FormField label={t('employees.fields.reportingManager')}>
              {(aria) => (
                <EmployeePicker
                  id={aria.id}
                  value={form.manager_id || ''}
                  initialLabel={initialManagerLabel}
                  excludeIds={employeeId ? [employeeId] : undefined}
                  placeholder={t('employees.form.noReportingManager')}
                  onChange={(id) => updateField('manager_id', id || undefined)}
                />
              )}
            </FormField>
            {mode === 'edit' && (
              <>
                <div>
                  <FormField label={t('common.status')}>
                    {(aria) => (
                      <select
                        {...aria}
                        value={form.is_active ? 'active' : 'inactive'}
                        onChange={(e) => updateField('is_active', e.target.value === 'active')}
                        className="form-input"
                      >
                        <option value="active">{t('common.active')}</option>
                        <option value="inactive">{t('common.inactive')}</option>
                      </select>
                    )}
                  </FormField>
                  {/*
                    Warn, do not block: an HR admin must still be able to represent
                    a never-started hire. The backend is what refuses the payroll
                    run, because it cannot tell whether a final payslip is owed.
                  */}
                  {!form.is_active && !form.date_resigned && (
                    <p className="mt-1.5 text-xs text-amber-700 dark:text-amber-300 flex items-start gap-1.5">
                      <AlertTriangle className="w-3.5 h-3.5 mt-px shrink-0" aria-hidden="true" />
                      <span>{t('employees.form.inactiveNoResignWarning')}</span>
                    </p>
                  )}
                </div>
                <FormField
                  label={t('employees.fields.dateResigned')}
                  hint={t('employees.form.dateResignedHint')}
                >
                  {(aria) => (
                    <input
                      {...aria}
                      type="date"
                      value={form.date_resigned || ''}
                      min={form.date_joined}
                      onChange={(e) => updateField('date_resigned', e.target.value || undefined)}
                      className="form-input min-w-0 max-w-full tabular-nums"
                    />
                  )}
                </FormField>
                {(Boolean(form.date_resigned) || Boolean(form.resignation_reason)) && (
                  <FormField label={t('employees.fields.resignationReason')}>
                    {(aria) => (
                      <>
                        <input
                          {...aria}
                          type="text"
                          list={resignListId}
                          value={form.resignation_reason || ''}
                          onChange={(e) => updateField('resignation_reason', e.target.value || undefined)}
                          className="form-input"
                        />
                        <datalist id={resignListId}>
                          {getGroup('RESIGNATION_REASON').map((item) => (
                            <option key={item.id} value={item.label} />
                          ))}
                        </datalist>
                      </>
                    )}
                  </FormField>
                )}
              </>
            )}
          </div>
        </section>

        {/* Banking Details — gated like Statutory & Tax: the API classifies both
            bank fields as payroll-sensitive, so offering the editor to a role
            that cannot save them only produces a 403 on the whole request. */}
        {canViewPayroll && (
          <section className={sectionClass}>
            <h3 className={sectionTitleClass}>{t('employees.form.bankingDetails')}</h3>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
              <FormField label={t('employees.form.bankName')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.bank_name || ''}
                    onChange={(e) => updateField('bank_name', e.target.value || undefined)}
                    className="form-input"
                  >
                    <option value="">{t('employees.form.selectBank')}</option>
                    {hasCustomBank && form.bank_name && (
                      <option value={form.bank_name}>{form.bank_name}</option>
                    )}
                    {bankItems.map((b) => (
                      <option key={b.id} value={b.label}>
                        {localizeCodeLabel(b, i18n.language)}
                      </option>
                    ))}
                  </select>
                )}
              </FormField>
              <FormField label={t('employees.form.accountNumber')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    inputMode="numeric"
                    value={form.bank_account_number || ''}
                    onChange={(e) => updateField('bank_account_number', e.target.value || undefined)}
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.bankAccountType')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.bank_account_type || ''}
                    onChange={(e) => updateField('bank_account_type', e.target.value || undefined)}
                    className="form-input"
                  >
                    <option value="">{t('common.select')}</option>
                    <option value="savings">{t('enums.bankAccountType.savings')}</option>
                    <option value="current">{t('enums.bankAccountType.current')}</option>
                  </select>
                )}
              </FormField>
            </div>
          </section>
        )}

        {canViewPayroll && (
          <section id={statutorySectionId} className={sectionClass}>
            <h3 className={sectionTitleClass}>{t('employees.form.statutoryTax')}</h3>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
              <FormField label={t('employees.fields.tin')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.tax_identification_number || ''}
                    onChange={(e) => updateField('tax_identification_number', e.target.value || undefined)}
                    className="form-input"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.epfNumber')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    inputMode="numeric"
                    value={form.epf_number || ''}
                    onChange={(e) => updateField('epf_number', e.target.value || undefined)}
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.socsoNumber')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    inputMode="numeric"
                    value={form.socso_number || ''}
                    onChange={(e) => updateField('socso_number', e.target.value || undefined)}
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.eisNumber')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.eis_number || ''}
                    onChange={(e) => updateField('eis_number', e.target.value || undefined)}
                    className="form-input"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.epfCategory')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.epf_category ?? ''}
                    onChange={(e) => updateField('epf_category', e.target.value || undefined)}
                    className="form-input"
                  >
                    <option value="">{t('enums.epfCategory.auto')}</option>
                    <option value="A">{t('enums.epfCategory.A')}</option>
                    <option value="B">{t('enums.epfCategory.B')}</option>
                    <option value="C">{t('enums.epfCategory.C')}</option>
                    <option value="D">{t('enums.epfCategory.D')}</option>
                    <option value="E">{t('enums.epfCategory.E')}</option>
                    <option value="F">{t('enums.epfCategory.F')}</option>
                  </select>
                )}
              </FormField>
              <FormField label={t('employees.fields.residency')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.residency_status || 'citizen'}
                    onChange={(e) => {
                      const next = e.target.value;
                      updateField('residency_status', next);
                      if (next === 'foreigner') {
                        updateField('lindung_24h_opted_out', false);
                      }
                    }}
                    className="form-input"
                  >
                    <option value="citizen">{t('enums.residency.citizen')}</option>
                    <option value="permanent_resident">{t('enums.residency.permanent_resident')}</option>
                    <option value="foreigner">{t('enums.residency.foreigner')}</option>
                  </select>
                )}
              </FormField>
              <FormField label={t('employees.fields.workingSpouse')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.working_spouse ? 'yes' : 'no'}
                    onChange={(e) => updateField('working_spouse', e.target.value === 'yes')}
                    className="form-input"
                  >
                    <option value="no">{t('common.no')}</option>
                    <option value="yes">{t('common.yes')}</option>
                  </select>
                )}
              </FormField>
              <FormField label={t('employees.form.numChildren')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="numeric"
                    min="0"
                    value={form.num_children ?? 0}
                    onChange={(e) => updateField('num_children', Math.max(0, parseInt(e.target.value, 10) || 0))}
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.form.numChildren18PlusEdu')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="numeric"
                    min="0"
                    value={form.num_children_18_plus_edu ?? 0}
                    onChange={(e) =>
                      updateField('num_children_18_plus_edu', Math.max(0, parseInt(e.target.value, 10) || 0))
                    }
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.form.numDisabledChildren')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="numeric"
                    min="0"
                    value={form.num_disabled_children ?? 0}
                    onChange={(e) =>
                      updateField('num_disabled_children', Math.max(0, parseInt(e.target.value, 10) || 0))
                    }
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.form.taxResidency')}>
                {(aria) => (
                  <select
                    {...aria}
                    value={form.is_tax_resident === false ? 'non_resident' : 'resident'}
                    onChange={(e) => updateField('is_tax_resident', e.target.value === 'resident')}
                    className="form-input"
                  >
                    <option value="resident">{t('employees.form.taxResident')}</option>
                    <option value="non_resident">{t('employees.form.taxNonResident')}</option>
                  </select>
                )}
              </FormField>
              <div className="md:col-span-2 grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
                <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(form.socso_prior_contributor)}
                    onChange={(e) => updateField('socso_prior_contributor', e.target.checked)}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.form.socsoPriorContributor')}
                  </span>
                </label>
                <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(form.eis_prior_contributor)}
                    onChange={(e) => updateField('eis_prior_contributor', e.target.checked)}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.form.eisPriorContributor')}
                  </span>
                </label>
                <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(form.is_disabled)}
                    onChange={(e) => updateField('is_disabled', e.target.checked)}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.form.isDisabled')}
                  </span>
                </label>
                <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(form.spouse_disabled)}
                    onChange={(e) => updateField('spouse_disabled', e.target.checked)}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.form.spouseDisabled')}
                  </span>
                </label>
              </div>
              <FormField label={t('employees.form.bikMonthly')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="decimal"
                    min="0"
                    step="0.01"
                    value={bikDisplay ?? (form.bik_monthly_sen ? (form.bik_monthly_sen / 100).toFixed(2) : '')}
                    onChange={(e) =>
                      handleBikChange
                        ? handleBikChange(e.target.value)
                        : updateField('bik_monthly_sen', parseOptionalMoneyToSen(e.target.value, mode === 'edit'))
                    }
                    placeholder="0.00"
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.form.volaMonthly')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="decimal"
                    min="0"
                    step="0.01"
                    value={volaDisplay ?? (form.vola_monthly_sen ? (form.vola_monthly_sen / 100).toFixed(2) : '')}
                    onChange={(e) =>
                      handleVolaChange
                        ? handleVolaChange(e.target.value)
                        : updateField('vola_monthly_sen', parseOptionalMoneyToSen(e.target.value, mode === 'edit'))
                    }
                    placeholder="0.00"
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <div className="md:col-span-2 flex flex-col gap-1.5 pt-1">
                <label
                  className={`min-h-11 sm:min-h-0 flex items-center gap-2.5 ${
                    form.residency_status === 'foreigner' ? 'cursor-not-allowed opacity-70' : 'cursor-pointer'
                  }`}
                >
                  <input
                    type="checkbox"
                    disabled={form.residency_status === 'foreigner'}
                    checked={form.residency_status !== 'foreigner' && Boolean(form.lindung_24h_opted_out)}
                    onChange={(e) => updateField('lindung_24h_opted_out', e.target.checked)}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.form.lindungOptOut')}
                  </span>
                </label>
                {form.residency_status === 'foreigner' && (
                  <p className="text-xs text-amber-700 dark:text-amber-300">
                    {t('employees.form.lindungForeignerHint')}
                  </p>
                )}
              </div>
              <div className="md:col-span-2 flex flex-wrap items-center gap-6 pt-2">
                <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={form.is_muslim || false}
                    onChange={(e) => {
                      updateField('is_muslim', e.target.checked);
                      if (!e.target.checked) {
                        updateField('zakat_eligible', false);
                        updateField('zakat_monthly_amount', mode === 'edit' ? 0 : undefined);
                        setZakatDisplay('');
                      }
                    }}
                    className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                  />
                  <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                    {t('employees.fields.muslim')}
                  </span>
                </label>
                {form.is_muslim && (
                  <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={form.zakat_eligible || false}
                      onChange={(e) => {
                        updateField('zakat_eligible', e.target.checked);
                        if (!e.target.checked) {
                          updateField('zakat_monthly_amount', mode === 'edit' ? 0 : undefined);
                          setZakatDisplay('');
                        }
                      }}
                      className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
                    />
                    <span className="text-sm font-medium text-gray-700 dark:text-slate-200">
                      {t('employees.form.zakatEligible')}
                    </span>
                  </label>
                )}
              </div>
              {form.is_muslim && form.zakat_eligible && (
                <FormField label={t('employees.fields.zakatMonthly')}>
                  {(aria) => (
                    <input
                      {...aria}
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="0.01"
                      value={zakatDisplay}
                      onChange={(e) => handleZakatChange(e.target.value)}
                      placeholder="0.00"
                      className="form-input tabular-nums"
                    />
                  )}
                </FormField>
              )}
              <FormField label={t('employees.fields.ptptnMonthly')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="decimal"
                    min="0"
                    step="0.01"
                    value={ptptnDisplay}
                    onChange={(e) => handlePtptnChange(e.target.value)}
                    placeholder="0.00"
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
              <FormField label={t('employees.fields.tabungHajiMonthly')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    inputMode="decimal"
                    min="0"
                    step="0.01"
                    value={tabungHajiDisplay ?? (form.tabung_haji_amount ? (form.tabung_haji_amount / 100).toFixed(2) : '')}
                    onChange={(e) =>
                      handleTabungHajiChange
                        ? handleTabungHajiChange(e.target.value)
                        : updateField('tabung_haji_amount', parseOptionalMoneyToSen(e.target.value, mode === 'edit'))
                    }
                    placeholder="0.00"
                    className="form-input tabular-nums"
                  />
                )}
              </FormField>
            </div>
          </section>
        )}
    </>
  );
}
