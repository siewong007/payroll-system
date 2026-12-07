import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';

const payrollMocks = vi.hoisted(() => ({
  getPayrollRunVariance: vi.fn(),
  simulateCompensation: vi.fn(),
}));
const employeeMocks = vi.hoisted(() => ({
  getEmployees: vi.fn(),
}));

vi.mock('@/api/payroll', () => payrollMocks);
vi.mock('@/api/employees', () => employeeMocks);

import { PayrollVarianceModal } from '@/pages/payroll/PayrollVarianceModal';
import { PayrollSimulatorPage } from '@/pages/payroll/PayrollSimulatorPage';
import type { CompensationSimulateResponse, PayrollRunVarianceResponse } from '@/types';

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
  employeeMocks.getEmployees.mockResolvedValue({
    data: [
      {
        id: 'emp-1',
        employee_number: 'E001',
        full_name: 'Aisyah Binti Ahmad',
        basic_salary: 500_000,
        residency_status: 'citizen',
        marital_status: 'single',
        working_spouse: false,
        num_children: 0,
        zakat_monthly_amount: 0,
        date_of_birth: '1994-05-12',
      },
    ],
    total: 1,
    page: 1,
    per_page: 100,
  });
});

describe('Pay Intelligence UI', () => {
  it('renders reconciled variance forensics, anomalies, and employee deltas in PayrollVarianceModal', async () => {
    const varianceData: PayrollRunVarianceResponse = {
      current_run: {
        id: 'run-2',
        period_year: 2024,
        period_month: 6,
        run_type: 'regular',
        run_sequence: 1,
        status: 'processed',
        pay_date: '2024-06-28',
        employee_count: 2,
        total_gross_sen: 1_250_000,
        total_net_sen: 1_050_000,
        total_employer_cost_sen: 1_420_000,
        total_hrdf_sen: 12_500,
      },
      baseline_run: {
        id: 'run-1',
        period_year: 2024,
        period_month: 5,
        run_type: 'regular',
        run_sequence: 1,
        status: 'paid',
        pay_date: '2024-05-28',
        employee_count: 1,
        total_gross_sen: 500_000,
        total_net_sen: 425_000,
        total_employer_cost_sen: 575_000,
        total_hrdf_sen: 5_000,
      },
      totals_delta: {
        gross_delta_sen: 750_000,
        net_delta_sen: 625_000,
        employer_cost_delta_sen: 845_000,
        hrdf_delta_sen: 7_500,
        headcount_delta: 1,
        gross_delta_bps: 15_000,
        net_delta_bps: 14_706,
        employer_cost_delta_bps: 14_696,
      },
      headcount_bridge: {
        retained_count: 1,
        joiner_count: 1,
        leaver_count: 0,
        joiner_gross_impact_sen: 550_000,
        leaver_gross_impact_sen: 0,
        retained_gross_delta_sen: 200_000,
        joiner_net_impact_sen: 470_000,
        leaver_net_impact_sen: 0,
        retained_net_delta_sen: 155_000,
        reconciles_gross: true,
        reconciles_net: true,
      },
      drivers: [
        {
          key: 'basic_salary',
          label: 'Basic Salary',
          category: 'earning',
          baseline_sen: 500_000,
          current_sen: 1_050_000,
          delta_sen: 550_000,
          delta_bps: 11_000,
        },
      ],
      anomalies: [
        {
          employee_id: 'emp-1',
          employee_number: 'E001',
          employee_name: 'Aisyah Binti Ahmad',
          department: 'Engineering',
          kind: 'net_pay_spike',
          severity: 'high',
          baseline_sen: 425_000,
          current_sen: 580_000,
          delta_sen: 155_000,
          delta_bps: 3_647,
        },
      ],
      employee_variances: [
        {
          employee_id: 'emp-1',
          employee_number: 'E001',
          employee_name: 'Aisyah Binti Ahmad',
          department: 'Engineering',
          status: 'retained',
          baseline_gross_sen: 500_000,
          current_gross_sen: 700_000,
          gross_delta_sen: 200_000,
          baseline_net_sen: 425_000,
          current_net_sen: 580_000,
          net_delta_sen: 155_000,
          net_delta_bps: 3_647,
          baseline_pcb_sen: 12_000,
          current_pcb_sen: 25_000,
          pcb_delta_sen: 13_000,
          employer_cost_delta_sen: 230_000,
        },
      ],
    };

    payrollMocks.getPayrollRunVariance.mockResolvedValue(varianceData);

    renderWithProviders(
      <PayrollVarianceModal runId="run-2" open={true} onClose={() => undefined} />,
    );

    await waitFor(() => {
      expect(screen.getByText(/Exact Sen Reconciliation Verified/i)).toBeInTheDocument();
    });
    expect(screen.getAllByText(/Aisyah Binti Ahmad \(E001\)/).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/Net Pay Spike/i)).toBeInTheDocument();
    expect(screen.getByText(/\+RM 7,500\.00/)).toBeInTheDocument();
  });

  it('submits forward and reverse gross-up simulations with discrete cliff banner in PayrollSimulatorPage', async () => {
    const user = userEvent.setup();
    const simResult: CompensationSimulateResponse = {
      mode: 'gross_up',
      target_net_sen: 500_000,
      solved_basic_salary_sen: 598_500,
      gross_salary_sen: 598_500,
      taxable_gross_sen: 598_500,
      epf_wage_sen: 598_500,
      socso_wage_sen: 598_500,
      eis_wage_sen: 598_500,
      epf_category: 'A',
      epf_employee_sen: 66_000,
      epf_employer_sen: 72_000,
      socso_employee_sen: 2_975,
      socso_employer_sen: 10_415,
      eis_employee_sen: 1_190,
      eis_employer_sen: 1_190,
      lindung_24h_employee_sen: 0,
      pcb_sen: 28_300,
      zakat_sen: 0,
      total_employee_deductions_sen: 98_465,
      net_salary_sen: 500_035,
      net_variance_sen: 35,
      hrdf_levy_sen: 5_985,
      employer_statutory_sen: 83_605,
      total_employer_cost_sen: 688_090,
      effective_take_home_bps: 8_355,
      effective_tax_bps: 473,
      exact_net_achieved: false,
      discrete_cliff_detected: true,
      marginal: {
        increment_gross_sen: 10_000,
        delta_net_sen: 7_200,
        delta_employer_cost_sen: 11_400,
        marginal_keep_bps: 7_200,
        marginal_employer_multiplier_bps: 11_400,
        epf_bonus_proviso_triggered: true,
        nearest_cliff_note: 'Discrete cliff nearby',
      },
    };
    payrollMocks.simulateCompensation.mockResolvedValue(simResult);

    renderWithProviders(<PayrollSimulatorPage />);

    await user.click(screen.getByRole('button', { name: /Reverse Gross-Up/i }));
    const amountInput = screen.getByLabelText(/Target Monthly Net Pay/i);
    fireEvent.change(amountInput, { target: { value: '5000.00' } });

    await user.click(screen.getByRole('button', { name: /Run Simulation/i }));

    await waitFor(() => {
      expect(payrollMocks.simulateCompensation).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: 'gross_up',
          amount_sen: 500_000,
        }),
      );
    });

    expect(await screen.findByText(/Discrete Table Cliff Detected/i)).toBeInTheDocument();
    expect(screen.getByText(/KWSP Part A 13% Bonus Proviso Active/i)).toBeInTheDocument();
    expect(screen.getByText(/RM 5,985\.00/)).toBeInTheDocument();
    expect(screen.getByText(/RM 6,880\.90/)).toBeInTheDocument();
  });
});
