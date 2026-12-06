import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const meritMocks = vi.hoisted(() => ({
  getMeritItems: vi.fn(),
  getMeritSummary: vi.fn(),
  getMeritEntries: vi.fn(),
  exportMeritCsv: vi.fn(),
  getMeritLateSuggestions: vi.fn(),
  recordMeritEntry: vi.fn(),
  deleteMeritEntry: vi.fn(),
  applyMeritTemplate: vi.fn(),
  createMeritItem: vi.fn(),
  updateMeritItem: vi.fn(),
  removeMeritItem: vi.fn(),
}));
const payrollMocks = vi.hoisted(() => ({
  getAttendanceStagingPreview: vi.fn(),
  applyAttendanceStaging: vi.fn(),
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
  getFinalSettlementPreview: vi.fn(),
  stageFinalSettlementEncashment: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/merit', () => meritMocks);
vi.mock('@/api/payroll', () => payrollMocks);
vi.mock('@/api/reports', () => reportsMocks);
vi.mock('@/api/employees', () => employeeMocks);

import { MeritPage } from '@/pages/merit/MeritPage';
import { AttendanceStagingModal } from '@/pages/payroll/AttendanceStagingModal';
import { ReportsPage } from '@/pages/reports/ReportsPage';
import { EmployeeOffboardingCard } from '@/pages/employees/EmployeeOffboardingCard';

function renderWithProviders(ui: React.ReactElement, initialEntries = ['/']) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={initialEntries}>
        <ToastProvider>
          <ConfirmProvider>{ui}</ConfirmProvider>
        </ToastProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  authMocks.useAuth.mockReturnValue({
    user: userWithRoles(['super_admin'], { full_name: 'Admin User' }),
  });

  meritMocks.getMeritItems.mockResolvedValue([
    {
      id: 'item-late',
      company_id: 'c1',
      department: 'Housekeeping',
      polarity: 'demerit',
      name: 'Arrives late',
      score_mode: 'per_minute',
      points: -1,
      guidance: null,
      template_key: 'hk.d.late',
      sort_order: 1,
      is_active: true,
    },
  ]);
  meritMocks.getMeritSummary.mockResolvedValue({
    month: '2026-11',
    base_score: 100,
    rows: [
      {
        employee_id: 'e1',
        employee_number: 'E001',
        full_name: 'Aina',
        department: 'Housekeeping',
        merit_points: 0,
        demerit_points: -10,
        score: 90,
        band: 'very_good',
      },
    ],
  });
  meritMocks.getMeritEntries.mockResolvedValue([]);
  meritMocks.exportMeritCsv.mockResolvedValue(undefined);
  meritMocks.getMeritLateSuggestions.mockResolvedValue([
    {
      employee_id: 'e1',
      employee_number: 'E001',
      full_name: 'Aina',
      department: 'Housekeeping',
      occurred_on: '2026-11-10',
      check_in_at: '2026-11-10T01:30:00Z',
      late_minutes: 30,
      already_recorded: false,
      suggested_item_id: 'item-late',
      suggested_points: -30,
    },
  ]);
  meritMocks.recordMeritEntry.mockResolvedValue({ id: 'entry-1' });

  payrollMocks.getAttendanceStagingPreview.mockResolvedValue([
    {
      employee_id: 'e2',
      employee_number: 'E002',
      full_name: 'Bala',
      department: 'Kitchen',
      basic_salary_sen: 260000,
      absent_dates: ['2026-11-12'],
      absent_days: 1,
      daily_rate_sen: 10000,
      suggested_deduction_sen: 10000,
      already_staged: false,
    },
  ]);
  payrollMocks.applyAttendanceStaging.mockResolvedValue({
    staged_count: 1,
    skipped_count: 0,
    total_deduction_sen: 10000,
  });

  reportsMocks.getReportPeriods.mockResolvedValue({
    default_year: 2026,
    default_month: 11,
    payroll_years: [2026],
    payroll_months: [{ year: 2026, months: [11] }],
    leave_years: [2026],
    claims_years: [2026],
    ea_form_years: [2026],
  });
  reportsMocks.getPayrollSummary.mockResolvedValue([]);
  reportsMocks.getPayrollByDepartment.mockResolvedValue([]);
  reportsMocks.getStatutoryReport.mockResolvedValue([]);
  reportsMocks.getHrdfSummary.mockResolvedValue({
    year: 2026,
    month: 11,
    hrdf_enabled: true,
    hrdf_number: 'HRDF-8899',
    rate_percent: '1',
    eligible_employee_count: 3,
    total_liable_wages: 1200000,
    total_levy: 12000,
    employees: [],
  });
  reportsMocks.downloadStatutoryExport.mockResolvedValue(undefined);
  reportsMocks.getStatutoryPreflight.mockResolvedValue({
    year: 2026,
    month: 11,
    employee_count: 3,
    ready: true,
    error_count: 0,
    warning_count: 0,
    issues: [],
  });
  reportsMocks.listCp22Queue.mockResolvedValue([]);

  employeeMocks.getFinalSettlementPreview.mockResolvedValue({
    employee_id: 'e3',
    employee_number: 'E003',
    full_name: 'Celine',
    date_joined: '2024-01-01',
    resignation_date: '2026-11-15',
    is_what_if: false,
    basic_salary_sen: 260000,
    worked_days_in_final_month: 15,
    days_in_final_month: 30,
    prorated_salary_sen: 130000,
    unused_annual_leave_days: '4',
    daily_orp_sen: 10000,
    leave_encashment_sen: 40000,
    pending_earnings_sen: 0,
    pending_deductions_sen: 0,
    estimated_gross_settlement_sen: 170000,
    checklist: {
      has_resignation_date: true,
      cp22a_ready: true,
      has_open_attendance_session: false,
      active_device_count: 1,
      is_archived: false,
      encashment_already_staged: false,
    },
  });
  employeeMocks.stageFinalSettlementEncashment.mockResolvedValue({
    entry_id: 'staged-1',
    amount_sen: 40000,
    unused_annual_leave_days: '4',
    period_year: 2026,
    period_month: 11,
  });
});

describe('Milestone 5 operational multipliers UI', () => {
  it('supports Merit CSV export and 1-click Late Arrivals Assist recording', async () => {
    const user = userEvent.setup();
    renderWithProviders(<MeritPage />);

    const exportBtn = await screen.findByRole('button', { name: 'Export CSV' });
    await user.click(exportBtn);
    await waitFor(() => expect(meritMocks.exportMeritCsv).toHaveBeenCalledTimes(1));

    const assistBtn = screen.getByRole('button', { name: 'Late Arrivals Assist' });
    await user.click(assistBtn);

    expect(await screen.findByText(/30 min late/)).toBeInTheDocument();
    const recBtn = screen.getByRole('button', { name: 'Record' });
    await user.click(recBtn);

    await waitFor(() =>
      expect(meritMocks.recordMeritEntry).toHaveBeenCalledWith(
        expect.objectContaining({
          employee_id: 'e1',
          item_id: 'item-late',
          occurred_on: '2026-11-10',
          quantity: 30,
        }),
      ),
    );
  });

  it('loads and stages unexcused attendance absences in AttendanceStagingModal', async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    renderWithProviders(
      <AttendanceStagingModal open={true} onClose={onClose} year={2026} month={11} />,
    );

    expect(await screen.findByText('Bala')).toBeInTheDocument();
    expect(screen.getByText(/2026-11-12/)).toBeInTheDocument();

    const submitBtn = screen.getByRole('button', { name: 'Stage Selected (1)' });
    await user.click(submitBtn);

    await waitFor(() =>
      expect(payrollMocks.applyAttendanceStaging).toHaveBeenCalledWith({
        period_year: 2026,
        period_month: 11,
        employee_ids: ['e2'],
      }),
    );
    expect(onClose).toHaveBeenCalled();
  });

  it('shows HRDF levy summary banner and triggers HRDF e-TRiS export in ReportsPage', async () => {
    const user = userEvent.setup();
    renderWithProviders(<ReportsPage />, ['/reports?tab=statutory&year=2026&month=11']);

    expect(await screen.findByText(/HRDF-8899/)).toBeInTheDocument();
    expect(screen.getByText(/Liable Citizens: 3/)).toBeInTheDocument();

    const hrdfBtn = screen.getByRole('button', { name: 'HRDF (e-TRiS)' });
    await user.click(hrdfBtn);

    await waitFor(() =>
      expect(reportsMocks.downloadStatutoryExport).toHaveBeenCalledWith('hrdf', 2026, 11, 'etris'),
    );
  });

  it('renders Final Settlement calculation, checklist, and stages EA 1955 leave encashment', async () => {
    const user = userEvent.setup();
    renderWithProviders(
      <EmployeeOffboardingCard employeeId="e3" dateResigned="2026-11-15" canStage={true} />,
    );

    expect(await screen.findByText('CP22A cessation notice ready')).toBeInTheDocument();
    expect(screen.getByText(/15 of 30 days in final month/)).toBeInTheDocument();

    const stageBtn = screen.getByRole('button', { name: 'Stage Leave Encashment' });
    await user.click(stageBtn);

    await waitFor(() =>
      expect(employeeMocks.stageFinalSettlementEncashment).toHaveBeenCalledWith('e3'),
    );
  });
});
