import { StrictMode } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AuthContext, type AuthContextType } from '@/context/AuthContext';
import { userWithRoles } from './support/permissions';

const mockNavigate = vi.hoisted(() => vi.fn());

vi.mock('react-router', async () => {
  const actual = await vi.importActual<typeof import('react-router')>('react-router');
  return {
    ...actual,
    useNavigate: () => mockNavigate,
  };
});

vi.mock('@/api/attendance', () => ({
  getAttendanceMethod: vi.fn(),
  checkInQr: vi.fn(),
  claimQrToken: vi.fn(),
}));

vi.mock('@/api/notifications', () => ({
  getNotifications: vi.fn(),
  getNotificationCount: vi.fn(),
  markAsRead: vi.fn(),
  markAllRead: vi.fn(),
  deleteNotification: vi.fn(),
  getNotificationPreferences: vi.fn(),
  updateNotificationPreferences: vi.fn(),
}));

vi.mock('@/components/pwa/NotificationActivationCard', () => ({
  NotificationActivationCard: () => null,
}));

import { checkInQr, claimQrToken, getAttendanceMethod } from '@/api/attendance';
import { getNotificationCount, getNotifications, markAsRead } from '@/api/notifications';
import { AttendanceScanPage } from '@/pages/attendance/AttendanceScanPage';
import { Notifications } from '@/pages/portal/Notifications';

function authContextValue(overrides: Partial<AuthContextType['user']> = {}): AuthContextType {
  const user = userWithRoles(['employee'], {
    id: 'user-1',
    company_id: 'company-1',
    employee_id: 'emp-1',
    ...overrides,
  });
  return {
    user,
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

describe('AttendanceScanPage under StrictMode', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    sessionStorage.clear();
    window.history.replaceState(null, '', '/');
    vi.mocked(getAttendanceMethod).mockResolvedValue({
      method: 'qr_code',
      geofence_mode: 'none',
    } as Awaited<ReturnType<typeof getAttendanceMethod>>);
    vi.mocked(claimQrToken).mockResolvedValue({
      expires_at: '2026-07-01T01:00:30Z',
      ttl_seconds: 30,
    });
    vi.mocked(checkInQr).mockResolvedValue({
      id: 'att-1',
      company_id: 'company-1',
      employee_id: 'emp-1',
      check_in_at: '2026-07-01T01:00:00Z',
      check_out_at: null,
      method: 'qr_code',
      status: 'present',
      latitude: null,
      longitude: null,
      checkout_latitude: null,
      checkout_longitude: null,
      geofence_status: null,
      distance_meters: null,
      network_status: null,
      network_name: null,
      notes: null,
    } as unknown as Awaited<ReturnType<typeof checkInQr>>);
  });

  afterEach(() => vi.unstubAllGlobals());

  it('completes QR check-in under StrictMode without asking for location when disabled', async () => {
    const getCurrentPosition = vi.fn();
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } });
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <StrictMode>
        <QueryClientProvider client={qc}>
          <AuthContext.Provider value={authContextValue()}>
            <MemoryRouter initialEntries={['/attendance/scan#token=qr-strict-123']}>
              <AttendanceScanPage />
            </MemoryRouter>
          </AuthContext.Provider>
        </QueryClientProvider>
      </StrictMode>,
    );

    await waitFor(() => {
      expect(checkInQr).toHaveBeenCalledWith('qr-strict-123', undefined, undefined);
    });
    expect(getCurrentPosition).not.toHaveBeenCalled();
  });

  it('reserves the code while policy loads, then requests location only for a geofenced company', async () => {
    type Policy = Awaited<ReturnType<typeof getAttendanceMethod>>;
    let completePolicy!: (value: Policy) => void;
    vi.mocked(getAttendanceMethod).mockReturnValue(new Promise((resolve) => { completePolicy = resolve; }));
    const getCurrentPosition = vi.fn((resolve: PositionCallback) => {
      resolve({ coords: { latitude: 3.14, longitude: 101.69 } } as GeolocationPosition);
    });
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } });

    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <AuthContext.Provider value={authContextValue()}>
          <MemoryRouter initialEntries={['/attendance/scan#token=qr-geofenced']}>
            <AttendanceScanPage />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );

    await waitFor(() => expect(claimQrToken).toHaveBeenCalledWith('qr-geofenced'));
    expect(getCurrentPosition).not.toHaveBeenCalled();
    expect(checkInQr).not.toHaveBeenCalled();
    await act(async () => completePolicy({ method: 'qr_code', geofence_mode: 'enforce' } as Policy));
    expect(getCurrentPosition).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(checkInQr).toHaveBeenCalledWith('qr-geofenced', 3.14, 101.69));
  });

  it('offers a retry without requesting location or submitting if policy fails to load', async () => {
    const getCurrentPosition = vi.fn();
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } });
    vi.mocked(getAttendanceMethod).mockRejectedValueOnce(new Error('Policy temporarily unavailable'));
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <AuthContext.Provider value={authContextValue()}>
          <MemoryRouter initialEntries={['/attendance/scan#token=qr-policy-failed']}>
            <AttendanceScanPage />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );
    expect(await screen.findByText('Policy temporarily unavailable')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /retry|try again/i })).toBeInTheDocument();
    expect(claimQrToken).toHaveBeenCalledWith('qr-policy-failed');
    expect(getCurrentPosition).not.toHaveBeenCalled();
    expect(checkInQr).not.toHaveBeenCalled();
  });

  it('stores fragment token in sessionStorage when unauthenticated without leaking it in login redirect', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    window.history.replaceState(null, '', '/attendance/scan#token=qr-anon-secret');
    render(
      <QueryClientProvider client={qc}>
        <AuthContext.Provider
          value={{ ...authContextValue(), user: null, token: null, isAuthenticated: false }}
        >
          <MemoryRouter initialEntries={['/attendance/scan#token=qr-anon-secret']}>
            <AttendanceScanPage />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(mockNavigate).toHaveBeenCalledWith(
        '/login?redirect=%2Fattendance%2Fscan',
        { replace: true },
      );
    });
    expect(sessionStorage.getItem('pending_attendance_qr_token')).toBe('qr-anon-secret');
    expect(window.location.hash).toBe('');
  });
});

