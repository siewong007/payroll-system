import { useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, Calculator, Loader2, Sparkles } from 'lucide-react';
import { getEmployees } from '@/api/employees';
import { simulateCompensation } from '@/api/payroll';
import { PageHeader } from '@/components/ui/PageHeader';
import { ROUTES } from '@/lib/routes';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import type { CompensationSimulateRequest, CompensationSimulateResponse, Employee } from '@/types';

function formatBpsPct(bps: number): string {
  return `${(bps / 100).toFixed(2)}%`;
}

function senToInput(sen: number | null | undefined): string {
  if (!sen) return '0.00';
  return (sen / 100).toFixed(2);
}

export function PayrollSimulatorPage() {
  const { t } = useTranslation();

  const [mode, setMode] = useState<'forward' | 'gross_up'>('forward');
  const [amountInput, setAmountInput] = useState('5000.00');
  const [employeeId, setEmployeeId] = useState<string>('');
  const [month, setMonth] = useState<number>(6);
  const [taxableAllowancesInput, setTaxableAllowancesInput] = useState('0.00');
  const [nonTaxableAllowancesInput, setNonTaxableAllowancesInput] = useState('0.00');
  const [bonusInput, setBonusInput] = useState('0.00');
  const [commissionInput, setCommissionInput] = useState('0.00');
  const [overtimeInput, setOvertimeInput] = useState('0.00');
  const [zakatInput, setZakatInput] = useState('0.00');
  const [residencyStatus, setResidencyStatus] = useState('citizen');
  const [maritalStatus, setMaritalStatus] = useState('single');
  const [workingSpouse, setWorkingSpouse] = useState(false);
  const [numChildren, setNumChildren] = useState(0);
  const [age, setAge] = useState(30);
  const [result, setResult] = useState<CompensationSimulateResponse | null>(null);
  const [formError, setFormError] = useState('');

  const { data: employeesPage } = useQuery({
    queryKey: ['employees', 'simulator-picker'],
    queryFn: () => getEmployees({ is_active: true, per_page: 100 }),
  });

  const employees: Employee[] = employeesPage?.data ?? [];

  const handleSelectEmployee = (selectedId: string) => {
    setEmployeeId(selectedId);
    const emp = employees.find((e) => e.id === selectedId);
    if (!emp) return;
    if (mode === 'forward') {
      setAmountInput(senToInput(emp.basic_salary));
    }
    setResidencyStatus(emp.residency_status || 'citizen');
    setMaritalStatus(emp.marital_status || 'single');
    setWorkingSpouse(Boolean(emp.working_spouse));
    setNumChildren(emp.num_children ?? 0);
    setZakatInput(senToInput(emp.zakat_monthly_amount));
    if (emp.date_of_birth) {
      const birthYear = Number.parseInt(emp.date_of_birth.slice(0, 4), 10);
      if (!Number.isNaN(birthYear) && birthYear > 1900) {
        setAge(Math.max(16, Math.min(90, new Date().getFullYear() - birthYear)));
      }
    }
  };

  const simMutation = useMutation({
    mutationFn: (req: CompensationSimulateRequest) => simulateCompensation(req),
    onSuccess: (res) => {
      setFormError('');
      setResult(res);
    },
    onError: (err) => {
      setFormError(getErrorMessage(err, t('payroll.intelligence.simulateFailed')));
    },
  });

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const amountSen = parseRmToSen(amountInput) ?? 0;
    const req: CompensationSimulateRequest = {
      mode,
      amount_sen: amountSen,
      employee_id: employeeId || null,
      monthly_taxable_allowances_sen: parseRmToSen(taxableAllowancesInput) ?? 0,
      monthly_non_taxable_allowances_sen: parseRmToSen(nonTaxableAllowancesInput) ?? 0,
      bonus_sen: parseRmToSen(bonusInput) ?? 0,
      commission_sen: parseRmToSen(commissionInput) ?? 0,
      overtime_sen: parseRmToSen(overtimeInput) ?? 0,
      zakat_monthly_sen: parseRmToSen(zakatInput) ?? 0,
      month,
      age,
      residency_status: residencyStatus,
      marital_status: maritalStatus,
      working_spouse: workingSpouse,
      num_children: numChildren,
    };
    simMutation.mutate(req);
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('payroll.intelligence.simulatorTitle')}
        subtitle={t('payroll.intelligence.simulatorSubtitle')}
        breadcrumbs={[
          { label: t('nav.payroll'), href: ROUTES.PAYROLL },
          { label: t('payroll.intelligence.simulatorButton') },
        ]}
      />

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
        <form onSubmit={handleSubmit} className="lg:col-span-5 card !p-5 space-y-4">
          <div>
            <label className="label">{t('payroll.intelligence.modeLabel')}</label>
            <div className="grid grid-cols-2 gap-2 mt-1">
              <button
                type="button"
                onClick={() => setMode('forward')}
                className={`min-h-10 px-3 py-2 rounded-lg border text-xs font-medium transition-colors ${
                  mode === 'forward'
                    ? 'border-[var(--accent-1)] bg-[var(--accent-1)]/10 text-[var(--accent-1)]'
                    : 'border-[var(--border)] bg-[var(--card)] text-[var(--foreground)]'
                }`}
              >
                {t('payroll.intelligence.modeForward')}
              </button>
              <button
                type="button"
                onClick={() => setMode('gross_up')}
                className={`min-h-10 px-3 py-2 rounded-lg border text-xs font-medium transition-colors ${
                  mode === 'gross_up'
                    ? 'border-[var(--accent-1)] bg-[var(--accent-1)]/10 text-[var(--accent-1)]'
                    : 'border-[var(--border)] bg-[var(--card)] text-[var(--foreground)]'
                }`}
              >
                {t('payroll.intelligence.modeGrossUp')}
              </button>
            </div>
          </div>

          <div>
            <label htmlFor="sim-employee" className="label">
              {t('payroll.intelligence.employeeProfileLabel')}
            </label>
            <select
              id="sim-employee"
              className="input mt-1"
              value={employeeId}
              onChange={(e) => handleSelectEmployee(e.target.value)}
            >
              <option value="">{t('payroll.intelligence.customProfileOption')}</option>
              {employees.map((emp) => (
                <option key={emp.id} value={emp.id}>
                  {emp.full_name} ({emp.employee_number})
                </option>
              ))}
            </select>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="sim-amount" className="label">
                {mode === 'forward'
                  ? t('payroll.intelligence.amountForwardLabel')
                  : t('payroll.intelligence.amountGrossUpLabel')}
              </label>
              <input
                id="sim-amount"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={amountInput}
                onChange={(e) => setAmountInput(e.target.value)}
              />
            </div>
            <div>
              <label htmlFor="sim-month" className="label">
                {t('payroll.intelligence.monthLabel')}
              </label>
              <input
                id="sim-month"
                type="number"
                min={1}
                max={12}
                className="input mt-1 tabular-nums"
                value={month}
                onChange={(e) => setMonth(Math.max(1, Math.min(12, Number(e.target.value) || 1)))}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="sim-taxable-allow" className="label">
                {t('payroll.intelligence.taxableAllowancesLabel')}
              </label>
              <input
                id="sim-taxable-allow"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={taxableAllowancesInput}
                onChange={(e) => setTaxableAllowancesInput(e.target.value)}
              />
            </div>
            <div>
              <label htmlFor="sim-nontaxable-allow" className="label">
                {t('payroll.intelligence.nonTaxableAllowancesLabel')}
              </label>
              <input
                id="sim-nontaxable-allow"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={nonTaxableAllowancesInput}
                onChange={(e) => setNonTaxableAllowancesInput(e.target.value)}
              />
            </div>
          </div>

          <div className="grid grid-cols-3 gap-3">
            <div>
              <label htmlFor="sim-bonus" className="label">
                {t('payroll.intelligence.bonusLabel')}
              </label>
              <input
                id="sim-bonus"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={bonusInput}
                onChange={(e) => setBonusInput(e.target.value)}
              />
            </div>
            <div>
              <label htmlFor="sim-commission" className="label">
                {t('payroll.intelligence.commissionLabel')}
              </label>
              <input
                id="sim-commission"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={commissionInput}
                onChange={(e) => setCommissionInput(e.target.value)}
              />
            </div>
            <div>
              <label htmlFor="sim-overtime" className="label">
                {t('payroll.intelligence.overtimeLabel')}
              </label>
              <input
                id="sim-overtime"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={overtimeInput}
                onChange={(e) => setOvertimeInput(e.target.value)}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            <div>
              <label htmlFor="sim-residency" className="label">
                {t('payroll.intelligence.residencyLabel')}
              </label>
              <select
                id="sim-residency"
                className="input mt-1"
                value={residencyStatus}
                onChange={(e) => setResidencyStatus(e.target.value)}
              >
                <option value="citizen">{t('payroll.intelligence.residencyOptions.citizen')}</option>
                <option value="permanent_resident">
                  {t('payroll.intelligence.residencyOptions.permanent_resident')}
                </option>
                <option value="foreigner">{t('payroll.intelligence.residencyOptions.foreigner')}</option>
              </select>
            </div>
            <div>
              <label htmlFor="sim-marital" className="label">
                {t('payroll.intelligence.maritalLabel')}
              </label>
              <select
                id="sim-marital"
                className="input mt-1"
                value={maritalStatus}
                onChange={(e) => setMaritalStatus(e.target.value)}
              >
                <option value="single">{t('payroll.intelligence.maritalOptions.single')}</option>
                <option value="married">{t('payroll.intelligence.maritalOptions.married')}</option>
              </select>
            </div>
            <div>
              <label htmlFor="sim-age" className="label">
                {t('payroll.intelligence.ageLabel')}
              </label>
              <input
                id="sim-age"
                type="number"
                min={16}
                max={90}
                className="input mt-1 tabular-nums"
                value={age}
                onChange={(e) => setAge(Math.max(16, Math.min(90, Number(e.target.value) || 30)))}
              />
            </div>
            <div>
              <label htmlFor="sim-children" className="label">
                {t('payroll.intelligence.numChildrenLabel')}
              </label>
              <input
                id="sim-children"
                type="number"
                min={0}
                max={20}
                className="input mt-1 tabular-nums"
                value={numChildren}
                onChange={(e) => setNumChildren(Math.max(0, Number(e.target.value) || 0))}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 items-end">
            <div>
              <label htmlFor="sim-zakat" className="label">
                {t('payroll.intelligence.zakatLabel')}
              </label>
              <input
                id="sim-zakat"
                type="number"
                step="0.01"
                min="0"
                className="input mt-1 tabular-nums"
                value={zakatInput}
                onChange={(e) => setZakatInput(e.target.value)}
              />
            </div>
            <label className="inline-flex items-center gap-2 min-h-10 text-xs font-medium text-[var(--foreground)] cursor-pointer">
              <input
                type="checkbox"
                checked={workingSpouse}
                onChange={(e) => setWorkingSpouse(e.target.checked)}
                disabled={maritalStatus !== 'married'}
              />
              {t('payroll.intelligence.workingSpouseLabel')}
            </label>
          </div>

          {formError && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/30 dark:bg-red-500/10 dark:text-red-200">
              {formError}
            </div>
          )}

          <button
            type="submit"
            disabled={simMutation.isPending}
            className="btn-primary w-full justify-center"
          >
            {simMutation.isPending ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Calculator className="w-4 h-4" aria-hidden="true" />
            )}
            {simMutation.isPending
              ? t('payroll.intelligence.simulating')
              : t('payroll.intelligence.runSimulation')}
          </button>
        </form>

        <div className="lg:col-span-7 space-y-4">
          {result && (
            <>
              {(result.discrete_cliff_detected || result.marginal.epf_bonus_proviso_triggered) && (
                <div className="space-y-2">
                  {result.discrete_cliff_detected && (
                    <div className="flex items-start gap-2.5 rounded-xl border border-amber-200 bg-amber-50 px-4 py-3 text-xs text-amber-900 dark:border-amber-500/30 dark:bg-amber-500/10 dark:text-amber-100">
                      <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
                      <span>
                        {t('payroll.intelligence.cliffWarning', {
                          variance: formatMYR(result.net_variance_sen),
                        })}
                      </span>
                    </div>
                  )}
                  {result.marginal.epf_bonus_proviso_triggered && (
                    <div className="inline-flex items-center gap-1.5 rounded-full border border-indigo-200 bg-indigo-50 px-3 py-1 text-xs font-medium text-indigo-800 dark:border-indigo-500/30 dark:bg-indigo-500/10 dark:text-indigo-200">
                      <Sparkles className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('payroll.intelligence.provisoBadge')}
                    </div>
                  )}
                </div>
              )}

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div className="card !p-4">
                  <div className="text-xs text-[var(--muted-foreground)]">
                    {t('payroll.intelligence.solvedBasic')}
                  </div>
                  <div className="mt-1 text-lg font-bold tabular-nums text-[var(--foreground)]">
                    {formatMYR(result.solved_basic_salary_sen)}
                  </div>
                </div>
                <div className="card !p-4">
                  <div className="text-xs text-[var(--muted-foreground)]">
                    {t('payroll.intelligence.netPay')}
                  </div>
                  <div className="mt-1 text-lg font-bold tabular-nums text-emerald-700 dark:text-emerald-300">
                    {formatMYR(result.net_salary_sen)}
                  </div>
                  <div className="text-[11px] text-[var(--muted-foreground)] tabular-nums">
                    {t('payroll.intelligence.takeHomeRatio')}:{' '}
                    {formatBpsPct(result.effective_take_home_bps)}
                  </div>
                </div>
                <div className="card !p-4">
                  <div className="text-xs text-[var(--muted-foreground)]">
                    {t('payroll.intelligence.totalEmployerCost')}
                  </div>
                  <div className="mt-1 text-lg font-bold tabular-nums text-[var(--foreground)]">
                    {formatMYR(result.total_employer_cost_sen)}
                  </div>
                  <div className="text-[11px] text-[var(--muted-foreground)] tabular-nums">
                    {t('payroll.intelligence.taxRate')}: {formatBpsPct(result.effective_tax_bps)}
                  </div>
                </div>
              </div>

              <div className="card !p-5 grid grid-cols-1 sm:grid-cols-2 gap-6">
                <div>
                  <h3 className="text-sm font-semibold text-[var(--foreground)] mb-3">
                    {t('payroll.intelligence.employeeSide')}
                  </h3>
                  <dl className="space-y-2 text-xs">
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.epfWithCategory', {
                          category: result.epf_category,
                        })}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.epf_employee_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.socso')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.socso_employee_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.eis')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.eis_employee_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.lindung')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.lindung_24h_employee_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.pcb')}
                      </dt>
                      <dd className="tabular-nums font-medium">{formatMYR(result.pcb_sen)}</dd>
                    </div>
                  </dl>
                </div>

                <div>
                  <h3 className="text-sm font-semibold text-[var(--foreground)] mb-3">
                    {t('payroll.intelligence.employerSide')}
                  </h3>
                  <dl className="space-y-2 text-xs">
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.epfWithCategory', {
                          category: result.epf_category,
                        })}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.epf_employer_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.socso')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.socso_employer_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.eis')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.eis_employer_sen)}
                      </dd>
                    </div>
                    <div className="flex justify-between">
                      <dt className="text-[var(--muted-foreground)]">
                        {t('payroll.intelligence.hrdf')}
                      </dt>
                      <dd className="tabular-nums font-medium">
                        {formatMYR(result.hrdf_levy_sen)}
                      </dd>
                    </div>
                  </dl>
                </div>
              </div>

              <div className="card !p-5">
                <h3 className="text-sm font-semibold text-[var(--foreground)] mb-3">
                  {t('payroll.intelligence.marginalTitle')}
                </h3>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 text-xs">
                  <div className="rounded-lg bg-[var(--surface-subtle)] p-3">
                    <div className="text-[var(--muted-foreground)]">
                      {t('payroll.intelligence.marginalKeep')}
                    </div>
                    <div className="mt-1 text-base font-bold tabular-nums">
                      {formatMYR(result.marginal.delta_net_sen)} (
                      {formatBpsPct(result.marginal.marginal_keep_bps)})
                    </div>
                  </div>
                  <div className="rounded-lg bg-[var(--surface-subtle)] p-3">
                    <div className="text-[var(--muted-foreground)]">
                      {t('payroll.intelligence.marginalCost')}
                    </div>
                    <div className="mt-1 text-base font-bold tabular-nums">
                      {formatMYR(result.marginal.delta_employer_cost_sen)} (
                      {formatBpsPct(result.marginal.marginal_employer_multiplier_bps)})
                    </div>
                  </div>
                </div>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
