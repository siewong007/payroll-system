import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import i18n from '@/i18n';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { PromptProvider } from '@/components/ui/PromptDialog';
import { PlatformSettingsPage } from '@/pages/admin/PlatformSettingsPage';
import { userWithRoles } from './support/permissions';

const authMocks = vi.hoisted(() => ({ useAuth: vi.fn() }));
const platformMocks = vi.hoisted(() => ({
  getTwoFactorPolicy: vi.fn(),
  setTwoFactorPolicy: vi.fn(),
  getPlatformHealth: vi.fn(),
  getPlatformTheme: vi.fn().mockResolvedValue({
    festive_theme: 'none',
    festive_motion_enabled: true,
    effective_festive_theme: 'none',
    effective_festive_motion_enabled: true,
    inherits_platform: false,
  }),
  consumePrimedPublicTheme: vi.fn().mockReturnValue(null),
  updatePlatformTheme: vi.fn().mockResolvedValue({
    festive_theme: 'none',
    festive_motion_enabled: true,
    effective_festive_theme: 'none',
    effective_festive_motion_enabled: true,
    inherits_platform: false,
  }),
  getStatutoryGovernance: vi.fn(),
  cloneStatutoryRuleSet: vi.fn(),
  verifyStatutoryRuleSet: vi.fn(),
  retireStatutoryRuleSet: vi.fn(),
  setPcbCalculatorGate: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/platform', () => platformMocks);

function renderPlatformPage() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ToastProvider>
          <ConfirmProvider>
            <PromptProvider>
              <PlatformSettingsPage />
            </PromptProvider>
          </ConfirmProvider>
        </ToastProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const sampleOverview = {
  pcb_calculator_status: 'disabled',
  coverage_today: {
    effective_date: '2026-12-05',
    required_domains: ['epf', 'socso', 'eis', 'pcb', 'lindung_24h'],
    missing_domains: ['pcb'],
    verified_rule_sets: [],
    pcb_calculator_enabled: false,
    automatic_payroll_ready: false,
  },
  coverage_next_year: {
    effective_date: '2027-01-01',
    required_domains: ['epf', 'socso', 'eis', 'pcb', 'lindung_24h'],
    missing_domains: ['epf', 'socso', 'eis', 'pcb', 'lindung_24h'],
    verified_rule_sets: [],
    pcb_calculator_enabled: false,
    automatic_payroll_ready: false,
  },
  rule_sets: [
    {
      id: 'rs-epf-2026',
      dataset_key: 'epf-third-schedule-2026',
      rule_code: 'epf',
      effective_from: '2026-01-01',
      effective_to: '2026-12-31',
      status: 'verified',
      source_url: 'https://www.kwsp.gov.my/schedule-2026.pdf',
      source_version: 'KWSP-2026-v1',
      source_sha256: 'a'.repeat(64),
      verification_notes: 'Verified 2026',
      verified_at: '2026-01-02T00:00:00Z',
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-02T00:00:00Z',
      row_count: 185,
      relief_count: 0,
    },
    {
      id: 'rs-pcb-2027-proto',
      dataset_key: 'pcb-lhdn-2027',
      rule_code: 'pcb',
      effective_from: '2027-01-01',
      effective_to: '2027-12-31',
      status: 'prototype',
      source_url: null,
      source_version: null,
      source_sha256: null,
      verification_notes: null,
      verified_at: null,
      created_at: '2026-12-01T00:00:00Z',
      updated_at: '2026-12-01T00:00:00Z',
      row_count: 11,
      relief_count: 9,
    },
  ],
};

describe('Statutory Rule-Set Governance Console', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await i18n.changeLanguage('en');
    authMocks.useAuth.mockReturnValue({
      user: { ...userWithRoles(['super_admin']), two_factor_enabled: false },
    });
    platformMocks.getTwoFactorPolicy.mockResolvedValue({
      enforce: false,
      grace_until: null,
      non_compliant: [],
    });
    platformMocks.getPlatformHealth.mockResolvedValue({
      version: '0.2.0',
      revision: 'abc123',
      latest_migration_version: 1052,
      migration_count: 12,
      jobs: {
        retention_cleanup: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        auto_absent: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        email_outbox: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        push_outbox: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        orphan_upload_sweep: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        compliance_alerts: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
        stale_checkin_closer: { last_run_at: null, ok: null, stale: false, last_error: null, processed: null },
      },
      queues: {
        email_outbox_pending: 0,
        email_outbox_failed_24h: 0,
        push_outbox_pending: 0,
        push_outbox_failed_24h: 0,
        background_jobs_failed_24h: 0,
      },
    });
    platformMocks.getStatutoryGovernance.mockResolvedValue(sampleOverview);
    platformMocks.cloneStatutoryRuleSet.mockResolvedValue(sampleOverview.rule_sets[0]);
    platformMocks.verifyStatutoryRuleSet.mockResolvedValue({
      ...sampleOverview.rule_sets[1],
      status: 'verified',
    });
    platformMocks.retireStatutoryRuleSet.mockResolvedValue({
      ...sampleOverview.rule_sets[0],
      status: 'retired',
    });
    platformMocks.setPcbCalculatorGate.mockResolvedValue({ pcb_calculator_status: 'enabled' });
  });

  it('renders coverage cards, rule sets table, and domain filtering', async () => {
    const user = userEvent.setup();
    renderPlatformPage();

    expect(await screen.findByText('Statutory Rule Sets & 2027 Readiness')).toBeInTheDocument();
    expect(await screen.findByText('Selected / Current Date Coverage')).toBeInTheDocument();
    expect(screen.getByText('Next Tax Year Coverage (Jan 1)')).toBeInTheDocument();
    expect(screen.getByText('epf-third-schedule-2026')).toBeInTheDocument();
    expect(screen.getByText('pcb-lhdn-2027')).toBeInTheDocument();
    expect(screen.getByText('11 (9 reliefs)')).toBeInTheDocument();

    // Filter down to PCB only
    await user.click(screen.getByRole('button', { name: 'PCB' }));
    expect(screen.queryByText('epf-third-schedule-2026')).not.toBeInTheDocument();
    expect(screen.getByText('pcb-lhdn-2027')).toBeInTheDocument();
  });

  it('submits Clone for New Year modal with step-up password', async () => {
    const user = userEvent.setup();
    renderPlatformPage();

    const cloneButtons = await screen.findAllByRole('button', { name: /Clone for New Year/i });
    await user.click(cloneButtons[0]);

    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Clone Statutory Rule Set')).toBeInTheDocument();
    await user.type(within(dialog).getByPlaceholderText(/Current password/i), 'SuperSecret123!');
    await user.click(within(dialog).getByRole('button', { name: 'Create Prototype' }));

    await waitFor(() =>
      expect(platformMocks.cloneStatutoryRuleSet).toHaveBeenCalledWith(
        expect.objectContaining({
          source_rule_set_id: 'rs-epf-2026',
          dataset_key: 'epf-official-2027',
          effective_from: '2027-01-01',
          effective_to: '2027-12-31',
          actor_password: 'SuperSecret123!',
        }),
      ),
    );
  });

  it('submits Verify and Retire modals with provenance and step-up fields', async () => {
    const user = userEvent.setup();
    renderPlatformPage();

    const verifyButton = await screen.findByRole('button', { name: 'Verify' });
    await user.click(verifyButton);

    const verifyDialog = await screen.findByRole('dialog');
    const sha = 'b'.repeat(64);
    await user.type(within(verifyDialog).getByLabelText(/Official Source URL/i), 'https://www.hasil.gov.my/mtd-2027.pdf');
    await user.type(within(verifyDialog).getByLabelText(/Source Version/i), 'LHDN-2027-v1');
    await user.type(within(verifyDialog).getByLabelText(/Source SHA-256 Digest/i), sha);
    await user.type(within(verifyDialog).getByLabelText(/Verification Notes/i), 'Checked against official LHDN spec');
    await user.type(within(verifyDialog).getByPlaceholderText(/Current password/i), 'SuperSecret123!');
    await user.click(within(verifyDialog).getByRole('button', { name: 'Mark Verified' }));

    await waitFor(() =>
      expect(platformMocks.verifyStatutoryRuleSet).toHaveBeenCalledWith(
        'rs-pcb-2027-proto',
        expect.objectContaining({
          effective_to: '2027-12-31',
          source_url: 'https://www.hasil.gov.my/mtd-2027.pdf',
          source_version: 'LHDN-2027-v1',
          source_sha256: sha,
          verification_notes: 'Checked against official LHDN spec',
          actor_password: 'SuperSecret123!',
        }),
      ),
    );

    const retireButtons = screen.getAllByRole('button', { name: 'Retire' });
    await user.click(retireButtons[0]);
    const retireDialog = await screen.findByRole('dialog');
    await user.type(within(retireDialog).getByLabelText(/Retirement reason/i), 'Replaced by 2027 schedule');
    await user.type(within(retireDialog).getByPlaceholderText(/Current password/i), 'SuperSecret123!');
    await user.click(within(retireDialog).getByRole('button', { name: 'Confirm Retire' }));

    await waitFor(() =>
      expect(platformMocks.retireStatutoryRuleSet).toHaveBeenCalledWith('rs-epf-2026', {
        reason: 'Replaced by 2027 schedule',
        actor_password: 'SuperSecret123!',
      }),
    );
  });

  it('toggles Automatic PCB Calculator gate with confirmation note and step-up password', async () => {
    const user = userEvent.setup();
    renderPlatformPage();

    const enableBtn = await screen.findByRole('button', { name: 'Enable Automatic PCB' });
    await user.click(enableBtn);

    const gateDialog = await screen.findByRole('dialog');
    fireEvent.change(within(gateDialog).getByLabelText(/Conformance sign-off note/i), {
      target: { value: 'All LHDN computerised MTD conformance vectors passed' },
    });
    fireEvent.change(within(gateDialog).getByPlaceholderText(/Current password/i), {
      target: { value: 'SuperSecret123!' },
    });
    await user.click(within(gateDialog).getByRole('button', { name: 'Confirm' }));

    await waitFor(() =>
      expect(platformMocks.setPcbCalculatorGate).toHaveBeenCalledWith({
        enabled: true,
        confirmation_note: 'All LHDN computerised MTD conformance vectors passed',
        actor_password: 'SuperSecret123!',
      }),
    );
  });
});
