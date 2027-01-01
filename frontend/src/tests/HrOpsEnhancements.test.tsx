import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReactElement } from 'react';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { PromptProvider } from '@/components/ui/PromptDialog';
import i18n from '@/i18n';
import type { LeaveType, PayrollGroup } from '@/types';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const leaveTypesMocks = vi.hoisted(() => ({
  getLeaveTypes: vi.fn(),
  createLeaveType: vi.fn(),
  updateLeaveType: vi.fn(),
  deleteLeaveType: vi.fn(),
}));
const payrollMocks = vi.hoisted(() => ({
  getPayrollGroups: vi.fn(),
  listPayrollGroups: vi.fn(),
  createPayrollGroup: vi.fn(),
  updatePayrollGroup: vi.fn(),
  deletePayrollGroup: vi.fn(),
}));
const dashboardMocks = vi.hoisted(() => ({
  getDashboardSummary: vi.fn(),
  getHrComplianceAlerts: vi.fn(),
}));
const reportsMocks = vi.hoisted(() => ({
  downloadCp22Form: vi.fn(),
  downloadCp22aForm: vi.fn(),
}));
const employeeMocks = vi.hoisted(() => ({
  listTp1Claims: vi.fn(),
  createTp1Claim: vi.fn(),
  deleteTp1Claim: vi.fn(),
  getTp1Catalog: vi.fn(),
  listCp38Directives: vi.fn(),
  createCp38Directive: vi.fn(),
  deactivateCp38Directive: vi.fn(),
  listTp3Records: vi.fn(),
  createTp3Record: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/leaveTypes', () => leaveTypesMocks);
vi.mock('@/api/payroll', () => payrollMocks);
vi.mock('@/api/dashboard', () => dashboardMocks);
vi.mock('@/api/reports', () => reportsMocks);
vi.mock('@/api/employees', () => employeeMocks);

import { LeaveTypesSection } from '@/pages/settings/LeaveTypesSection';
import { PayrollGroupsSection } from '@/pages/settings/PayrollGroupsSection';
import { EmployeeTaxRecordsSection } from '@/pages/employees/EmployeeTaxRecordsSection';
import { HrComplianceAlertsCard } from '@/pages/dashboard/HrComplianceAlertsCard';

function renderWithProviders(ui: ReactElement) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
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

const sampleSystemLeave: LeaveType = {
  id: 'lt-sys',
  company_id: 'comp-1',
  name: 'Annual Leave',
  description: 'Statutory annual leave',
  default_days: '14',
  is_paid: true,
  is_active: true,
  max_carry_forward: '5',
  carry_forward_expiry_months: 3,
  is_system: true,
};

const sampleCustomLeave: LeaveType = {
  id: 'lt-custom',
  company_id: 'comp-1',
  name: 'Study Leave',
  description: 'Exam prep days',
  default_days: '3',
  is_paid: true,
  is_active: true,
  max_carry_forward: '0',
  carry_forward_expiry_months: 0,
  is_system: false,
};

const sampleGroup: PayrollGroup = {
  id: 'pg-1',
  company_id: 'comp-1',
  name: 'Monthly Staff',
  description: 'Regular salaried staff',
  cutoff_day: 25,
  payment_day: 28,
  is_active: true,
};

beforeEach(async () => {
  await i18n.changeLanguage('en');
  vi.clearAllMocks();
  authMocks.useAuth.mockReturnValue({
    user: userWithRoles(['super_admin']),
    isAuthenticated: true,
    isLoading: false,
  });
  leaveTypesMocks.getLeaveTypes.mockResolvedValue([sampleSystemLeave, sampleCustomLeave]);
  leaveTypesMocks.createLeaveType.mockResolvedValue(sampleCustomLeave);
  leaveTypesMocks.updateLeaveType.mockResolvedValue(sampleSystemLeave);
  leaveTypesMocks.deleteLeaveType.mockResolvedValue({ deleted: false, deactivated: true });

  payrollMocks.getPayrollGroups.mockResolvedValue([sampleGroup]);
  payrollMocks.listPayrollGroups.mockResolvedValue([sampleGroup]);
  payrollMocks.createPayrollGroup.mockResolvedValue({
    ...sampleGroup,
    id: 'pg-2',
    name: 'Part-Time Weekly',
    cutoff_day: 15,
    payment_day: 20,
  });
  payrollMocks.updatePayrollGroup.mockResolvedValue({
    ...sampleGroup,
    payment_day: 30,
  });
  payrollMocks.deletePayrollGroup.mockResolvedValue({ deleted: true, deactivated: false });

  employeeMocks.listTp1Claims.mockResolvedValue([]);
  employeeMocks.getTp1Catalog.mockResolvedValue([]);
  employeeMocks.listCp38Directives.mockResolvedValue([]);
  employeeMocks.listTp3Records.mockResolvedValue([]);
  reportsMocks.downloadCp22Form.mockResolvedValue(undefined);
  reportsMocks.downloadCp22aForm.mockResolvedValue(undefined);

  dashboardMocks.getHrComplianceAlerts.mockResolvedValue({
    window_days: 30,
    ending_probations: [
      {
        employee_id: 'emp-1',
        employee_number: 'E001',
        full_name: 'Aina Zulkifli',
        department: 'Engineering',
        designation: 'Software Engineer',
        date_joined: '2026-06-01',
        probation_end: '2026-12-10',
        days_remaining: 5,
      },
    ],
    expiring_documents: [
      {
        id: 'doc-1',
        employee_id: 'emp-1',
        employee_name: 'Aina Zulkifli',
        title: 'Employment Pass',
        category: 'immigration',
        expiry_date: '2026-12-03',
        days_remaining: -2,
      },
    ],
  });
});

describe('LeaveTypesSection', () => {
  it('lists system and custom types, locks system rename/delete, and creates/deactivates custom types', async () => {
    const user = userEvent.setup();
    renderWithProviders(<LeaveTypesSection />);

    expect(await screen.findByText('Annual Leave')).toBeInTheDocument();
    expect(screen.getByText('Study Leave')).toBeInTheDocument();
    expect(screen.getByText('System')).toBeInTheDocument();

    // Only the non-system row exposes a Delete button.
    const deleteButtons = screen.getAllByRole('button', { name: /Delete/i });
    expect(deleteButtons).toHaveLength(1);

    // Editing a system leave type locks its name input.
    const editButtons = screen.getAllByRole('button', { name: /Edit/i });
    await user.click(editButtons[0]);
    const nameInput = await screen.findByLabelText(/Leave Type Name/i);
    expect(nameInput).toBeDisabled();
    await user.click(screen.getByRole('button', { name: /Cancel/i }));

    // Create a custom leave type.
    await user.click(screen.getByRole('button', { name: /Add Leave Type/i }));
    await user.type(await screen.findByLabelText(/Leave Type Name/i), 'Paternity Leave');
    await user.click(screen.getByRole('button', { name: /^Save$/i }));

    await waitFor(() =>
      expect(leaveTypesMocks.createLeaveType).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'Paternity Leave',
          default_days: '14',
          is_paid: true,
        }),
      ),
    );

    // Deactivate referenced custom type via Delete -> Confirm.
    await user.click(deleteButtons[0]);
    expect(await screen.findByText(/Remove "Study Leave"/i)).toBeInTheDocument();
    const confirmBtns = screen.getAllByRole('button', { name: /^Delete$/i });
    await user.click(confirmBtns[confirmBtns.length - 1]);

    await waitFor(() =>
      expect(leaveTypesMocks.deleteLeaveType).toHaveBeenCalledWith('lt-custom'),
    );
    expect(
      await screen.findByText('Leave type deactivated because existing records reference it'),
    ).toBeInTheDocument();
  });
});

