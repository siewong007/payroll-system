import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ReactNode } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calendarMocks = vi.hoisted(() => ({
  getWorkingDays: vi.fn(),
  updateWorkingDays: vi.fn(),
}));

vi.mock('@/api/calendar', () => calendarMocks);
vi.mock('@/lib/toast', () => ({
  useToast: () => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() }),
}));

import { WorkingDaysEditor } from '@/components/calendar/WorkingDaysEditor';
import { ALL_SEVEN_DAYS, WEEKDAYS_ONLY, isWorkingDay } from '@/components/calendar/workingDays';

function wrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

const monFri = [0, 1, 2, 3, 4, 5, 6].map((dow) => ({
  id: `d${dow}`,
  company_id: 'c1',
  day_of_week: dow,
  is_working_day: dow >= 1 && dow <= 5,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
}));

describe('working day helpers', () => {
  it('defaults to Monday–Friday when no rows are stored', () => {
    expect(isWorkingDay([], 1)).toBe(true);
    expect(isWorkingDay([], 5)).toBe(true);
    expect(isWorkingDay([], 0)).toBe(false);
    expect(isWorkingDay([], 6)).toBe(false);
  });

  it('uses the stored flag when a row exists', () => {
    expect(isWorkingDay([{ day_of_week: 6, is_working_day: true }], 6)).toBe(true);
    expect(isWorkingDay([{ day_of_week: 1, is_working_day: false }], 1)).toBe(false);
  });
});

describe('WorkingDaysEditor', () => {
  beforeEach(() => {
    calendarMocks.getWorkingDays.mockReset();
    calendarMocks.updateWorkingDays.mockReset();
    calendarMocks.getWorkingDays.mockResolvedValue(monFri);
    calendarMocks.updateWorkingDays.mockResolvedValue(
      monFri.map((d) => ({ ...d, is_working_day: true })),
    );
  });

  it('saves all seven days for the hotel preset', async () => {
    const user = userEvent.setup();
    render(<WorkingDaysEditor canManage />, { wrapper: wrapper() });
    const preset = await screen.findByRole('button', { name: /all 7 days/i });
    await user.click(preset);
    await waitFor(() => expect(calendarMocks.updateWorkingDays).toHaveBeenCalledTimes(1));
    const payload = calendarMocks.updateWorkingDays.mock.calls[0][0];
    expect(payload.days).toEqual(
      ALL_SEVEN_DAYS.map((is_working_day, day_of_week) => ({ day_of_week, is_working_day })),
    );
  });

  it('saves Monday–Friday with the weekdays preset', async () => {
    calendarMocks.getWorkingDays.mockResolvedValue(
      monFri.map((d) => ({ ...d, is_working_day: true })),
    );
    const user = userEvent.setup();
    render(<WorkingDaysEditor canManage />, { wrapper: wrapper() });
    const preset = await screen.findByRole('button', { name: /weekdays only/i });
    await user.click(preset);
    await waitFor(() => expect(calendarMocks.updateWorkingDays).toHaveBeenCalledTimes(1));
    const payload = calendarMocks.updateWorkingDays.mock.calls[0][0];
    expect(payload.days).toEqual(
      WEEKDAYS_ONLY.map((is_working_day, day_of_week) => ({ day_of_week, is_working_day })),
    );
  });

  it('hides the presets when the viewer cannot manage the calendar', async () => {
    render(<WorkingDaysEditor canManage={false} />, { wrapper: wrapper() });
    await screen.findByText(/working day configuration/i);
    expect(screen.queryByRole('button', { name: /all 7 days/i })).toBeNull();
  });
});
