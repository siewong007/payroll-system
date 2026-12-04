import { createRef } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PayrollItemSummary } from '@/types';
import type { PermissionMatrix } from '@/api/permissions';

const mocks = vi.hoisted(() => ({
  useAuth: vi.fn(),
  matrix: vi.fn(),
  listCompanies: vi.fn(),
  getPendingApprovalCounts: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: mocks.useAuth }));
vi.mock('@/api/permissions', () => ({
  permissionsApi: { matrix: mocks.matrix },
}));
vi.mock('@/api/admin', () => ({
  listCompanies: mocks.listCompanies,
  getMyCompanies: vi.fn().mockResolvedValue([]),
}));
vi.mock('@/api/approvals', () => ({
  getPendingApprovalCounts: mocks.getPendingApprovalCounts,
}));
vi.mock('@/components/security/ChangePasswordCard', () => ({
  ChangePasswordCard: () => <div data-testid="mobile-change-password" />,
}));
vi.mock('@/components/security/TwoFactorSetup', () => ({
  TwoFactorSetup: () => <div data-testid="mobile-2fa" />,
}));
vi.mock('@/components/security/PasskeyManagement', () => ({
  PasskeyManagement: () => <div data-testid="mobile-passkeys" />,
}));
vi.mock('@/components/security/LinkedAccounts', () => ({
  LinkedAccounts: () => <div data-testid="mobile-linked" />,
}));
vi.mock('@/components/security/SessionManagement', () => ({
  SessionManagement: () => <div data-testid="mobile-sessions" />,
}));
vi.mock('@/components/pwa/AppInstallCard', () => ({
  AppInstallCard: () => <div data-testid="mobile-install" />,
}));
vi.mock('@/components/pwa/NotificationActivationCard', () => ({
  NotificationActivationCard: () => <div data-testid="mobile-notifications" />,
}));

import { DataTable, type Column } from '@/components/ui/DataTable';
import { Modal } from '@/components/ui/Modal';
import { Sidebar } from '@/components/layout/Sidebar';
import { PayrollDetailsTable } from '@/pages/payroll/PayrollDetailsTable';
import { RoleManagement } from '@/pages/admin/RoleManagement';
import { AccountSecurityPage } from '@/pages/settings/AccountSecurityPage';
import { BackupPage } from '@/pages/backup/BackupPage';