describe('Notifications filter & permission-aware routing', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    sessionStorage.clear();
    window.history.replaceState(null, '', '/');
    vi.mocked(markAsRead).mockResolvedValue({ ok: true });
    vi.mocked(getNotificationCount).mockResolvedValue({ unread: 2, total: 2 });
    vi.mocked(getNotifications).mockResolvedValue([
      {
        id: 'n-submit',
        user_id: 'user-1',
        company_id: 'company-1',
        notification_type: 'leave_submitted',
        title: 'Leave request submitted',
        message: 'Aisyah submitted annual leave',
        entity_type: 'leave_request',
        entity_id: 'lr-1',
        is_read: false,
        read_at: null,
        created_at: '2026-07-01T02:00:00Z',
      },
      {
        id: 'n-approved',
        user_id: 'user-1',
        company_id: 'company-1',
        notification_type: 'leave_approved',
        title: 'Your leave was approved',
        message: 'Approved by manager',
        entity_type: 'leave_request',
        entity_id: 'lr-2',
        is_read: false,
        read_at: null,
        created_at: '2026-07-01T03:00:00Z',
      },
    ]);
  });

  it('passes unreadOnly flag on tab switch and gates /approvals vs /portal routes by permissions and employee_id', async () => {
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <AuthContext.Provider
          value={authContextValue({
            roles: ['hr_manager'],
            permissions: ['view_approvals'],
            employee_id: null,
          })}
        >
          <MemoryRouter initialEntries={['/notifications']}>
            <Notifications />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );

    const submittedBtn = await screen.findByText('Leave request submitted');
    expect(getNotifications).toHaveBeenCalledWith({
      unread_only: false,
      limit: 50,
      offset: 0,
      category: undefined,
    });

    await user.click(submittedBtn);
    expect(mockNavigate).toHaveBeenCalledWith('/approvals?tab=leave');

    mockNavigate.mockClear();
    await user.click(screen.getByText('Your leave was approved'));
    expect(mockNavigate).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Unread' }));
    await waitFor(() => {
      expect(getNotifications).toHaveBeenCalledWith({
        unread_only: true,
        limit: 50,
        offset: 0,
        category: undefined,
      });
    });
  });

  it('routes non-approver employees with leave_submitted away from /approvals', async () => {
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <AuthContext.Provider
          value={authContextValue({
            roles: ['employee'],
            permissions: [],
            employee_id: 'emp-1',
          })}
        >
          <MemoryRouter initialEntries={['/notifications']}>
            <Notifications />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );

    await user.click(await screen.findByText('Leave request submitted'));
    expect(mockNavigate).toHaveBeenCalledWith('/portal/leave');
  });
});
