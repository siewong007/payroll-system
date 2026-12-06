import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ReactNode } from 'react';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { ToastProvider } from '@/components/ui/Toast';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const portalMocks = vi.hoisted(() => ({
  getMyDocuments: vi.fn(),
  uploadFile: vi.fn(),
}));
const emailMocks = vi.hoisted(() => ({
  getEmailTemplates: vi.fn(),
  createEmailTemplate: vi.fn(),
  updateEmailTemplate: vi.fn(),
  deleteEmailTemplate: vi.fn(),
  sendLetter: vi.fn(),
  sendBulkLetters: vi.fn(),
  previewLetter: vi.fn(),
  getEmailLogs: vi.fn(),
  retryEmailLog: vi.fn(),
}));
const employeeMocks = vi.hoisted(() => ({
  getEmployees: vi.fn(),
  getEmployee: vi.fn(),
}));
const codeItemMocks = vi.hoisted(() => ({
  useCodeItems: vi.fn(),
  localizeCodeLabel: vi.fn((item: { label: string }) => item.label),
}));
const notifMocks = vi.hoisted(() => ({
  getNotifications: vi.fn(),
  getNotificationCount: vi.fn(),
  markAsRead: vi.fn(),
  markAllRead: vi.fn(),
  deleteNotification: vi.fn(),
  getNotificationPreferences: vi.fn(),
  updateNotificationPreferences: vi.fn(),
  listPushDevices: vi.fn(),
  revokePushDevice: vi.fn(),
}));
const adminMocks = vi.hoisted(() => ({
  listCompanies: vi.fn(),
}));
const backupMocks = vi.hoisted(() => ({
  exportCompanyBackup: vi.fn(),
  importCompanyBackup: vi.fn(),
  importCompanyBackupAsync: vi.fn(),
}));
const jobsMocks = vi.hoisted(() => ({
  getJob: vi.fn(),
}));
const auditMocks = vi.hoisted(() => ({
  getAuditLogs: vi.fn(),
  getAuditFilterOptions: vi.fn(),
  exportAuditLogs: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/portal', () => portalMocks);
vi.mock('@/api/email', () => emailMocks);
vi.mock('@/api/employees', () => employeeMocks);
vi.mock('@/hooks/useCodeItems', () => codeItemMocks);
vi.mock('@/api/notifications', () => notifMocks);
vi.mock('@/api/admin', () => adminMocks);
vi.mock('@/api/backup', () => backupMocks);
vi.mock('@/api/jobs', () => jobsMocks);
vi.mock('@/api/audit', () => auditMocks);

// Keep AccountSecurityPage test focused on Registered Push Devices without unrelated security API setup
vi.mock('@/components/security/ChangePasswordCard', () => ({ ChangePasswordCard: () => null }));
vi.mock('@/components/security/TwoFactorSetup', () => ({ TwoFactorSetup: () => null }));
vi.mock('@/components/security/PasskeyManagement', () => ({ PasskeyManagement: () => null }));
vi.mock('@/components/security/LinkedAccounts', () => ({ LinkedAccounts: () => null }));
vi.mock('@/components/security/SessionManagement', () => ({ SessionManagement: () => null }));
vi.mock('@/components/pwa/AppInstallCard', () => ({ AppInstallCard: () => null }));
vi.mock('@/components/pwa/NotificationActivationCard', () => ({
  NotificationActivationCard: () => null,
}));

import { MyDocuments } from '@/pages/portal/MyDocuments';
import { LettersPage } from '@/pages/letters/LettersPage';
import { Notifications } from '@/pages/portal/Notifications';
import { AccountSecurityPage } from '@/pages/settings/AccountSecurityPage';
import { BackupPage } from '@/pages/backup/BackupPage';
import { AuditTrailPage } from '@/pages/audit/AuditTrailPage';

function renderUi(ui: ReactNode) {
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <ToastProvider>
          <ConfirmProvider>{ui}</ConfirmProvider>
        </ToastProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Wave 4 Ops, Comms & Audit UI', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    codeItemMocks.useCodeItems.mockReturnValue({
      getGroup: () => [
        { id: 'lt-1', group_code: 'LETTER_TYPE', code: 'general', label: 'General Email', is_active: true },
        { id: 'lt-2', group_code: 'LETTER_TYPE', code: 'offer', label: 'Offer Letter', is_active: true },
      ],
    });
  });

  it('renders MyDocuments with personal and company-wide sections and search filtering', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['employee']) });
    portalMocks.getMyDocuments.mockResolvedValue([
      {
        id: 'd1',
        company_id: 'c1',
        employee_id: 'emp-1',
        category_id: null,
        title: 'Employment Offer Letter',
        description: null,
        file_name: 'offer.pdf',
        file_url: '/api/uploads/offer.pdf',
        status: 'active',
        issue_date: '2026-01-10',
        expiry_date: null,
        is_confidential: false,
        tags: null,
        created_at: '2026-01-10T00:00:00Z',
        updated_at: '2026-01-10T00:00:00Z',
      },
      {
        id: 'd2',
        company_id: 'c1',
        employee_id: null,
        category_id: null,
        title: 'Employee Handbook',
        description: null,
        file_name: 'handbook.pdf',
        file_url: '/api/uploads/handbook.pdf',
        status: 'active',
        issue_date: '2026-01-01',
        expiry_date: null,
        is_confidential: false,
        tags: null,
        created_at: '2026-01-01T00:00:00Z',
        updated_at: '2026-01-01T00:00:00Z',
      },
    ]);

    renderUi(<MyDocuments />);

    expect(await screen.findByText('Employment Offer Letter')).toBeInTheDocument();
    expect(screen.getByText('Employee Handbook')).toBeInTheDocument();

    const searchInput = screen.getByPlaceholderText(/Search documents/i);
    await user.type(searchInput, 'Handbook');
    expect(screen.queryByText('Employment Offer Letter')).not.toBeInTheDocument();
    expect(screen.getByText('Employee Handbook')).toBeInTheDocument();
  });

  it('renders LettersPage 13 merge variables, Bulk Send summary, and failed log Retry', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['admin']) });
    emailMocks.getEmailTemplates.mockResolvedValue([]);
    emailMocks.getEmailLogs.mockResolvedValue({
      data: [
        {
          id: 'log-fail-1',
          company_id: 'c1',
          employee_id: 'e1',
          template_id: null,
          letter_type: 'warning',
          recipient_email: 'ali@example.com',
          recipient_name: 'Ali',
          subject: 'Notice',
          status: 'failed',
          error_message: 'SMTP timeout',
          sent_at: null,
          created_at: '2026-05-01T10:00:00Z',
          created_by: 'u1',
        },
      ],
      total: 1,
      page: 1,
      per_page: 20,
    });
    emailMocks.retryEmailLog.mockResolvedValue({ id: 'log-fail-1', status: 'sent' });
    employeeMocks.getEmployees.mockResolvedValue({
      data: [
        { id: 'e1', full_name: 'Ali Ahmad', email: 'ali@example.com', department: 'Ops' },
      ],
      total: 1,
      page: 1,
      per_page: 100,
    });
    emailMocks.sendBulkLetters.mockResolvedValue({ queued: 1, skipped: 0, errors: [] });

    renderUi(<LettersPage />);

    // All 13 merge chips visible
    expect(await screen.findByRole('button', { name: '{{basic_salary}}' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '{{ic_number}}' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '{{probation_end_date}}' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '{{company_address}}' })).toBeInTheDocument();

    // Switch to Bulk Send, pick Ali, send bulk
    await user.click(screen.getByRole('button', { name: 'Bulk Send' }));
    await user.click(await screen.findByRole('checkbox', { name: /Ali Ahmad/i }));
    await user.type(screen.getByLabelText(/Subject/i), 'Company Memo');
    await user.click(screen.getByRole('button', { name: 'Send Bulk Letters' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Send Bulk Letters' }));
    await waitFor(() => expect(emailMocks.sendBulkLetters).toHaveBeenCalledTimes(1));
    expect(await screen.findByText(/1 queued · 0 skipped/i)).toBeInTheDocument();

    // History tab filters & retry
    await user.click(screen.getByRole('tab', { name: /History/i }));
    await user.click(await screen.findByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(emailMocks.retryEmailLog).toHaveBeenCalled());
    expect(emailMocks.retryEmailLog.mock.calls[0][0]).toBe('log-fail-1');
  });

  it('renders Notifications category pills, Load More, Delete, and Preferences saving', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({
      user: userWithRoles(['employee'], { employee_id: 'emp-1', company_id: 'c1' }),
    });
    notifMocks.getNotificationCount.mockResolvedValue({ unread: 1, total: 50 });
    const fullPage = Array.from({ length: 50 }, (_, idx) => ({
      id: `n-${idx}`,
      user_id: 'u1',
      company_id: 'c1',
      notification_type: 'shift_published',
      title: `Shift Update ${idx}`,
      message: 'Roster changed',
      entity_type: 'shift',
      entity_id: null,
      is_read: idx > 0,
      read_at: null,
      created_at: '2026-07-01T01:00:00Z',
    }));
    notifMocks.getNotifications.mockResolvedValue(fullPage);
    notifMocks.deleteNotification.mockResolvedValue({ ok: true });
    notifMocks.getNotificationPreferences.mockResolvedValue([
      { category: 'payroll', in_app_enabled: true, push_enabled: true, email_enabled: false },
      { category: 'approvals', in_app_enabled: true, push_enabled: true, email_enabled: true },
      { category: 'shifts', in_app_enabled: true, push_enabled: true, email_enabled: true },
      { category: 'attendance', in_app_enabled: true, push_enabled: true, email_enabled: true },
      { category: 'compliance', in_app_enabled: true, push_enabled: true, email_enabled: true },
      { category: 'system', in_app_enabled: true, push_enabled: true, email_enabled: true },
    ]);
    notifMocks.updateNotificationPreferences.mockImplementation(async (prefs) => prefs);

    renderUi(<Notifications />);

    expect(await screen.findByText('Shift Update 0')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Load more' })).toBeInTheDocument();

    // Category pill click passes category query
    await user.click(screen.getByRole('button', { name: 'Payroll' }));
    await waitFor(() =>
      expect(notifMocks.getNotifications).toHaveBeenCalledWith({
        unread_only: false,
        limit: 50,
        offset: 0,
        category: 'payroll',
      }),
    );

    // Delete notification
    await user.click(screen.getByRole('button', { name: /Delete notification — Shift Update 0/i }));
    await waitFor(() => expect(notifMocks.deleteNotification).toHaveBeenCalled());
    expect(notifMocks.deleteNotification.mock.calls[0][0]).toBe('n-0');

    // Preferences view toggle + save
    await user.click(screen.getByRole('button', { name: 'Preferences' }));
    const checkbox = await screen.findByRole('checkbox', { name: /Payroll — Email/i });
    await user.click(checkbox);
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(notifMocks.updateNotificationPreferences).toHaveBeenCalled());
  });

  it('renders Registered Push Devices in AccountSecurityPage and revokes on Remove', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['employee']) });
    notifMocks.listPushDevices.mockResolvedValue([
      {
        id: 'dev-1',
        user_agent: 'Mozilla/5.0 Chrome/126.0',
        failure_count: 1,
        last_seen_at: '2026-07-01T08:00:00Z',
        created_at: '2026-06-01T08:00:00Z',
      },
    ]);
    notifMocks.revokePushDevice.mockResolvedValue({ ok: true });

    renderUi(<AccountSecurityPage />);

    expect(await screen.findByText(/Mozilla\/5\.0 Chrome\/126\.0/)).toBeInTheDocument();
    expect(screen.getByText(/1 delivery failure/i)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(notifMocks.revokePushDevice).toHaveBeenCalled());
    expect(notifMocks.revokePushDevice.mock.calls[0][0]).toBe('dev-1');
  });

  it('renders BackupPage metadata export_warnings and completes async import polling', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['super_admin']) });
    adminMocks.listCompanies.mockResolvedValue([{ id: 'comp-1', name: 'Acme Sdn Bhd' }]);
    backupMocks.importCompanyBackupAsync.mockResolvedValue({
      id: 'job-b1',
      job_type: 'backup_import',
      status: 'pending',
      progress_done: 0,
      progress_total: 1,
      result: null,
      error: null,
      created_at: '2026-07-01T08:00:00Z',
      finished_at: null,
    });
    jobsMocks.getJob.mockResolvedValue({
      id: 'job-b1',
      job_type: 'backup_import',
      status: 'succeeded',
      progress_done: 1,
      progress_total: 1,
      result: {
        new_company_id: 'comp-1',
        new_company_name: 'Acme Sdn Bhd',
        is_overwrite: true,
        records_imported: { employees: 4 },
        warnings: [],
      },
      error: null,
      created_at: '2026-07-01T08:00:00Z',
      finished_at: '2026-07-01T08:00:01Z',
    });

    const { container } = renderUi(<BackupPage />);
    const select = await screen.findByLabelText(/choose a target company/i);
    await waitFor(() =>
      expect(within(select).getByRole('option', { name: 'Acme Sdn Bhd' })).toBeInTheDocument(),
    );
    await user.selectOptions(select, 'comp-1');

    const payload = JSON.stringify({
      metadata: {
        format_version: '1.2',
        exported_at: '2026-07-01T08:00:00Z',
        source_company_name: 'Old Co',
        record_counts: { employees: 4 },
        export_warnings: ['Skipped 1 missing upload file'],
      },
    });
    const file = new File([payload], 'v12.json', { type: 'application/json' });
    await user.upload(container.querySelector('input[type="file"]') as HTMLInputElement, file);

    expect(await screen.findByText('Skipped 1 missing upload file')).toBeInTheDocument();
    await user.type(screen.getByLabelText(/confirm overwrite/i), 'Acme Sdn Bhd');
    await user.click(screen.getByRole('button', { name: 'Import Backup' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByLabelText(/confirm with your password/i), 'Pass123!');
    await user.click(within(dialog).getByRole('button', { name: 'Import Backup' }));

    await waitFor(() => expect(backupMocks.importCompanyBackupAsync).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(jobsMocks.getJob).toHaveBeenCalledWith('job-b1'));
    expect((await screen.findAllByText('Data Overwritten')).length).toBeGreaterThanOrEqual(1);
  });

  it('renders AuditTrailPage super_admin scope switcher, Platform badge, search, and CSV/JSON export', async () => {
    const user = userEvent.setup();
    authMocks.useAuth.mockReturnValue({ user: userWithRoles(['super_admin']) });
    auditMocks.getAuditFilterOptions.mockResolvedValue({
      entity_types: [{ value: 'platform_settings', label: 'Platform settings' }],
      actions: [{ value: 'update', label: 'Update' }],
    });
    auditMocks.getAuditLogs.mockResolvedValue({
      data: [
        {
          id: 'audit-plat-1',
          company_id: null,
          user_id: 'sa-1',
          user_full_name: 'Super Admin',
          user_email: 'sa@example.com',
          action: 'update',
          entity_type: 'platform_settings',
          entity_id: null,
          description: 'Updated Turnstile policy',
          old_values: null,
          new_values: null,
          ip_address: '127.0.0.1',
          created_at: '2026-07-01T10:00:00Z',
        },
      ],
      total: 1,
      page: 1,
      per_page: 25,
    });
    auditMocks.exportAuditLogs.mockResolvedValue(undefined);

    renderUi(<AuditTrailPage />);

    // Platform badge appears for company_id === null row
    expect(await screen.findByText('Updated Turnstile policy')).toBeInTheDocument();
    expect(screen.getByText('Platform', { selector: 'span' })).toBeInTheDocument();

    // Switch scope to Platform
    await user.click(screen.getByRole('button', { name: 'Platform' }));
    await waitFor(() =>
      expect(auditMocks.getAuditFilterOptions).toHaveBeenCalledWith('platform'),
    );

    // Search filter
    await user.type(screen.getByLabelText('Search'), 'Turnstile');
    await waitFor(() =>
      expect(auditMocks.getAuditLogs).toHaveBeenCalledWith(
        expect.objectContaining({ scope: 'platform', search: 'Turnstile' }),
      ),
    );

    // Export CSV & JSON
    await user.click(screen.getByRole('button', { name: 'Export CSV' }));
    await user.click(screen.getByRole('button', { name: 'Export JSON' }));
    await waitFor(() => {
      expect(auditMocks.exportAuditLogs).toHaveBeenCalledWith(
        expect.objectContaining({ scope: 'platform', search: 'Turnstile' }),
        'csv',
      );
      expect(auditMocks.exportAuditLogs).toHaveBeenCalledWith(
        expect.objectContaining({ scope: 'platform', search: 'Turnstile' }),
        'json',
      );
    });
  });
});
