import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  getAttendanceSummary: vi.fn(),
  getMonthlyAttendance: vi.fn(),
  getMyMonthlyAttendance: vi.fn(),
  downloadMonthlyAttendanceXlsx: vi.fn(),
  downloadAttendanceCsv: vi.fn(),
}));

vi.mock('@/api/attendance', async () => {
  const actual = await vi.importActual<typeof import('@/api/attendance')>('@/api/attendance');
  return { ...actual, ...mocks };
});

import { SummaryTab } from '@/pages/attendance/AttendanceSummaryTab';
import { MonthlyAttendanceView } from '@/pages/attendance/MonthlyAttendanceView';

const summaryRow = {
  employee_id: 'emp-1',
  employee_number: 'E001',
  full_name: 'Alice Tan',
  department: 'Front Office',
  present_days: 18,
  late_days: 2,
  absent_days: 1,
  half_days: 0,
  total_hours: '160.50',
  overtime_hours: '3.00',
  unchecked_out_days: 0,
  early_leave_days: 1,
  auto_closed_days: 1,
};

function day(date: string, weekday: number, extra: Record<string, unknown> = {}) {
  return {
    date,
    weekday,
    shift_source: 'company_default',
    shift_start: '09:00',
    shift_end: '18:00',
    check_in: null,
    check_out: null,
    hours_worked: null,
    overtime_hours: null,
    early_leave_minutes: null,
    statuses: [],
    leave_type: null,
    holiday_name: null,
    ...extra,
  };
}

const monthly = {
  employee_id: 'emp-1',
  employee_number: 'E001',
  full_name: 'Alice Tan',
  department: 'Front Office',
  month: '2026-12',
  timezone: 'Asia/Kuala_Lumpur',
  days: [
    day('2026-12-01', 2, { check_in: '09:20', check_out: '18:00', hours_worked: '7.67', statuses: ['late'] }),
    day('2026-12-02', 3, { shift_source: 'rest', shift_start: null, shift_end: null, statuses: ['rest'] }),
    day('2026-12-03', 4, { statuses: ['absent'] }),
    day('2026-12-04', 5, {
      check_in: '09:00',
      check_out: '09:00',
      hours_worked: '0',
      statuses: ['present', 'auto_closed'],
    }),
  ],
  totals: {
    days_worked: 20,
    present_days: 18,
    late_days: 2,
    half_days: 0,
    absent_days: 1,
    early_leave_days: 1,
    unchecked_out_days: 0,
    auto_closed_days: 1,
    total_hours: '160.50',
    overtime_hours: '3.00',
  },
};

function wrap(ui: React.ReactElement) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>);
}

beforeEach(() => {
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.getAttendanceSummary.mockResolvedValue([summaryRow]);
  mocks.getMonthlyAttendance.mockResolvedValue(monthly);
  mocks.getMyMonthlyAttendance.mockResolvedValue(monthly);
  mocks.downloadMonthlyAttendanceXlsx.mockResolvedValue(undefined);
});

describe('per-employee monthly attendance', () => {
  it('opens a person month from the summary card and shows days and matching totals', async () => {
    wrap(<SummaryTab today="2026-12-15" canExport />);
    const card = await screen.findAllByRole('button', { name: /Alice Tan/ });
    await userEvent.click(card[0]);

    await waitFor(() => expect(mocks.getMonthlyAttendance).toHaveBeenCalledWith('emp-1', '2026-12'));
    const view = await screen.findByTestId('monthly-attendance-view');
    expect(within(view).getAllByTestId('monthly-day-card')).toHaveLength(4);
    expect(within(view).getAllByText('Late').length).toBeGreaterThan(0);
    expect(within(view).getAllByText('Rest day / OFF').length).toBeGreaterThan(0);
    expect(within(view).getAllByText('Absent').length).toBeGreaterThan(0);
    expect(within(view).getAllByText(/Auto-closed/).length).toBeGreaterThan(0);
    const totals = within(view).getByTestId('monthly-totals');
    expect(within(totals).getByText('20')).toBeInTheDocument();
    expect(within(totals).getByText('160.5')).toBeInTheDocument();

    await userEvent.click(within(view).getByRole('button', { name: 'Export Excel' }));
    await waitFor(() => expect(mocks.downloadMonthlyAttendanceXlsx).toHaveBeenCalledWith('2026-12', 'emp-1'));

    await userEvent.click(within(view).getByRole('button', { name: 'Back to summary' }));
    expect(await screen.findByText(/See one employee's whole month/)).toBeInTheDocument();
  });

  it('offers a direct entry with a staff picker and month picker', async () => {
    wrap(<SummaryTab today="2026-12-15" canExport />);
    await userEvent.click(await screen.findByRole('button', { name: 'Open monthly view' }));
    const view = await screen.findByTestId('monthly-attendance-view');
    expect(mocks.getMonthlyAttendance).not.toHaveBeenCalled();
    const picker = within(view).getByLabelText('Employee') as HTMLSelectElement;
    await waitFor(() => expect(within(picker).getByText(/Alice Tan/)).toBeInTheDocument());
    await userEvent.selectOptions(picker, 'emp-1');
    await waitFor(() => expect(mocks.getMonthlyAttendance).toHaveBeenCalledWith('emp-1', expect.any(String)));
    expect(within(view).getByLabelText('Month')).toHaveAttribute('type', 'month');
  });

  it('loads the signed-in employee own month in self mode', async () => {
    wrap(<MonthlyAttendanceView self initialMonth="2026-12" />);
    await waitFor(() => expect(mocks.getMyMonthlyAttendance).toHaveBeenCalledWith('2026-12'));
    expect(mocks.getMonthlyAttendance).not.toHaveBeenCalled();
    expect(screen.queryByLabelText('Employee')).not.toBeInTheDocument();
  });
});
