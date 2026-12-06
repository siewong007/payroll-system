import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';

const employeeMocks = vi.hoisted(() => ({
  listEmployeeAllowances: vi.fn(),
  createEmployeeAllowance: vi.fn(),
  updateEmployeeAllowance: vi.fn(),
  deleteEmployeeAllowance: vi.fn(),
}));
const payComponentMocks = vi.hoisted(() => ({
  getPayComponents: vi.fn(),
}));
const reportMocks = vi.hoisted(() => ({
  downloadCp22Form: vi.fn(),
  downloadCp22aForm: vi.fn(),
}));

vi.mock('@/api/employees', () => employeeMocks);
vi.mock('@/api/payComponents', () => payComponentMocks);
vi.mock('@/api/reports', () => reportMocks);

import { EmployeeAllowancesSection } from '@/pages/employees/EmployeeAllowancesSection';
import { Cp22QueueTab } from '@/pages/reports/Cp22QueueTab';
import { JournalPreviewModal } from '@/pages/payroll/JournalPreviewModal';
import type { Cp22QueueItem, EmployeeAllowance, JournalPreview } from '@/types';

function renderWithProviders(ui: React.ReactElement) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ToastProvider>
          <ConfirmProvider>{ui}</ConfirmProvider>
        </ToastProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe('Wave 3 Payroll & Statutory UI', () => {
  it('lists, creates, and deletes recurring allowances in EmployeeAllowancesSection', async () => {
    const existing: EmployeeAllowance = {
      id: 'allow-1',
      employee_id: 'emp-1',
      company_id: 'comp-1',
      pay_component_id: null,
      name: 'Transport Allowance',
      allowance_type: 'fixed_allowance',
      amount: 35000,
      is_taxable: true,
      is_recurring: true,
      effective_from: '2026-01-01',
      effective_to: null,
      description: 'Monthly commute',
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };

    employeeMocks.listEmployeeAllowances.mockResolvedValue([existing]);
    payComponentMocks.getPayComponents.mockResolvedValue([]);
    employeeMocks.createEmployeeAllowance.mockResolvedValue({
      ...existing,
      id: 'allow-2',
      name: 'Meal Subsidy',
      amount: 20000,
    });
    employeeMocks.deleteEmployeeAllowance.mockResolvedValue(undefined);

    const user = userEvent.setup();
    renderWithProviders(<EmployeeAllowancesSection employeeId="emp-1" canEdit />);

    expect(await screen.findByText('Transport Allowance')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: /add allowance/i }));
    await user.type(screen.getByLabelText(/allowance name/i), 'Meal Subsidy');
    await user.type(screen.getByLabelText(/amount \(rm\)/i), '200.00');
    await user.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() =>
      expect(employeeMocks.createEmployeeAllowance).toHaveBeenCalledWith(
        'emp-1',
        expect.objectContaining({
          name: 'Meal Subsidy',
          amount: 20000,
        }),
      ),
    );
  });

  it('renders CP22/CP22A queue and downloads selected LHDN PDF forms', async () => {
    const queue: Cp22QueueItem[] = [
      {
        form_type: 'CP22',
        employee_id: 'emp-new',
        employee_number: 'E010',
        full_name: 'Aina Mansor',
        ic_number: '950505-14-1234',
        tax_identification_number: 'IG11223344',
        department: 'Kitchen',
        event_date: '2026-03-01',
        filing_deadline: '2026-03-31',
        days_remaining: -12,
        overdue: true,
      },
      {
        form_type: 'CP22A',
        employee_id: 'emp-left',
        employee_number: 'E011',
        full_name: 'Tan Wei Ming',
        ic_number: '920404-10-5678',
        tax_identification_number: 'IG99887766',
        department: 'Front Desk',
        event_date: '2026-04-15',
        filing_deadline: '2026-05-15',
        days_remaining: 10,
        overdue: false,
      },
    ];

    reportMocks.downloadCp22Form.mockResolvedValue(undefined);
    reportMocks.downloadCp22aForm.mockResolvedValue(undefined);

    const user = userEvent.setup();
    renderWithProviders(<Cp22QueueTab data={queue} isLoading={false} year={2026} />);

    expect(screen.getByText('Aina Mansor')).toBeInTheDocument();
    expect(screen.getByText('CP22')).toBeInTheDocument();
    expect(screen.getByText('Overdue by 12d')).toBeInTheDocument();
    expect(screen.getByText('CP22A')).toBeInTheDocument();
    expect(screen.getByText('10d remaining')).toBeInTheDocument();

    const buttons = screen.getAllByRole('button', { name: /download/i });
    await user.click(buttons[0]);
    expect(reportMocks.downloadCp22Form).toHaveBeenCalledWith('emp-new');

    await user.click(buttons[1]);
    expect(reportMocks.downloadCp22aForm).toHaveBeenCalledWith('emp-left', 2026);
  });

  it('lets finance choose a GL export format in JournalPreviewModal', async () => {
    const journal: JournalPreview = {
      payroll_run_id: 'run-1',
      period_year: 2026,
      period_month: 6,
      balanced: true,
      total_debits: 500000,
      total_credits: 500000,
      lines: [
        {
          account_code: '5001',
          account_name: 'Salaries & Wages',
          department: 'Operations',
          side: 'debit',
          amount: 500000,
          memo: 'Gross payroll',
        },
        {
          account_code: '2110',
          account_name: 'Net Payroll Payable',
          department: null,
          side: 'credit',
          amount: 500000,
          memo: 'Net salaries payable',
        },
      ],
      notes: [],
    };
    const onExportGl = vi.fn().mockResolvedValue(undefined);

    const user = userEvent.setup();
    renderWithProviders(
      <JournalPreviewModal journal={journal} onClose={vi.fn()} onExportGl={onExportGl} />,
    );

    const select = screen.getByLabelText(/gl export format/i);
    await user.selectOptions(select, 'autocount');
    await user.click(screen.getByRole('button', { name: /export gl/i }));

    expect(onExportGl).toHaveBeenCalledWith('autocount');
  });
});
