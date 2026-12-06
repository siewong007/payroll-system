import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReactElement } from 'react';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { PromptProvider } from '@/components/ui/PromptDialog';
import i18n, { i18nReady } from '@/i18n';
import { formatNotification } from '@/lib/notifications';
import type { Employee } from '@/types';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const payrollMocks = vi.hoisted(() => ({
  getPayrollGroups: vi.fn(),
  getPayrollEntries: vi.fn(),
  previewPayroll: vi.fn(),
  processPayroll: vi.fn(),
  createPayrollEntry: vi.fn(),
  updatePayrollEntry: vi.fn(),
  deletePayrollEntry: vi.fn(),
}));
const employeesMocks = vi.hoisted(() => ({
  getEmployees: vi.fn(),
}));
const payComponentsMocks = vi.hoisted(() => ({
  getPayComponents: vi.fn(),
}));
const attendanceMocks = vi.hoisted(() => ({
  getCurrentBreaks: vi.fn(),
  startBreak: vi.fn(),
  endBreak: vi.fn(),
}));
const portalMocks = vi.hoisted(() => ({
  listMyProfileChangeRequests: vi.fn(),
  createMyProfileChangeRequest: vi.fn(),
  cancelMyProfileChangeRequest: vi.fn(),
}));
const permissionsMocks = vi.hoisted(() => ({
  permissionsApi: {
    matrix: vi.fn(),
  },
}));
const userGroupsMocks = vi.hoisted(() => ({
  userGroupsApi: {
    list: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    remove: vi.fn(),
  },
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/payroll', () => payrollMocks);
vi.mock('@/api/employees', () => employeesMocks);
vi.mock('@/api/payComponents', () => payComponentsMocks);
vi.mock('@/api/jobs', () => ({ getJob: vi.fn() }));
vi.mock('@/api/attendance', () => attendanceMocks);
vi.mock('@/api/portal', () => portalMocks);
vi.mock('@/api/permissions', () => permissionsMocks);
vi.mock('@/api/userGroups', () => userGroupsMocks);

import { GeofenceMapPicker } from '@/components/attendance/GeofenceMapPicker';
import { PortalBreakCard } from '@/components/portal/PortalBreakCard';
import { ProfileChangeRequestsCard } from '@/components/portal/ProfileChangeRequestsCard';
import { UserGroups } from '@/pages/admin/UserGroups';
import { PayrollProcess } from '@/pages/payroll/PayrollProcess';

function renderWithProviders(ui: ReactElement) {
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <MemoryRouter>
      <QueryClientProvider client={qc}>
        <ToastProvider>
          <ConfirmProvider>
            <PromptProvider>{ui}</PromptProvider>
          </ConfirmProvider>
        </ToastProvider>
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

beforeEach(async () => {
  await i18nReady;
  await i18n.changeLanguage('en');
  vi.clearAllMocks();
});

describe('Wave 5 Enterprise UI', () => {
  it('formats structured i18n notifications and falls back for legacy messages', () => {
    const t = i18n.t.bind(i18n);

    const structured = formatNotification(
      {
        title: 'Fallback title',
        message: 'Fallback body',
        template_key: 'shifts.swap_requested',
        params_json: {
          requester: 'Aisyah',
          requester_date: '2026-12-15',
          target_date: '2026-12-16',
        },
      },
      t,
    );
    expect(structured.title).toBe('Shift Swap Request');
    expect(structured.message).toContain('Aisyah');
    expect(structured.message).toContain('2026-12-15');
    expect(structured.message).toContain('2026-12-16');

    const legacy = formatNotification(
      {
        title: 'Legacy Notice',
        message: 'Raw stored body',
        template_key: null,
        params_json: null,
      },
      t,
    );
    expect(legacy).toEqual({ title: 'Legacy Notice', message: 'Raw stored body' });
  });

  it('supports clicking, zooming, and sliding radius on GeofenceMapPicker', () => {
    const onChange = vi.fn();
    const onRadiusChange = vi.fn();

    render(
      <GeofenceMapPicker
        latitude={3.139}
        longitude={101.6869}
        radiusMeters={200}
        onChange={onChange}
        onRadiusChange={onRadiusChange}
      />,
    );

    const svg = screen.getByRole('application', {
      name: /Interactive coordinate map for office geofence location/i,
    });
    vi.spyOn(svg, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 480,
      height: 260,
      right: 480,
      bottom: 260,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    fireEvent.pointerDown(svg, { clientX: 300, clientY: 90 });
    expect(onChange).toHaveBeenCalledTimes(1);
    const [lat, lng] = onChange.mock.calls[0] as [number, number];
    expect(lat).not.toBe(3.139);
    expect(lng).not.toBe(101.6869);

    fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
    const slider = screen.getByRole('slider', { name: 'Radius (meters)' });
    fireEvent.change(slider, { target: { value: '350' } });
    expect(onRadiusChange).toHaveBeenCalledWith(350);
  });

  it('shows off-cycle notice, filters employees, and passes run_type + employee_ids on preview', async () => {
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['payroll_admin']) });
    payrollMocks.getPayrollGroups.mockResolvedValue([
      {
        id: 'grp-1',
        name: 'Monthly HQ',
        cutoff_day: 25,
        payment_day: 28,
      },
    ]);
    payrollMocks.getPayrollEntries.mockResolvedValue([]);
    payComponentsMocks.getPayComponents.mockResolvedValue([]);
    employeesMocks.getEmployees.mockResolvedValue({
      data: [
        {
          id: 'emp-1',
          employee_number: 'E001',
          full_name: 'Farid Ali',
          payroll_group_id: 'grp-1',
        },
        {
          id: 'emp-2',
          employee_number: 'E002',
          full_name: 'Mei Ling',
          payroll_group_id: 'grp-1',
        },
      ],
      total: 2,
    });
    payrollMocks.previewPayroll.mockResolvedValue({
      payroll_group_id: 'grp-1',
      period_year: 2026,
      period_month: 12,
      tax_year: 2026,
      contribution_year: 2026,
      contribution_month: 12,
      period_start: '2026-12-01',
      period_end: '2026-12-31',
      pay_date: '2026-12-28',
      run_type: 'off_cycle',
      run_sequence: 2,
      employee_count: 1,
      payable_count: 1,
      total_gross: 0,
      total_net: 0,
      total_employer_cost: 0,
      total_epf_employee: 0,
      total_epf_employer: 0,
      total_socso_employee: 0,
      total_socso_employer: 0,
      total_eis_employee: 0,
      total_eis_employer: 0,
      total_lindung_24h_employee: 0,
      total_pcb: 0,
      total_cp38: 0,
      total_zakat: 0,
      can_process: true,
      blocking: [],
      warnings: [],
      employees: [],
    });

    const user = userEvent.setup();
    renderWithProviders(<PayrollProcess />);

    const groupSelect = await screen.findByLabelText(/Payroll Group/i);
    await screen.findByRole('option', { name: /Monthly HQ/i });
    await user.selectOptions(groupSelect, 'grp-1');

    const runTypeSelect = screen.getByLabelText(/Run Type/i);
    await user.selectOptions(runTypeSelect, 'off_cycle');

    expect(
      await screen.findByText(/Off-cycle, bonus, commission, and final-settlement runs/i),
    ).toBeVisible();
    const empCheckbox = await screen.findByRole('checkbox', { name: /Farid Ali/i });
    await user.click(empCheckbox);

    const reviewBtn = screen.getByRole('button', { name: /Review Payroll/i });
    await user.click(reviewBtn);

    await waitFor(() => {
      expect(payrollMocks.previewPayroll).toHaveBeenCalledTimes(1);
      expect(payrollMocks.previewPayroll.mock.calls[0]?.[0]).toEqual(
        expect.objectContaining({
          payroll_group_id: 'grp-1',
          run_type: 'off_cycle',
          employee_ids: ['emp-1'],
        }),
      );
    });
  });

  it('starts and ends breaks in PortalBreakCard', async () => {
    attendanceMocks.getCurrentBreaks.mockResolvedValue({
      attendance_record_id: 'att-1',
      open_break: null,
      breaks: [],
    });
    attendanceMocks.startBreak.mockResolvedValue({ id: 'brk-1' });
    attendanceMocks.endBreak.mockResolvedValue({ id: 'brk-1' });

    const user = userEvent.setup();
    const view = renderWithProviders(
      <PortalBreakCard hasOpenShift timeZone="Asia/Kuala_Lumpur" />,
    );

    const startBtn = await screen.findByRole('button', { name: 'Start Break' });
    await user.click(startBtn);
    await waitFor(() => {
      expect(attendanceMocks.startBreak).toHaveBeenCalledWith({
        break_type: 'lunch',
        notes: undefined,
      });
    });

    view.unmount();

    attendanceMocks.getCurrentBreaks.mockResolvedValue({
      attendance_record_id: 'att-1',
      open_break: {
        id: 'brk-1',
        break_type: 'lunch',
        started_at: new Date().toISOString(),
        ended_at: null,
        notes: null,
      },
      breaks: [],
    });

    renderWithProviders(<PortalBreakCard hasOpenShift timeZone="Asia/Kuala_Lumpur" />);

    const endBtn = await screen.findByRole('button', { name: 'End Break' });
    await user.click(endBtn);
    await waitFor(() => {
      expect(attendanceMocks.endBreak).toHaveBeenCalledTimes(1);
    });
  });

  it('submits a bank account change request and renders pending requests in ProfileChangeRequestsCard', async () => {
    portalMocks.listMyProfileChangeRequests.mockResolvedValue([
      {
        id: 'req-1',
        company_id: 'c-1',
        employee_id: 'e-1',
        request_type: 'bank_account',
        requested_payload: { bank_name: 'CIMB Bank' },
        reason: 'Switched main salary account',
        status: 'pending',
        review_notes: null,
        created_at: '2026-12-01T08:00:00Z',
        updated_at: '2026-12-01T08:00:00Z',
      },
    ]);
    portalMocks.createMyProfileChangeRequest.mockResolvedValue({ id: 'req-2' });

    const profile = {
      id: 'e-1',
      bank_name: 'Maybank',
      bank_account_number: '1122334455',
      bank_account_type: 'savings',
      phone: '0123456789',
      email: 'ali@example.com',
      address_line1: '1 Jalan Test',
      address_line2: null,
      city: 'KL',
      state: 'WP Kuala Lumpur',
      postcode: '50000',
      marital_status: 'single',
      working_spouse: false,
      num_children: 0,
      zakat_eligible: false,
      zakat_monthly_amount: 0,
      ptptn_monthly_amount: 0,
    } as unknown as Employee;

    const user = userEvent.setup();
    renderWithProviders(<ProfileChangeRequestsCard profile={profile} />);

    expect(await screen.findByText('Submitted Requests')).toBeVisible();
    const bankInput = screen.getByLabelText(/Bank Name/i);
    await user.clear(bankInput);
    await user.type(bankInput, 'Public Bank');

    const submitBtn = screen.getByRole('button', { name: 'Submit Change Request' });
    await user.click(submitBtn);

    await waitFor(() => {
      expect(portalMocks.createMyProfileChangeRequest).toHaveBeenCalledTimes(1);
      expect(portalMocks.createMyProfileChangeRequest.mock.calls[0]?.[0]).toEqual(
        expect.objectContaining({
          request_type: 'bank_account',
          payload: expect.objectContaining({
            bank_name: 'Public Bank',
            bank_account_number: '1122334455',
            bank_account_type: 'savings',
          }),
        }),
      );
    });
  });

  it('enforces monotonic manage_company_groups editing & hides non-delegable permissions for non-super_admin in UserGroups', async () => {
    const caller = {
      ...userWithRoles(['manager']),
      roles: ['manager'],
      permissions: ['manage_company_groups', 'view_employees'],
    };
    authMocks.useAuth.mockReturnValue({ user: caller });

    permissionsMocks.permissionsApi.matrix.mockResolvedValue({
      roles: [],
      permissions: [
        { key: 'view_employees', group: 'employees', label: 'View employees' },
        { key: 'view_payroll', group: 'payroll', label: 'View payroll' },
        { key: 'manage_company_groups', group: 'admin', label: 'Manage company groups' },
      ],
    });
    userGroupsMocks.userGroupsApi.list.mockResolvedValue([
      {
        id: 'grp-safe',
        company_id: 'c-1',
        name: 'People Readers',
        description: 'Within caller scope',
        is_active: true,
        permissions: ['view_employees'],
        member_count: 2,
        created_at: '2026-12-01T00:00:00Z',
        updated_at: '2026-12-01T00:00:00Z',
      },
      {
        id: 'grp-higher',
        company_id: 'c-1',
        name: 'Payroll Auditors',
        description: 'Includes view_payroll outside caller scope',
        is_active: true,
        permissions: ['view_employees', 'view_payroll'],
        member_count: 1,
        created_at: '2026-12-01T00:00:00Z',
        updated_at: '2026-12-01T00:00:00Z',
      },
    ]);

    const user = userEvent.setup();
    renderWithProviders(<UserGroups />);

    expect(await screen.findByText('People Readers')).toBeVisible();
    expect(screen.getByText('Payroll Auditors')).toBeVisible();

    // Monotonic check: People Readers can be edited/deleted; Payroll Auditors cannot.
    expect(screen.getByRole('button', { name: 'Edit People Readers' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Delete People Readers' })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Edit Payroll Auditors' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete Payroll Auditors' })).toBeNull();

    // Open New Group modal and check only monotonic delegable permissions appear.
    await user.click(screen.getByRole('button', { name: 'New group' }));
    expect(await screen.findByRole('checkbox', { name: /View employees/i })).toBeInTheDocument();
    expect(screen.queryByRole('checkbox', { name: /View payroll/i })).toBeNull();
    expect(screen.queryByRole('checkbox', { name: /Manage company groups/i })).toBeNull();
  });
});
