import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AttendanceRecord } from '@/api/attendance';
import { AuthContext, type AuthContextType } from '@/context/AuthContext';
import type { AppRole, User } from '@/types';
import { userWithRoles } from './support/permissions';

const attendanceApiMocks = vi.hoisted(() => ({
  getAttendanceMethod: vi.fn(),
  getMyAttendance: vi.fn(),
  getMyTodayAttendance: vi.fn(),
  updateAttendanceRecord: vi.fn(),
}));

const portalApiMocks = vi.hoisted(() => ({
  getMyShifts: vi.fn(),
  exportMyShiftsIcs: vi.fn(),
}));

vi.mock('@/api/attendance', async () => {
  const actual = await vi.importActual<typeof import('@/api/attendance')>('@/api/attendance');
  return {
    ...actual,
    ...attendanceApiMocks,
  };
});

vi.mock('@/api/portal', async () => {
  const actual = await vi.importActual<typeof import('@/api/portal')>('@/api/portal');
  return {
    ...actual,
    ...portalApiMocks,
  };
});

vi.mock('@/components/attendance/CheckInCard', () => ({
  CheckInCard: () => <div>Check-in card</div>,
}));

vi.mock('@/components/portal/PortalBreakCard', () => ({
  PortalBreakCard: () => null,
}));

vi.mock('@/components/portal/PortalShiftSwapsCard', () => ({
  PortalShiftSwapsCard: () => null,
}));

import { MyAttendance } from '@/pages/portal/MyAttendance';

const historyRecord: AttendanceRecord = {
  id: 'rec-late-1',
  company_id: 'company-1',
  employee_id: 'emp-1',
  check_in_at: '2026-12-26T06:52:00Z',
  check_out_at: '2026-12-26T06:52:00Z',
  method: 'qr_code',
  status: 'late',
  latitude: null,
  longitude: null,
  checkout_latitude: null,
  checkout_longitude: null,
  notes: null,
  qr_token_id: null,
  created_by: null,
  hours_worked: '0',
  overtime_hours: '0',
  is_outside_geofence: false,
  is_offsite_network: null,
  anomaly_flags: [],
  created_at: '2026-12-26T06:52:00Z',
  updated_at: '2026-12-26T06:52:00Z',
};

function authValue(roles: AppRole[], overrides: Partial<User> = {}): AuthContextType {
  return {
    user: userWithRoles(roles, {
      full_name: 'Salim Manager',
      company_id: 'company-1',
      employee_id: 'emp-1',
      ...overrides,
    }),
    token: 'token-1',
    isAuthenticated: true,
    isLoading: false,
    login: vi.fn(),
    completeTwoFactorLogin: vi.fn(),
    logout: vi.fn(),
    setSession: vi.fn(),
    switchCompany: vi.fn(),
  };
}

function renderPage(roles: AppRole[], overrides: Partial<User> = {}) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthContext.Provider value={authValue(roles, overrides)}>
        <MemoryRouter initialEntries={['/my/attendance']}>
          <MyAttendance />
        </MemoryRouter>
      </AuthContext.Provider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  attendanceApiMocks.getAttendanceMethod.mockReset().mockResolvedValue({
    method: 'qr_code',
    allow_company_override: false,
    is_company_override: false,
    geofence_mode: 'none',
    network_mode: 'none',
    device_mode: 'none',
    device_auto_approve_first: false,
    photo_mode: 'none',
    photo_retention_days: 7,
    allow_split_shifts: false,
    timezone: 'Asia/Kuala_Lumpur',
    shift_start_time: null,
    grace_minutes: null,
  });
  attendanceApiMocks.getMyTodayAttendance.mockReset().mockResolvedValue({ record: historyRecord });
  attendanceApiMocks.getMyAttendance.mockReset().mockResolvedValue({
    data: [historyRecord],
    total: 1,
    page: 1,
    per_page: 25,
    total_pages: 1,
  });
  attendanceApiMocks.updateAttendanceRecord.mockReset().mockResolvedValue(historyRecord);
  portalApiMocks.getMyShifts.mockReset().mockResolvedValue({ days: [] });
  portalApiMocks.exportMyShiftsIcs.mockReset().mockResolvedValue(undefined);
});

describe('My Attendance history self-edit', () => {
  it.each(['manager', 'admin', 'super_admin'] as const)(
    'lets a %s open Edit Attendance from a history row',
    async (role) => {
      const user = userEvent.setup();
      renderPage([role]);

      const edit = await screen.findByRole('button', { name: /edit record/i });
      await user.click(edit);

      expect(await screen.findByRole('heading', { name: /edit attendance/i })).toBeInTheDocument();
      expect(screen.getByText('Salim Manager')).toBeInTheDocument();
      expect(screen.getByLabelText(/reason for correction/i)).toBeInTheDocument();
    },
  );

  it.each(['employee', 'hr_manager', 'payroll_admin'] as const)(
    'keeps history read-only for a %s',
    async (role) => {
      renderPage([role]);

      expect(await screen.findByText(/attendance history/i)).toBeInTheDocument();
      expect(screen.queryByRole('button', { name: /edit record/i })).not.toBeInTheDocument();
    },
  );

  it('requires a correction reason and refreshes history after a manager saves', async () => {
    const user = userEvent.setup();
    renderPage(['manager']);

    await user.click(await screen.findByRole('button', { name: /edit record/i }));
    await user.type(screen.getByLabelText(/reason for correction/i), '   ');
    await user.click(screen.getByRole('button', { name: /save changes/i }));

    expect(await screen.findByText(/please give a reason for this correction/i)).toBeInTheDocument();
    expect(attendanceApiMocks.updateAttendanceRecord).not.toHaveBeenCalled();

    await user.clear(screen.getByLabelText(/reason for correction/i));
    await user.type(screen.getByLabelText(/reason for correction/i), 'Corrected clock-out');
    attendanceApiMocks.getMyAttendance.mockClear();
    attendanceApiMocks.getMyTodayAttendance.mockClear();
    await user.click(screen.getByRole('button', { name: /save changes/i }));

    await waitFor(() => expect(attendanceApiMocks.updateAttendanceRecord).toHaveBeenCalledOnce());
    expect(attendanceApiMocks.updateAttendanceRecord.mock.calls[0][0]).toBe('rec-late-1');
    expect(attendanceApiMocks.updateAttendanceRecord.mock.calls[0][1]).toMatchObject({
      reason: 'Corrected clock-out',
    });
    await waitFor(() => expect(attendanceApiMocks.getMyAttendance).toHaveBeenCalled());
    await waitFor(() => expect(attendanceApiMocks.getMyTodayAttendance).toHaveBeenCalled());
  });
});