describe('PayrollGroupsSection', () => {
  it('lists, creates, and removes payroll groups', async () => {
    const user = userEvent.setup();
    renderWithProviders(<PayrollGroupsSection />);

    expect(await screen.findByText('Monthly Staff')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: /Add Payroll Group/i }));
    await user.type(await screen.findByLabelText(/Group Name/i), 'Part-Time Weekly');
    await user.click(screen.getByRole('button', { name: /^Save$/i }));

    await waitFor(() =>
      expect(payrollMocks.createPayrollGroup).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'Part-Time Weekly',
          cutoff_day: 25,
          payment_day: 28,
        }),
      ),
    );

    await user.click(screen.getByRole('button', { name: /Delete/i }));
    expect(await screen.findByText(/Remove "Monthly Staff"/i)).toBeInTheDocument();
    const confirmBtns = screen.getAllByRole('button', { name: /^Delete$/i });
    await user.click(confirmBtns[confirmBtns.length - 1]);

    await waitFor(() => expect(payrollMocks.deletePayrollGroup).toHaveBeenCalledWith('pg-1'));
    expect(await screen.findByText('Payroll group deleted')).toBeInTheDocument();
  });
});

describe('EmployeeTaxRecordsSection CP22 & CP22A', () => {
  it('disables CP22A without resignation date and triggers both downloads when permitted', async () => {
    const user = userEvent.setup();
    const { rerender } = renderWithProviders(
      <EmployeeTaxRecordsSection employeeId="emp-1" canEdit={true} canExportStatutory={true} />,
    );

    const cp22Btn = await screen.findByRole('button', { name: /Form CP22$/i });
    const cp22aBtn = screen.getByRole('button', { name: /Form CP22A/i });
    expect(cp22Btn).toBeEnabled();
    expect(cp22aBtn).toBeDisabled();

    await user.click(cp22Btn);
    await waitFor(() => expect(reportsMocks.downloadCp22Form).toHaveBeenCalledWith('emp-1'));

    rerender(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <MemoryRouter>
          <ToastProvider>
            <ConfirmProvider>
              <PromptProvider>
                <EmployeeTaxRecordsSection
                  employeeId="emp-1"
                  canEdit={true}
                  canExportStatutory={true}
                  dateResigned="2026-12-31"
                />
              </PromptProvider>
            </ConfirmProvider>
          </ToastProvider>
        </MemoryRouter>
      </QueryClientProvider>,
    );

    const enabledCp22a = await screen.findByRole('button', { name: /Form CP22A/i });
    expect(enabledCp22a).toBeEnabled();
    await user.click(enabledCp22a);
    await waitFor(() =>
      // CP22A defaults to the year of resignation (fixture: 2026-12-31).
      expect(reportsMocks.downloadCp22aForm).toHaveBeenCalledWith('emp-1', 2026),
    );
  });
});

describe('HrComplianceAlertsCard', () => {
  it('renders ending probations and expiring documents, and all-clear state when empty', async () => {
    renderWithProviders(<HrComplianceAlertsCard />);

    expect(await screen.findByText('HR Compliance Alerts')).toBeInTheDocument();
    expect(await screen.findByText('Ending Probations (1)')).toBeInTheDocument();
    expect(screen.getByText('Expiring Documents (1)')).toBeInTheDocument();
    expect(screen.getAllByText(/Aina Zulkifli/).length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('Employment Pass')).toBeInTheDocument();
    expect(screen.getByText('5d left')).toBeInTheDocument();
    expect(screen.getByText('2d overdue')).toBeInTheDocument();

    dashboardMocks.getHrComplianceAlerts.mockResolvedValueOnce({
      window_days: 30,
      ending_probations: [],
      expiring_documents: [],
    });
    renderWithProviders(<HrComplianceAlertsCard />);
    expect(await screen.findByText('All clear')).toBeInTheDocument();
  });
});
