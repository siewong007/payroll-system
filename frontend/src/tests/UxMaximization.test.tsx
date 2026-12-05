import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DashboardSummary } from '@/types';
import { userWithRoles } from './support/permissions';

const mocks = vi.hoisted(() => ({
  useAuth: vi.fn(),
  getDashboardSummary: vi.fn(),
  getHrComplianceAlerts: vi.fn(),
  getEmployees: vi.fn(),
  getNotifications: vi.fn(),
  markAllRead: vi.fn(),
  markAsRead: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: mocks.useAuth }));
vi.mock('@/api/dashboard', () => ({
  getDashboardSummary: mocks.getDashboardSummary,
  getHrComplianceAlerts: mocks.getHrComplianceAlerts,
}));
vi.mock('@/api/employees', () => ({
  getEmployees: mocks.getEmployees,
  deleteEmployee: vi.fn(),
}));
vi.mock('@/api/notifications', () => ({
  getNotifications: mocks.getNotifications,
  getNotificationCount: vi.fn().mockResolvedValue({ unread: 2, total: 2 }),
  markAllRead: mocks.markAllRead,
  markAsRead: mocks.markAsRead,
}));

import { ThemeProvider } from '@/context/ThemeProvider';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { CopyButton } from '@/components/ui/CopyButton';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { KeyboardShortcutsModal } from '@/components/ui/KeyboardShortcutsModal';
import { AuthLayout } from '@/components/layout/AuthLayout';
import { NotificationPopover } from '@/components/layout/NotificationPopover';
import { useGlobalShortcuts } from '@/hooks/useGlobalShortcuts';
import { useToast } from '@/lib/toast';
import { DashboardPage } from '@/pages/dashboard/DashboardPage';
import { EmployeeList } from '@/pages/employees/EmployeeList';

const originalMatchMedia = window.matchMedia;

function setDesktopMatchMedia(matches = true) {
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: query.includes('prefers-color-scheme') ? false : matches,
    media: query,
    onchange: null,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }));
}

const sampleSummary: DashboardSummary = {
  total_employees: 42,
  active_employees: 38,
  last_payroll_period: '2026-11',
  last_payroll_total_net: 18_540_000,
  last_payroll_total_gross: 21_200_000,
  last_payroll_employee_count: 38,
  ytd_total_gross: 210_000_000,
  ytd_total_epf_employer: 25_200_000,
  ytd_total_socso_employer: 3_100_000,
  ytd_total_eis_employer: 420_000,
  departments: [
    { department: 'Engineering', count: 20 },
    { department: 'Unassigned', count: 5 },
  ],
  needs_attention: {
    window_days: 7,
    late_count: 0,
    absent_count: 0,
    open_session_count: 0,
    outside_geofence_count: 0,
    manual_entry_count: 0,
    pending_leave: 0,
    pending_claims: 0,
    pending_overtime: 0,
    all_clear: true,
  },
};

function renderWithProviders(ui: React.ReactElement, initialEntry = '/') {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <ThemeProvider>
        <ToastProvider>
          <ConfirmProvider>
            <MemoryRouter initialEntries={[initialEntry]}>{ui}</MemoryRouter>
          </ConfirmProvider>
        </ToastProvider>
      </ThemeProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  setDesktopMatchMedia(true);
  document.documentElement.classList.remove('dark');
  localStorage.removeItem('payroll-appearance');
  mocks.getHrComplianceAlerts.mockResolvedValue({
    window_days: 30,
    expiring_documents: [],
    ending_probations: [],
  });
  mocks.useAuth.mockReturnValue({
    user: userWithRoles(['admin', 'payroll_admin']),
    isAuthenticated: true,
    isLoading: false,
  });
});

afterEach(() => {
  window.matchMedia = originalMatchMedia;
  document.documentElement.classList.remove('dark');
  localStorage.removeItem('payroll-appearance');
});

