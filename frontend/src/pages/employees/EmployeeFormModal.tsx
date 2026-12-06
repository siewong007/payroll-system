import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Loader2 } from 'lucide-react';
import { createEmployee, getEmployee, updateEmployee, type EmployeeAccountInfo } from '@/api/employees';
import { getPayrollGroups } from '@/api/payroll';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { UnsavedChangesBar } from '@/components/ui/UnsavedChangesBar';
import { formatEmployeeLabel, stripPayrollFields } from '@/lib/employeeFields';
import { usePermissions } from '@/hooks/usePermissions';
import { useCodeItems } from '@/hooks/useCodeItems';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import { getErrorMessage, parseRmToSen, todayLocalDate } from '@/lib/utils';
import type { CreateEmployeeRequest, Employee, UpdateEmployeeRequest } from '@/types';
import { type EmployeeFormState, employeeToForm, parseOptionalMoneyToSen } from './employeeFormConfig';
import { EmployeeAccountDialog } from './EmployeeAccountDialog';
import { EmployeeStatutorySections } from './EmployeeStatutorySections';

export function EmployeeFormModal({
  mode,
  employeeId,
  onClose,
}: {
  mode: 'create' | 'edit';
  employeeId?: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { can } = usePermissions();
  const canViewPayroll = can('view_payroll');
  const queryClient = useQueryClient();

  const {
    data: existingEmployee,
    isLoading: loadingEmployee,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['employee', employeeId],
    queryFn: () => getEmployee(employeeId!),
    enabled: mode === 'edit' && !!employeeId,
  });

  const { data: payrollGroups } = useQuery({
    queryKey: ['payrollGroups'],
    queryFn: getPayrollGroups,
    enabled: canViewPayroll,
  });

  const { data: existingManager } = useQuery({
    queryKey: ['employee', existingEmployee?.manager_id],
    queryFn: () => getEmployee(existingEmployee!.manager_id!),
    enabled: Boolean(existingEmployee?.manager_id),
  });
  const initialManagerLabel = existingManager
    ? formatEmployeeLabel(existingManager.full_name, existingManager.employee_number)
    : undefined;

  const title = mode === 'create' ? t('employees.createTitle') : t('employees.editTitle');

  if (mode === 'edit' && (loadingEmployee || isError || !existingEmployee)) {
    return (
      <Modal open onClose={onClose} title={title} maxWidth="max-w-3xl">
        {loadingEmployee ? (
          <div
            role="status"
            aria-busy="true"
            aria-label={t('common.loading')}
            className="space-y-4 py-2"
          >
            <Skeleton className="h-24 w-full rounded-xl" />
            <Skeleton className="h-32 w-full rounded-xl" />
            <Skeleton className="h-24 w-full rounded-xl" />
          </div>
        ) : isError ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('employees.loadFailed')}
            description={getErrorMessage(error, t('employees.loadFailed'))}
            action={
              <button type="button" onClick={() => refetch()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        ) : (
          <EmptyState compact icon={AlertTriangle} title={t('employees.notFound')} />
        )}
      </Modal>
    );
  }

  return (
    <EmployeeFormContent
      mode={mode}
      employeeId={employeeId}
      initialData={existingEmployee}
      payrollGroups={payrollGroups}
      initialManagerLabel={initialManagerLabel}
      onClose={onClose}
      queryClient={queryClient}
      canViewPayroll={canViewPayroll}
    />
  );
}

