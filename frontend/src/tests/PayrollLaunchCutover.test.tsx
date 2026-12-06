import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import i18n from '@/i18n';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { PromptProvider } from '@/components/ui/PromptDialog';
import { parseRmToSen, rmStringToSen } from '@/lib/utils';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const payrollMocks = vi.hoisted(() => ({
  listOpeningBalanceBatches: vi.fn(),
  getOpeningBalanceBatch: vi.fn(),
  importOpeningBalanceBatch: vi.fn(),
  reconcileOpeningBalanceBatch: vi.fn(),
  parallelValidatePayrollRun: vi.fn(),
  getPayrollGroups: vi.fn(),
  importExternalPayroll: vi.fn(),
}));
const reportsMocks = vi.hoisted(() => ({
  getReportPeriods: vi.fn(),
  getPayrollSummary: vi.fn(),
  getPayrollByDepartment: vi.fn(),
  getLeaveReport: vi.fn(),
  getClaimsReport: vi.fn(),
  getStatutoryReport: vi.fn(),
  getHrdfSummary: vi.fn(),
  downloadStatutoryExport: vi.fn(),
  getEaEmployees: vi.fn(),
  downloadEaForm: vi.fn(),
  downloadBatchEaForms: vi.fn(),
  getFormESummary: vi.fn(),
  downloadFormEPdf: vi.fn(),
  downloadCp8dExport: vi.fn(),
  downloadCp22Form: vi.fn(),
  downloadCp22aForm: vi.fn(),
  getStatutoryPreflight: vi.fn(),
  listCp22Queue: vi.fn(),
}));
const employeeMocks = vi.hoisted(() => ({
  getEmployees: vi.fn(),
  listTp1Claims: vi.fn(),
  createTp1Claim: vi.fn(),
  deleteTp1Claim: vi.fn(),
  getTp1Catalog: vi.fn(),
  listCp38Directives: vi.fn(),
  createCp38Directive: vi.fn(),
  deactivateCp38Directive: vi.fn(),
  listTp3Records: vi.fn(),
  createTp3Record: vi.fn(),
  processYearEndCarryForward: vi.fn(),
}));
const portalMocks = vi.hoisted(() => ({
  getMyPayslips: vi.fn(),
  getMyProfile: vi.fn(),
  downloadPayslipPdf: vi.fn(),
  getMyEaYears: vi.fn(),
  downloadMyEaForm: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/payroll', () => payrollMocks);
vi.mock('@/api/reports', () => reportsMocks);
vi.mock('@/api/employees', () => employeeMocks);
vi.mock('@/api/portal', () => portalMocks);

import { OpeningBalancesPage } from '@/pages/payroll/OpeningBalancesPage';
import { ParallelValidateModal } from '@/pages/payroll/ParallelValidateModal';
import { ReportsPage } from '@/pages/reports/ReportsPage';
import { EmployeeTaxRecordsSection } from '@/pages/employees/EmployeeTaxRecordsSection';
import { EmployeeStatutorySections } from '@/pages/employees/EmployeeStatutorySections';
import { MyPayslips } from '@/pages/portal/MyPayslips';

function renderWithProviders(ui: React.ReactElement) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ToastProvider>
          <ConfirmProvider>
            <PromptProvider>{ui}</PromptProvider>
          </ConfirmProvider>
        </ToastProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  authMocks.useAuth.mockReturnValue({
    user: userWithRoles(['super_admin'], { id: 'user-1', full_name: 'Admin' }),
  });

  payrollMocks.listOpeningBalanceBatches.mockResolvedValue([]);
  payrollMocks.getOpeningBalanceBatch.mockResolvedValue(null);
  payrollMocks.importOpeningBalanceBatch.mockResolvedValue({ batch: { id: 'b-1' }, rows: [] });
  payrollMocks.reconcileOpeningBalanceBatch.mockResolvedValue({ id: 'b-1', status: 'reconciled' });
  payrollMocks.parallelValidatePayrollRun.mockResolvedValue({
    payroll_run_id: 'run-1',
    period_year: 2026,
    period_month: 12,
    tax_year: 2026,
    calculation_mode: 'external_verified',
    can_compare: true,
    blocking: [],
    warnings: [],
    matched_employees: 1,
    mismatched_employees: 1,
    total_net_diff_sen: 150,
    total_pcb_diff_sen: 150,
    diffs: [
      {
        employee_id: 'emp-1',
        employee_number: 'EMP001',
        employee_name: 'Aina Zulkifli',
        stored_gross: 500000,
        preview_gross: 500000,
        stored_epf_employee: 55000,
        preview_epf_employee: 55000,
        stored_socso_employee: 1975,
        preview_socso_employee: 1975,
        stored_eis_employee: 790,
        preview_eis_employee: 790,
        stored_lindung_24h_employee: 250,
        preview_lindung_24h_employee: 250,
        stored_pcb: 15000,
        preview_pcb: 14850,
        stored_cp38: 0,
        preview_cp38: 0,
        stored_net: 426985,
        preview_net: 427135,
        max_abs_diff_sen: 150,
        note: null,
      },
    ],
  });

  reportsMocks.getReportPeriods.mockResolvedValue({
    default_year: 2026,
    default_month: 12,
    payroll_years: [2026],
    payroll_months: [{ year: 2026, months: [12] }],
    leave_years: [2026],
    claims_years: [2026],
    ea_form_years: [2026],
  });
  reportsMocks.getPayrollSummary.mockResolvedValue([]);
  reportsMocks.getPayrollByDepartment.mockResolvedValue([]);
  reportsMocks.getLeaveReport.mockResolvedValue([]);
  reportsMocks.getClaimsReport.mockResolvedValue([]);
  reportsMocks.getStatutoryReport.mockResolvedValue([]);
  reportsMocks.getEaEmployees.mockResolvedValue([
    {
      employee_id: 'emp-1',
      employee_number: 'EMP001',
      employee_name: 'Aina Zulkifli',
      ic_number: '900101145678',
      ytd_gross: 6000000,
      months_worked: 12,
    },
  ]);
  reportsMocks.getFormESummary.mockResolvedValue({
    tax_year: 2026,
    employer_name: 'Acme Sdn Bhd',
    employer_tax_number: 'E99887766',
    employer_registration_number: '202601000123',
    total_employees: 1,
    total_gross_remuneration: 6000000,
    total_epf_employee: 660000,
    total_pcb: 180000,
    total_cp38: 20000,
    total_zakat: 0,
    rows: [
      {
        employee_id: 'emp-1',
        employee_number: 'EMP001',
        employee_name: 'Aina Zulkifli',
        ic_number: '900101145678',
        passport_number: null,
        tax_identification_number: 'IG123456',
        gross_remuneration: 6000000,
        epf_employee: 660000,
        pcb_amount: 180000,
        cp38_amount: 20000,
        zakat_amount: 0,
        months_worked: 12,
      },
    ],
  });
  reportsMocks.downloadStatutoryExport.mockResolvedValue(undefined);
  reportsMocks.downloadBatchEaForms.mockResolvedValue(undefined);
  reportsMocks.downloadCp8dExport.mockResolvedValue(undefined);
  reportsMocks.getStatutoryPreflight.mockResolvedValue({
    year: 2026,
    month: 12,
    employee_count: 1,
    ready: true,
    error_count: 0,
    warning_count: 0,
    issues: [],
  });
  reportsMocks.listCp22Queue.mockResolvedValue([]);

  employeeMocks.listTp1Claims.mockResolvedValue([]);
  employeeMocks.getTp1Catalog.mockResolvedValue([
    { code: 'LIFESTYLE', label: 'Lifestyle', annual_cap_sen: 250000 },
  ]);
  employeeMocks.listCp38Directives.mockResolvedValue([]);
  employeeMocks.listTp3Records.mockResolvedValue([]);
  employeeMocks.createTp1Claim.mockResolvedValue({ id: 'tp1-1' });
  employeeMocks.createTp3Record.mockResolvedValue({ id: 'tp3-1' });
  employeeMocks.processYearEndCarryForward.mockResolvedValue({ message: 'ok', count: 5 });

  portalMocks.getMyPayslips.mockResolvedValue([]);
  portalMocks.getMyProfile.mockResolvedValue({ id: 'emp-1', full_name: 'Aina Zulkifli' });
  portalMocks.getMyEaYears.mockResolvedValue([2026]);
  portalMocks.downloadMyEaForm.mockResolvedValue(undefined);
});

describe('Phase 1 payroll cutover & statutory UI', () => {
  it('parses RM decimal strings deterministically into integer sen', () => {
    expect(parseRmToSen('19.99')).toBe(1999);
    expect(parseRmToSen('1,234.5')).toBe(123450);
    expect(parseRmToSen('0')).toBe(0);
    expect(parseRmToSen('12.345')).toBeNull();
    expect(parseRmToSen('-1.00')).toBeNull();
    expect(rmStringToSen('')).toBe(0);
    expect(rmStringToSen('46980.85')).toBe(4698085);
  });

  it('enforces four-eyes self-reconciliation lock on OpeningBalancesPage and imports CSV batch', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({
      user: userWithRoles(['finance'], { id: 'importer-1', full_name: 'Finance' }),
    });
    payrollMocks.listOpeningBalanceBatches.mockResolvedValue([
      {
        id: 'batch-1',
        company_id: 'co-1',
        tax_year: 2026,
        as_of_month: 11,
        source_system: 'SQL Payroll',
        source_filename: 'ytd.csv',
        source_sha256: 'a'.repeat(64),
        status: 'draft',
        employee_count: 1,
        control_total_gross: 5500000,
        control_total_taxable_gross: 5500000,
        control_total_pcb: 165000,
        control_total_epf_employee: 605000,
        control_total_epf_employer: 660000,
        control_total_socso_employee: 21725,
        control_total_socso_employer: 75900,
        control_total_eis_employee: 8690,
        control_total_eis_employer: 8690,
        control_total_lindung_24h_employee: 1500,
        control_total_cp38: 0,
        control_total_zakat: 0,
        notes: null,
        imported_by: 'importer-1',
        imported_at: '2026-12-01T00:00:00Z',
        reconciled_by: null,
        reconciled_at: null,
        reconciliation_notes: null,
        created_at: '2026-12-01T00:00:00Z',
        updated_at: '2026-12-01T00:00:00Z',
      },
    ]);

    renderWithProviders(<OpeningBalancesPage />);
    const reconcileBtns = await screen.findAllByRole('button', {
      name: i18n.t('payroll.openingBalances.reconcileAction'),
    });
    expect(reconcileBtns[0]).toBeDisabled();

    // Switch to payroll_admin to test CSV import modal
    authMocks.useAuth.mockReturnValue({
      user: userWithRoles(['payroll_admin'], { id: 'prep-1', full_name: 'Payroll' }),
    });
    renderWithProviders(<OpeningBalancesPage />);
    await user.click(
      screen.getByRole('button', { name: i18n.t('payroll.openingBalances.importButton') }),
    );
    await user.type(
      screen.getByLabelText(/Source System/i),
      'SQL Payroll',
    );
    const csv = [
      'employee_number,months_worked,gross_ytd,taxable_gross_ytd,epf_employee_ytd,socso_employee_ytd,eis_employee_ytd,pcb_ytd,net_ytd',
      'EMP001,11,55000.00,55000.00,6050.00,217.25,86.90,1650.00,46980.85',
    ].join('\n');
    const file = new File([csv], 'ytd.csv', { type: 'text/csv' });
    Object.defineProperty(file, 'text', { value: () => Promise.resolve(csv) });
    const fileInput = screen.getByLabelText(i18n.t('payroll.openingBalances.uploadFileLabel'));
    fireEvent.change(fileInput, { target: { files: [file] } });

    await screen.findByText(/1 rows ready/i);
    await user.click(
      screen.getByRole('button', { name: i18n.t('payroll.openingBalances.importSubmit') }),
    );
    await waitFor(() => {
      expect(payrollMocks.importOpeningBalanceBatch).toHaveBeenCalledWith(
        expect.objectContaining({
          source_system: 'SQL Payroll',
          control_totals: expect.objectContaining({
            gross: 5500000,
            pcb: 165000,
          }),
        }),
      );
    });
  });

  it('renders ParallelValidateModal variances', async () => {
    renderWithProviders(<ParallelValidateModal runId="run-1" open onClose={vi.fn()} />);
    expect(await screen.findByText('Aina Zulkifli')).toBeInTheDocument();
    expect(screen.getByText('EMP001')).toBeInTheDocument();
  });

  it('wires LINDUNG 24h download, Form E / CP8D, Batch EA ZIP, and Year-End Carry-Forward in ReportsPage', async () => {
    const user = userEvent.setup();
    renderWithProviders(<ReportsPage />);

    await user.click(screen.getByRole('tab', { name: i18n.t('reports.tabs.statutory') }));
    const lindungBtn = await screen.findByRole('button', {
      name: i18n.t('reports.statutoryFiles.lindung-24h'),
    });
    await user.click(lindungBtn);
    await waitFor(() => {
      expect(reportsMocks.downloadStatutoryExport).toHaveBeenCalledWith('lindung-24h', 2026, 12);
    });

    await user.click(screen.getByRole('tab', { name: i18n.t('reports.tabs.formE') }));
    expect(await screen.findByText('Acme Sdn Bhd · E E99887766 · 202601000123')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: i18n.t('reports.downloadCp8d') }));
    await waitFor(() => {
      expect(reportsMocks.downloadCp8dExport).toHaveBeenCalledWith(2026, 'epraisi');
    });

    await user.click(screen.getByRole('tab', { name: i18n.t('reports.tabs.eaForm') }));
    const zipBtn = await screen.findByRole('button', { name: i18n.t('reports.downloadAllZip') });
    await user.click(zipBtn);
    await waitFor(() => {
      expect(reportsMocks.downloadBatchEaForms).toHaveBeenCalledWith(
        2026,
        expect.objectContaining({
          signal: expect.any(AbortSignal),
          onProgress: expect.any(Function),
        }),
      );
    });

    await user.click(screen.getByRole('tab', { name: i18n.t('reports.tabs.leave') }));
    await user.click(await screen.findByRole('button', { name: i18n.t('reports.carryForwardButton') }));
    await user.click(screen.getByRole('button', { name: i18n.t('reports.carryForwardConfirm') }));
    await waitFor(() => {
      expect(employeeMocks.processYearEndCarryForward).toHaveBeenCalledWith(2026, 2027);
    });
  });

  it('locks LINDUNG 24 JAM opt-out for foreigners and saves TP1/TP3 records', async () => {
    const user = userEvent.setup();
    const updateField = vi.fn();
    renderWithProviders(
      <EmployeeStatutorySections
        mode="edit"
        form={{
          employee_number: 'EMP001',
          full_name: 'Budi',
          date_joined: '2026-01-01',
          basic_salary: 320000,
          residency_status: 'foreigner',
          lindung_24h_opted_out: true,
        }}
        updateField={updateField}
        canViewPayroll
        salaryDisplay="3200.00"
        handleSalaryChange={vi.fn()}
        zakatDisplay=""
        setZakatDisplay={vi.fn()}
        handleZakatChange={vi.fn()}
        ptptnDisplay=""
        handlePtptnChange={vi.fn()}
        sectionClass=""
        sectionTitleClass=""
      />,
    );

    const optOutCheckbox = screen.getByLabelText(i18n.t('employees.form.lindungOptOut')) as HTMLInputElement;
    expect(optOutCheckbox).toBeDisabled();
    expect(optOutCheckbox.checked).toBe(false);

    renderWithProviders(<EmployeeTaxRecordsSection employeeId="emp-1" canEdit />);
    await user.click(screen.getByRole('button', { name: i18n.t('employees.taxRecords.addTp1') }));
    await user.selectOptions(screen.getByLabelText(/Relief Code/i), 'LIFESTYLE');
    await user.type(screen.getByLabelText(/Amount \(RM\)/i), '250.00');
    await user.click(screen.getByRole('button', { name: i18n.t('common.save') }));
    await waitFor(() => {
      expect(employeeMocks.createTp1Claim).toHaveBeenCalledWith(
        'emp-1',
        expect.objectContaining({
          relief_code: 'LIFESTYLE',
          amount_sen: 25000,
        }),
      );
    });
  });

  it('displays Annual EA Form card in Portal MyPayslips and downloads PDF', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({
      user: userWithRoles(['employee'], {
        id: 'user-emp-1',
        employee_id: 'emp-1',
        full_name: 'Aina Zulkifli',
      }),
    });
    renderWithProviders(<MyPayslips />);
    const dlBtn = await screen.findByRole('button', { name: i18n.t('portal.payslips.downloadEa') });
    await user.click(dlBtn);
    await waitFor(() => {
      expect(portalMocks.downloadMyEaForm).toHaveBeenCalledWith(2026);
    });
  });
});