describe('Flagship UX Maximization features', () => {
  it('supports Toast action buttons and renders auto-dismiss progress bar', async () => {
    const user = userEvent.setup();
    const onUndo = vi.fn();

    function ActionToastHarness() {
      const t = useToast();
      return (
        <button
          type="button"
          onClick={() =>
            t.push({
              tone: 'success',
              message: 'Employee archived',
              durationMs: 4000,
              action: { label: 'Undo', onClick: onUndo },
            })
          }
        >
          Archive
        </button>
      );
    }

    renderWithProviders(<ActionToastHarness />);
    await user.click(screen.getByRole('button', { name: 'Archive' }));

    const toastEl = await screen.findByRole('status');
    expect(toastEl).toHaveTextContent('Employee archived');
    expect(toastEl.querySelector('.animate-toast-countdown')).not.toBeNull();

    await user.click(within(toastEl).getByRole('button', { name: 'Undo' }));
    expect(onUndo).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByText('Employee archived')).not.toBeInTheDocument());
  });

  it('CopyButton copies text to clipboard and switches to copied feedback', async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue(undefined);

    renderWithProviders(<CopyButton value="920101-14-5678" label="NRIC" />);

    const btn = screen.getByRole('button', { name: 'Copy NRIC' });
    await user.click(btn);

    expect(writeText).toHaveBeenCalledWith('920101-14-5678');
    expect(await screen.findByRole('button', { name: 'Copied' })).toBeInTheDocument();
  });

  it('AuthLayout lets unauthenticated users toggle light/dark appearance', async () => {
    const user = userEvent.setup();
    renderWithProviders(
      <AuthLayout>
        <div>Sign in card</div>
      </AuthLayout>,
      '/login',
    );

    expect(document.documentElement.classList.contains('dark')).toBe(false);
    await user.click(screen.getByRole('button', { name: 'Toggle light or dark mode' }));
    expect(document.documentElement.classList.contains('dark')).toBe(true);
  });

  it('KeyboardShortcutsModal opens on "?" and closes on Escape', async () => {
    const user = userEvent.setup();

    function ShortcutHarness() {
      useGlobalShortcuts(true);
      return (
        <>
          <div>Workspace</div>
          <KeyboardShortcutsModal />
        </>
      );
    }

    renderWithProviders(<ShortcutHarness />);

    await user.keyboard('?');
    const dialog = await screen.findByRole('dialog', { name: 'Keyboard Shortcuts' });
    expect(within(dialog).getByText('Open quick navigation')).toBeInTheDocument();
    expect(within(dialog).getByText('Dashboard')).toBeInTheDocument();

    await user.keyboard('{Escape}');
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: 'Keyboard Shortcuts' })).not.toBeInTheDocument(),
    );
  });

  it('DashboardPage KPI cards and departments link to drill-down filtered routes', async () => {
    mocks.getDashboardSummary.mockResolvedValue(sampleSummary);
    renderWithProviders(
      <Routes>
        <Route path="/dashboard" element={<DashboardPage />} />
      </Routes>,
      '/dashboard',
    );

    const activeCardText = await screen.findByText('Active Employees');
    expect(activeCardText.closest('a')).toHaveAttribute('href', '/employees?status=active');

    const latestPayrollText = screen.getByText('Latest Net Payroll');
    expect(latestPayrollText.closest('a')).toHaveAttribute('href', '/payroll');

    const engRow = screen.getByText('Engineering');
    expect(engRow.closest('a')).toHaveAttribute('href', '/employees?department=Engineering');
  });

  it('EmployeeList initializes status and department filters from URL and clears them cleanly', async () => {
    const user = userEvent.setup();
    mocks.getEmployees.mockResolvedValue({
      data: [
        {
          id: 'emp-1',
          employee_number: 'EMP-001',
          full_name: 'Aina Zulkifli',
          department: 'Engineering',
          designation: 'Software Engineer',
          date_joined: '2024-01-15',
          basic_salary: 600000,
          is_active: true,
          archived_at: null,
        },
      ],
      total: 1,
    });

    renderWithProviders(<EmployeeList />, '/employees?department=Engineering&status=active');

    await waitFor(() =>
      expect(mocks.getEmployees).toHaveBeenCalledWith(
        expect.objectContaining({
          department: 'Engineering',
          is_active: true,
          page: 1,
          per_page: 20,
        }),
      ),
    );

    expect(await screen.findByText('1 employees')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Department: Engineering/i })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Clear filters' }));
    await waitFor(() =>
      expect(mocks.getEmployees).toHaveBeenLastCalledWith({
        search: undefined,
        department: undefined,
        is_active: undefined,
        page: 1,
        per_page: 20,
      }),
    );
  });

  it('NotificationPopover keeps Bell as an accessible link and opens preview on desktop click', async () => {
    const user = userEvent.setup();
    mocks.getNotifications.mockResolvedValue([
      {
        id: 'notif-1',
        user_id: 'u-1',
        company_id: 'c-1',
        notification_type: 'leave_submitted',
        title: 'Leave request submitted',
        message: 'Farid requested 2 days annual leave',
        entity_type: 'leave',
        entity_id: 'l-1',
        is_read: false,
        read_at: null,
        created_at: '2026-12-01T08:00:00Z',
      },
    ]);
    mocks.markAllRead.mockResolvedValue({});

    renderWithProviders(
      <NotificationPopover
        notificationsHref="/notifications"
        unreadCount={2}
        isOnNotificationsRoute={false}
      />,
    );

    const bell = screen.getByRole('link', { name: 'Notifications' });
    expect(bell).toHaveAttribute('href', '/notifications');

    await user.click(bell);
    const dialog = await screen.findByRole('dialog', { name: 'Notifications' });
    expect(within(dialog).getByText('Leave request submitted')).toBeInTheDocument();
    expect(within(dialog).getByRole('link', { name: 'View all notifications' })).toHaveAttribute(
      'href',
      '/notifications',
    );

    await user.click(within(dialog).getByRole('button', { name: 'Mark all read' }));
    await waitFor(() => expect(mocks.markAllRead).toHaveBeenCalledOnce());
  });

  it('DataTable renders fetching progress bar and highlights selected rows', () => {
    interface Row {
      id: string;
      name: string;
    }
    const cols: Column<Row>[] = [{ key: 'name', header: 'Name', render: (r) => r.name }];
    const { container } = render(
      <DataTable
        columns={cols}
        data={[{ id: 'r-1', name: 'Amirul' }]}
        isFetching
        selectable
        selectedRowKeys={['r-1']}
        onSelectedRowKeysChange={vi.fn()}
      />,
    );

    expect(container.querySelector('.animate-top-progress')).not.toBeNull();
    const row = screen.getByText('Amirul').closest('tr');
    expect(row?.className).toContain('bg-[var(--accent-soft)]');
  });
});