export function EmployeeFormContent({
  mode,
  variant = 'modal',
  employeeId,
  initialData,
  payrollGroups,
  initialManagerLabel,
  onClose,
  queryClient,
  canViewPayroll,
}: {
  mode: 'create' | 'edit';
  variant?: 'modal' | 'page';
  employeeId?: string;
  initialData?: Employee;
  payrollGroups?: { id: string; name: string }[];
  initialManagerLabel?: string;
  onClose: () => void;
  queryClient: ReturnType<typeof useQueryClient>;
  canViewPayroll?: boolean;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const formId = useId();
  const stateListId = useId();
  const { getGroup } = useCodeItems(['MY_STATE']);
  const errorRef = useRef<HTMLDivElement>(null);
  const [defaultJoinedDate] = useState(() => todayLocalDate());

  const initialState = useMemo(() => {
    if (initialData) return employeeToForm(initialData);
    return {
      form: {
        employee_number: '',
        full_name: '',
        date_joined: defaultJoinedDate,
        basic_salary: 0,
      } satisfies EmployeeFormState,
      salaryDisplay: '',
      hourlyRateDisplay: '',
      dailyRateDisplay: '',
      zakatDisplay: '',
      ptptnDisplay: '',
      tabungHajiDisplay: '',
      bikDisplay: '',
      volaDisplay: '',
    };
  }, [initialData, defaultJoinedDate]);

  const [form, setForm] = useState<EmployeeFormState>(initialState.form);
  const [salaryDisplay, setSalaryDisplay] = useState(initialState.salaryDisplay);
  const [hourlyRateDisplay, setHourlyRateDisplay] = useState(initialState.hourlyRateDisplay);
  const [dailyRateDisplay, setDailyRateDisplay] = useState(initialState.dailyRateDisplay);
  const [zakatDisplay, setZakatDisplay] = useState(initialState.zakatDisplay);
  const [ptptnDisplay, setPtptnDisplay] = useState(initialState.ptptnDisplay);
  const [tabungHajiDisplay, setTabungHajiDisplay] = useState(initialState.tabungHajiDisplay);
  const [bikDisplay, setBikDisplay] = useState(initialState.bikDisplay);
  const [volaDisplay, setVolaDisplay] = useState(initialState.volaDisplay);
  const [accountDialog, setAccountDialog] = useState<EmployeeAccountInfo | null>(null);

  const createMutation = useMutation({
    mutationFn: (req: CreateEmployeeRequest) => createEmployee(req),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['employees'] });
      queryClient.invalidateQueries({ queryKey: ['employees-picker'] });
      if (data.account) {
        setAccountDialog(data.account);
      } else {
        toast.success(t('employees.createSuccess'));
        onClose();
      }
    },
    onError: (err: unknown) => {
      if (variant === 'page') {
        toast.error(getErrorMessage(err, t('employees.createFailed')));
      }
    },
  });

  const updateMutation = useMutation({
    mutationFn: (req: UpdateEmployeeRequest) => updateEmployee(employeeId!, req),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['employees'] });
      queryClient.invalidateQueries({ queryKey: ['employees-picker'] });
      queryClient.invalidateQueries({ queryKey: ['employee', employeeId] });
      queryClient.invalidateQueries({ queryKey: ['salaryHistory', employeeId] });
      toast.success(t('employees.editSuccess'));
      onClose();
    },
  });

  const mutation = mode === 'create' ? createMutation : updateMutation;

  const isDirty =
    accountDialog === null &&
    !mutation.isSuccess &&
    (JSON.stringify(form) !== JSON.stringify(initialState.form) ||
      salaryDisplay !== initialState.salaryDisplay ||
      hourlyRateDisplay !== initialState.hourlyRateDisplay ||
      dailyRateDisplay !== initialState.dailyRateDisplay ||
      zakatDisplay !== initialState.zakatDisplay ||
      ptptnDisplay !== initialState.ptptnDisplay ||
      tabungHajiDisplay !== initialState.tabungHajiDisplay ||
      bikDisplay !== initialState.bikDisplay ||
      volaDisplay !== initialState.volaDisplay);

  useUnsavedChanges(isDirty);

  useEffect(() => {
    if (mutation.isError) {
      errorRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
  }, [mutation.isError]);

  const handleRequestClose = async () => {
    if (mutation.isPending) return;
    if (isDirty) {
      const ok = await confirm({
        title: t('common.discard'),
        description: t('employees.form.discardChangesConfirm'),
        confirmLabel: t('common.discard'),
        variant: 'warning',
      });
      if (!ok) return;
    }
    onClose();
  };

  const updateField = <K extends keyof EmployeeFormState>(field: K, value: EmployeeFormState[K]) => {
    setForm((prev) => ({ ...prev, [field]: value }));
  };

  const handleSalaryChange = (value: string) => {
    setSalaryDisplay(value);
    updateField('basic_salary', parseRmToSen(value) ?? 0);
  };

  const handleZakatChange = (value: string) => {
    setZakatDisplay(value);
    updateField('zakat_monthly_amount', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handlePtptnChange = (value: string) => {
    setPtptnDisplay(value);
    updateField('ptptn_monthly_amount', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleHourlyRateChange = (value: string) => {
    setHourlyRateDisplay(value);
    updateField('hourly_rate', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleDailyRateChange = (value: string) => {
    setDailyRateDisplay(value);
    updateField('daily_rate', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleTabungHajiChange = (value: string) => {
    setTabungHajiDisplay(value);
    updateField('tabung_haji_amount', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleBikChange = (value: string) => {
    setBikDisplay(value);
    updateField('bik_monthly_sen', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleVolaChange = (value: string) => {
    setVolaDisplay(value);
    updateField('vola_monthly_sen', parseOptionalMoneyToSen(value, mode === 'edit'));
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (mode === 'create') {
      const payload = canViewPayroll
        ? form
        : ({ ...stripPayrollFields(form), basic_salary: 0 } as CreateEmployeeRequest);
      createMutation.mutate(payload);
      return;
    }

    const payload: UpdateEmployeeRequest = canViewPayroll
      ? { ...form }
      : stripPayrollFields(form);
    delete payload.employee_number;
    delete payload.date_joined;
    // An omitted `date_resigned` means "keep existing" on the backend, so
    // emptying the field has to be sent as an explicit clear or the resignation
    // would be unremovable — which is what kept an un-terminated employee out of
    // every later payroll run.
    if (initialData?.date_resigned && !form.date_resigned) {
      delete payload.date_resigned;
      payload.clear_date_resigned = true;
    }
    if (canViewPayroll && initialData?.epf_category && !form.epf_category) {
      delete payload.epf_category;
      payload.clear_epf_category = true;
    }
    if (canViewPayroll && initialData?.payroll_group_id && !form.payroll_group_id) {
      delete payload.payroll_group_id;
      payload.clear_payroll_group_id = true;
    }
    if (canViewPayroll && initialData?.bank_name && !form.bank_name) {
      delete payload.bank_name;
      payload.clear_bank_name = true;
    }
    if (canViewPayroll && initialData?.bank_account_number && !form.bank_account_number) {
      delete payload.bank_account_number;
      payload.clear_bank_account_number = true;
    }
    if (initialData?.department && !form.department) {
      delete payload.department;
      payload.clear_department = true;
    }
    if (initialData?.designation && !form.designation) {
      delete payload.designation;
      payload.clear_designation = true;
    }
    if (initialData?.cost_centre && !form.cost_centre) {
      delete payload.cost_centre;
      payload.clear_cost_centre = true;
    }
    if (initialData?.branch && !form.branch) {
      delete payload.branch;
      payload.clear_branch = true;
    }
    if (initialData?.phone && !form.phone) {
      delete payload.phone;
      payload.clear_phone = true;
    }
    if (initialData?.email && !form.email) {
      delete payload.email;
      payload.clear_email = true;
    }
    if (initialData?.confirmation_date && !form.confirmation_date) {
      delete payload.confirmation_date;
      payload.clear_confirmation_date = true;
    }
    if (initialData?.probation_end && !form.probation_end) {
      delete payload.probation_end;
      payload.clear_probation_end = true;
    }
    if (canViewPayroll && initialData?.salary_group && !form.salary_group) {
      delete payload.salary_group;
      payload.clear_salary_group = true;
    }
    if (initialData?.manager_id && !form.manager_id) {
      delete payload.manager_id;
      payload.clear_manager_id = true;
    }
    updateMutation.mutate(payload);
  };

  const sectionClass =
    variant === 'page'
      ? 'card'
      : 'bg-gray-50 dark:bg-slate-800/50 rounded-xl border border-gray-100 dark:border-slate-800 p-4 sm:p-6';
  const sectionTitleClass =
    variant === 'page'
      ? 'text-lg font-semibold text-gray-900 dark:text-slate-100 mb-4'
      : 'text-xs font-bold text-gray-500 dark:text-slate-400 uppercase tracking-wider mb-4';

  const formBody = (
        <form id={formId} onSubmit={handleSubmit} className="space-y-6">
          {/* Mobile section jump bar */}
          <div className="md:hidden flex items-center gap-1.5 overflow-x-auto pb-1 scrollbar-thin">
            {[
              { id: `${formId}-personal`, label: t('employees.sections.personal') },
              { id: `${formId}-address`, label: t('employees.sections.address') },
              { id: `${formId}-employment`, label: t('employees.sections.employment') },
              ...(canViewPayroll
                ? [{ id: `${formId}-statutory`, label: t('employees.sections.statutory') }]
                : []),
            ].map((s) => (
              <button
                key={s.id}
                type="button"
                onClick={() => document.getElementById(s.id)?.scrollIntoView?.({ behavior: 'smooth', block: 'start' })}
                className="shrink-0 min-h-11 px-3 rounded-full text-xs font-medium bg-[var(--surface-subtle)] border border-[var(--border)] text-[var(--foreground)] hover:bg-[var(--card)]"
              >
                {s.label}
              </button>
            ))}
          </div>

          {mutation.isError && (
            <div
              ref={errorRef}
              role="alert"
              className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-xl border border-red-100 dark:border-red-500/30"
            >
              {getErrorMessage(
                mutation.error,
                t(mode === 'create' ? 'employees.createFailed' : 'employees.updateFailed'),
              )}
            </div>
          )}

        {/* Personal Information */}
        <section id={`${formId}-personal`} className={sectionClass}>
          <h3 className={sectionTitleClass}>{t('employees.form.personalInfo')}</h3>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
            <FormField
              label={t('employees.form.employeeNumber')}
              required={mode === 'create'}
              hint={mode === 'edit' ? t('employees.form.editReadOnlyHint') : undefined}
            >
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={form.employee_number}
                  onChange={(e) => updateField('employee_number', e.target.value)}
                  disabled={mode === 'edit'}
                  className="form-input disabled:opacity-60 disabled:cursor-not-allowed"
                  required={mode === 'create'}
                  placeholder={t('employees.form.employeeNumberPlaceholder')}
                />
              )}
            </FormField>
            <FormField label={t('employees.form.fullName')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={form.full_name}
                  onChange={(e) => updateField('full_name', e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('employees.form.icNumber')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="numeric"
                  value={form.ic_number || ''}
                  onChange={(e) => updateField('ic_number', e.target.value || undefined)}
                  className="form-input tabular-nums"
                  placeholder={t('employees.form.icNumberPlaceholder')}
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.passportNumber')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={form.passport_number || ''}
                  onChange={(e) => updateField('passport_number', e.target.value || undefined)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.dateOfBirth')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.date_of_birth || ''}
                  onChange={(e) => updateField('date_of_birth', e.target.value || undefined)}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.gender')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.gender || ''}
                  onChange={(e) => updateField('gender', e.target.value || undefined)}
                  className="form-input"
                >
                  <option value="">{t('common.select')}</option>
                  <option value="male">{t('enums.gender.male')}</option>
                  <option value="female">{t('enums.gender.female')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('employees.fields.race')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.race || ''}
                  onChange={(e) => updateField('race', e.target.value || undefined)}
                  className="form-input"
                >
                  <option value="">{t('common.select')}</option>
                  <option value="malay">{t('enums.race.malay')}</option>
                  <option value="chinese">{t('enums.race.chinese')}</option>
                  <option value="indian">{t('enums.race.indian')}</option>
                  <option value="other">{t('enums.race.other')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('employees.fields.nationality')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={form.nationality || ''}
                  onChange={(e) => updateField('nationality', e.target.value || undefined)}
                  placeholder={t('employees.form.nationalityPlaceholder')}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.maritalStatus')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.marital_status || ''}
                  onChange={(e) => updateField('marital_status', e.target.value || undefined)}
                  className="form-input"
                >
                  <option value="">{t('common.select')}</option>
                  <option value="single">{t('enums.maritalStatus.single')}</option>
                  <option value="married">{t('enums.maritalStatus.married')}</option>
                  <option value="divorced">{t('enums.maritalStatus.divorced')}</option>
                  <option value="widowed">{t('enums.maritalStatus.widowed')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('common.email')}>
              {(aria) => (
                <input
                  {...aria}
                  type="email"
                  value={form.email || ''}
                  onChange={(e) => updateField('email', e.target.value || undefined)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.phone')}>
              {(aria) => (
                <input
                  {...aria}
                  type="tel"
                  value={form.phone || ''}
                  onChange={(e) => updateField('phone', e.target.value || undefined)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>
        </section>

        {/* Address */}
        <section id={`${formId}-address`} className={sectionClass}>
          <h3 className={sectionTitleClass}>{t('employees.sections.address')}</h3>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
            <div className="md:col-span-2">
              <FormField label={t('employees.form.addressLine1')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.address_line1 || ''}
                    onChange={(e) => updateField('address_line1', e.target.value || undefined)}
                    className="form-input"
                  />
                )}
              </FormField>
            </div>
            <div className="md:col-span-2">
              <FormField label={t('employees.form.addressLine2')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.address_line2 || ''}
                    onChange={(e) => updateField('address_line2', e.target.value || undefined)}
                    className="form-input"
                  />
                )}
              </FormField>
            </div>
            <FormField label={t('employees.form.city')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={form.city || ''}
                  onChange={(e) => updateField('city', e.target.value || undefined)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.state')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={stateListId}
                    value={form.state || ''}
                    onChange={(e) => updateField('state', e.target.value || undefined)}
                    className="form-input"
                  />
                  <datalist id={stateListId}>
                    {getGroup('MY_STATE').map((item) => (
                      <option key={item.id} value={item.label} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            <FormField label={t('employees.form.postcode')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="numeric"
                  value={form.postcode || ''}
                  onChange={(e) => updateField('postcode', e.target.value || undefined)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>
        </section>

        <EmployeeStatutorySections
          mode={mode}
          employeeId={employeeId}
          form={form}
          updateField={updateField}
          payrollGroups={payrollGroups}
          initialManagerLabel={initialManagerLabel}
          canViewPayroll={canViewPayroll}
          salaryDisplay={salaryDisplay}
          handleSalaryChange={handleSalaryChange}
          hourlyRateDisplay={hourlyRateDisplay}
          handleHourlyRateChange={handleHourlyRateChange}
          dailyRateDisplay={dailyRateDisplay}
          handleDailyRateChange={handleDailyRateChange}
          zakatDisplay={zakatDisplay}
          setZakatDisplay={setZakatDisplay}
          handleZakatChange={handleZakatChange}
          ptptnDisplay={ptptnDisplay}
          handlePtptnChange={handlePtptnChange}
          tabungHajiDisplay={tabungHajiDisplay}
          handleTabungHajiChange={handleTabungHajiChange}
          bikDisplay={bikDisplay}
          handleBikChange={handleBikChange}
          volaDisplay={volaDisplay}
          handleVolaChange={handleVolaChange}
          sectionClass={sectionClass}
          sectionTitleClass={sectionTitleClass}
          employmentSectionId={`${formId}-employment`}
          statutorySectionId={`${formId}-statutory`}
        />

        {variant === 'page' && !isDirty && (
          <div className="flex flex-col-reverse sm:flex-row gap-3">
            <button
              type="button"
              onClick={onClose}
              disabled={mutation.isPending}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={mutation.isPending}
              className="btn-primary"
            >
              {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {mutation.isPending ? t('common.creating') : t('employees.createSubmit')}
            </button>
          </div>
        )}

        {variant === 'page' && (
          <UnsavedChangesBar
            isDirty={isDirty}
            onDiscard={onClose}
            submitForm
            saveLabel={t('employees.createSubmit')}
            isSaving={mutation.isPending}
          />
        )}
      </form>
  );

  const accountDialogNode = (
    <EmployeeAccountDialog
      accountDialog={accountDialog}
      onDone={() => {
        setAccountDialog(null);
        onClose();
      }}
    />
  );

  if (variant === 'page') {
    return (
      <div className="max-w-4xl space-y-6">
        <PageHeader
          className="mb-0"
          title={t('employees.createTitle')}
          breadcrumbs={[
            { label: t('nav.employees'), href: '/employees' },
            { label: t('employees.createTitle') },
          ]}
        />
        {accountDialog === null ? formBody : null}
        {accountDialogNode}
      </div>
    );
  }

  return (
    <>
      <Modal
        open={accountDialog === null}
        onClose={handleRequestClose}
        title={mode === 'create' ? t('employees.createTitle') : t('employees.editTitle')}
        maxWidth="max-w-3xl"
        footer={
          <div className="grid grid-cols-2 sm:flex sm:flex-row sm:justify-end gap-3">
            <button
              type="button"
              onClick={handleRequestClose}
              disabled={mutation.isPending}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              form={formId}
              disabled={mutation.isPending}
              className="btn-primary"
            >
              {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {mutation.isPending
                ? mode === 'create'
                  ? t('common.creating')
                  : t('common.saving')
                : mode === 'create'
                  ? t('employees.createSubmit')
                  : t('common.saveChanges')}
            </button>
          </div>
        }
      >
        {formBody}
      </Modal>
      {accountDialogNode}
    </>
  );
}