function stubMobileViewport() {
  vi.stubGlobal(
    'matchMedia',
    vi.fn().mockImplementation((query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  );
}

function withProviders(ui: React.ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Mobile UX flows (matchMedia => false)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    stubMobileViewport();
    mocks.useAuth.mockReturnValue({
      user: {
        id: 'user-1',
        email: 'admin@example.com',
        full_name: 'Admin User',
        roles: ['super_admin'],
        permissions: ['view_employees', 'view_payroll', 'manage_users', 'manage_backups'],
        company_id: 'company-1',
        employee_id: null,
      },
      logout: vi.fn(),
    });
    mocks.listCompanies.mockResolvedValue([{ id: 'company-1', name: 'Alpha Sdn Bhd' }]);
    mocks.getPendingApprovalCounts.mockResolvedValue({
      pending_leave: 0,
      pending_claims: 0,
      pending_overtime: 0,
      total: 0,
    });
  });

  afterEach(() => {
    document.body.style.overflow = '';
    vi.unstubAllGlobals();
  });

  it('DataTable hides hideOnMobile columns, renders footer actions, and opens summary modal on tap', async () => {
    const user = userEvent.setup();
    interface Row {
      id: string;
      name: string;
      joined: string;
      role: string;
    }
    const columns: Column<Row>[] = [
      { key: 'name', header: 'Name', primary: true, render: (r) => r.name },
      { key: 'joined', header: 'Joined Date', hideOnMobile: true, render: (r) => r.joined },
      { key: 'role', header: 'Role', render: (r) => r.role },
    ];
    const onRowAction = vi.fn();

    render(
      <DataTable
        columns={columns}
        data={[{ id: '1', name: 'Nurul Aina', joined: '2024-01-15', role: 'HR Lead' }]}
        mobileActionsLayout="footer"
        renderActions={(row) => (
          <button type="button" onClick={() => onRowAction(row.id)}>
            Quick Action
          </button>
        )}
      />,
    );

    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.getByText('Nurul Aina')).toBeInTheDocument();
    expect(screen.getByText('HR Lead')).toBeInTheDocument();
    expect(screen.queryByText('2024-01-15')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Quick Action' }));
    expect(onRowAction).toHaveBeenCalledWith('1');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    await user.click(screen.getByText('Nurul Aina'));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('2024-01-15')).toBeInTheDocument();
  });

  it('Modal renders bottom-sheet mobile classes and triggers onClose on Escape', () => {
    const onClose = vi.fn();
    render(
      <Modal open onClose={onClose} title="Mobile Dialog">
        <p>Sheet content</p>
      </Modal>,
    );

    const dialog = screen.getByRole('dialog');
    expect(dialog.className).toContain('rounded-t-xl');
    expect(dialog.className).toContain('max-h-[95dvh]');

    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('Sidebar drawer closes on Escape and restores document body scroll on unmount', () => {
    const onClose = vi.fn();
    const { unmount } = withProviders(<Sidebar open onClose={onClose} />);

    expect(document.body.style.overflow).toBe('hidden');
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);

    unmount();
    expect(document.body.style.overflow).toBe('');
  });

  it('PayrollDetailsTable renders stacked cards instead of table on phone and triggers inline PCB edit', async () => {
    const user = userEvent.setup();
    const onStartEditPcb = vi.fn();
    const item: PayrollItemSummary = {
      employee_id: 'emp-1',
      employee_name: 'Farid Kamil',
      employee_number: 'E101',
      basic_salary: 500000,
      total_allowances: 20000,
      total_overtime: 0,
      total_claims: 0,
      gross_salary: 520000,
      total_deductions: 60000,
      net_salary: 460000,
      epf_employee: 55000,
      socso_employee: 2500,
      eis_employee: 1000,
      lindung_24h_employee: 0,
      pcb_amount: 1500,
      cp38_amount: 0,
    };

    render(
      <PayrollDetailsTable
        items={[item]}
        canEditPcb
        pcbError=""
        editingPcbEmployeeId={null}
        pcbInputRef={createRef<HTMLInputElement>()}
        pcbInput=""
        setPcbInput={vi.fn()}
        updatePcbPending={false}
        onSelectEmployee={vi.fn()}
        onStartEditPcb={onStartEditPcb}
        onSavePcb={vi.fn()}
        onCancelEditPcb={vi.fn()}
      />,
    );

    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.getByText('Farid Kamil')).toBeInTheDocument();

    const editBtn = screen.getByRole('button', { name: 'Edit PCB' });
    await user.click(editBtn);
    expect(onStartEditPcb).toHaveBeenCalledWith('emp-1', 1500);
  });

  it('RoleManagement renders mobile role pills and vertical permission checklist instead of cross-role table', async () => {
    const user = userEvent.setup();
    const matrix: PermissionMatrix = {
      permissions: [
        { key: 'view_employees', label: 'View Employees', group: 'Employees' },
        { key: 'view_payroll', label: 'View Payroll', group: 'Payroll' },
      ],
      roles: [
        { key: 'super_admin', permissions: ['view_employees', 'view_payroll'] },
        { key: 'hr_manager', permissions: ['view_employees'] },
      ],
    };
    mocks.matrix.mockResolvedValue(matrix);

    withProviders(<RoleManagement />);

    expect(await screen.findByText('View employees')).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();

    const hrButton = screen.getByRole('button', { name: 'HR Manager' });
    await user.click(hrButton);
    expect(hrButton).toHaveAttribute('aria-pressed', 'true');
  });

  it('AccountSecurityPage uses 3-tab mobile switcher to toggle Security, Sessions, and App panels', async () => {
    const user = userEvent.setup();
    withProviders(<AccountSecurityPage />);

    expect(screen.getByTestId('mobile-change-password')).toBeInTheDocument();
    expect(screen.queryByTestId('mobile-sessions')).not.toBeInTheDocument();
    expect(screen.queryByTestId('mobile-install')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Sessions' }));
    expect(screen.getByTestId('mobile-sessions')).toBeInTheDocument();
    expect(screen.queryByTestId('mobile-change-password')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'App & Alerts' }));
    expect(screen.getByTestId('mobile-install')).toBeInTheDocument();
    expect(screen.queryByTestId('mobile-sessions')).not.toBeInTheDocument();
  });

  it('BackupPage uses Export/Import tab switcher on phone to keep single active task in view', async () => {
    const user = userEvent.setup();
    withProviders(<BackupPage />);

    expect(screen.getByRole('heading', { name: 'Export Company Data' })).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Import / Restore Data' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Import / Restore Data' }));
    expect(screen.getByRole('heading', { name: 'Import / Restore Data' })).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Export Company Data' })).not.toBeInTheDocument();
  });
});
