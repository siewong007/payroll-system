import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { User } from '@/types';
import type { AttendanceRecord } from '@/api/attendance';
import { AuthContext, type AuthContextType } from '@/context/AuthContext';
import {
  classifyCheckInError, deriveTodayState, formatDuration, formatScheduleTime, formatZonedTime,
  parseScanToken, parseScheduleTime, shiftStanding,
} from '@/lib/attendance';
import { CheckInCard } from '@/components/attendance/CheckInCard';
import { userWithRoles } from './support/permissions';

// The camera is unavailable in jsdom; capture the decode callback so a scan
// can be driven from the test instead.
const camera = vi.hoisted(() => ({ onScan: null as ((text: string) => void) | null }));

vi.mock('@/hooks/useQrCameraScanner', async () => {
  const react = await import('react');
  return {
    useQrCameraScanner: (opts: {
      enabled: boolean;
      onDecoded: (rawText: string) => void;
      onReady?: () => void;
    }) => {
      const onDecodedRef = react.useRef(opts.onDecoded);
      const onReadyRef = react.useRef(opts.onReady);
      react.useEffect(() => {
        onDecodedRef.current = opts.onDecoded;
        onReadyRef.current = opts.onReady;
      });
      react.useEffect(() => {
        if (!opts.enabled) return;
        camera.onScan = (text: string) => onDecodedRef.current(text);
        onReadyRef.current?.();
      }, [opts.enabled]);
      return {
        phase: opts.enabled ? 'scanning' : 'idle',
        torchAvailable: false,
        torchOn: false,
        toggleTorch: async () => undefined,
        retry: () => undefined,
      };
    },
  };
});

vi.mock('@/api/attendance', () => ({
  getAttendanceMethod: vi.fn(),
  getMyTodayAttendance: vi.fn(),
  checkInQr: vi.fn(),
  claimQrToken: vi.fn(),
  beginFaceIdCheckIn: vi.fn(),
  checkInFaceId: vi.fn(),
  checkInQrFaceId: vi.fn(),
  checkOut: vi.fn(),
  enrollAttendanceDevice: vi.fn(),
  getMyAttendanceDevices: vi.fn().mockResolvedValue([]),
  issueDeviceChallenge: vi.fn(),
  createPersonalQr: vi.fn(),
}));

vi.mock('@/lib/webauthn', () => ({ getPasskeyCredential: vi.fn() }));
vi.mock('@/api/company', () => ({
  getCompany: vi.fn(), updateCompany: vi.fn(), getCompanyStats: vi.fn(),
}));

import {
  beginFaceIdCheckIn, checkInFaceId, checkInQr, claimQrToken, checkOut, getAttendanceMethod, getMyTodayAttendance,
} from '@/api/attendance';
import { getCompany, getCompanyStats } from '@/api/company';
import { getPasskeyCredential } from '@/lib/webauthn';
import type { AuthenticationResponseJSON } from '@/lib/webauthn';
import { CompanyProfile } from '@/pages/company/CompanyProfile';

// ─── Pure helpers ─────────────────────────────────────────────────────────────

const baseRecord: AttendanceRecord = {
  id: 'r1',
  company_id: 'c1',
  employee_id: 'e1',
  check_in_at: '2026-07-27T01:02:00Z',
  check_out_at: null,
  method: 'qr_code',
  status: 'present',
  latitude: null,
  longitude: null,
  checkout_latitude: null,
  checkout_longitude: null,
  notes: null,
  qr_token_id: null,
  created_by: null,
  hours_worked: null,
  overtime_hours: null,
  is_outside_geofence: null,
  is_offsite_network: null,
  anomaly_flags: [],
  created_at: '2026-07-27T01:02:00Z',
  updated_at: '2026-07-27T01:02:00Z',
};

describe('deriveTodayState', () => {
  it('reports no record as not-checked-in', () => {
    expect(deriveTodayState(null)).toBe('not-checked-in');
  });

  it('reports an open session as checked-in', () => {
    expect(deriveTodayState(baseRecord)).toBe('checked-in');
  });

  it('reports a closed session as checked-out', () => {
    expect(deriveTodayState({ ...baseRecord, check_out_at: '2026-07-27T10:00:00Z' })).toBe('checked-out');
  });

  it('reports the auto-absent placeholder as absent, not checked-out', () => {
    // The cron writes a *closed* row at local midnight. Testing check_out_at
    // first would call this "checked out" and hide the check-in button on the
    // one day the employee most needs it.
    const placeholder: AttendanceRecord = {
      ...baseRecord,
      status: 'absent',
      method: 'manual',
      check_in_at: '2026-07-26T16:00:00Z',
      check_out_at: '2026-07-26T16:00:00Z',
    };
    expect(deriveTodayState(placeholder)).toBe('absent');
  });
});

describe('classifyCheckInError', () => {
  it('separates an off-site rejection from a missing permission', () => {
    // Both mention "location"; only one is fixed by granting permission.
    expect(classifyCheckInError("You are 350m from 'HQ'. Please check in from an approved office location."))
      .toBe('outside-geofence');
    expect(classifyCheckInError('You are outside all approved office locations.')).toBe('outside-geofence');
    expect(classifyCheckInError('Location is required for check-in. Please enable location services.'))
      .toBe('location-permission');
  });

  it('recognises a recorded duplicate', () => {
    expect(classifyCheckInError('You have already checked in today. Please check out first.'))
      .toBe('already-checked-in');
  });

  it('recognises a stale open session and ignores inactive checkout errors', () => {
    expect(classifyCheckInError('You have a check-in from 2026-07-26 that was never checked out. Check out from that session, or ask an administrator to correct it, before checking in today.'))
      .toBe('stale-session');
    expect(classifyCheckInError('Your session from 2026-07-26 is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.'))
      .toBe('stale-session');
    expect(classifyCheckInError('No active check-in found. Please check in before checking out.'))
      .toBe('generic');
  });

  it('recognises a dead QR code and a missing passkey', () => {
    expect(classifyCheckInError('QR code has expired — please refresh the kiosk screen.')).toBe('expired-code');
    expect(classifyCheckInError('This QR code has been revoked — please refresh the kiosk screen.')).toBe('expired-code');
    expect(classifyCheckInError('Code expired, scan the new code on the kiosk')).toBe('expired-code');
    expect(classifyCheckInError('This code is not valid for your workplace')).toBe('wrong-workplace');
    expect(
      classifyCheckInError(
        "You're signed in to Salim Inn. This code is for a different workplace, so scan your own workplace's kiosk.",
      ),
    ).toBe('wrong-workplace');
    expect(classifyCheckInError('This code is invalid or has already been used')).toBe('invalid-or-used');
    expect(classifyCheckInError('No passkeys registered. Add a passkey in your profile to use Face ID check-in.'))
      .toBe('no-passkey');
  });

  it('falls back to generic for anything unrecognised', () => {
    expect(classifyCheckInError('Internal server error')).toBe('generic');
  });
});

describe('parseScanToken', () => {
  it('extracts the token from a fragment kiosk URL and legacy query URL', () => {
    expect(parseScanToken('https://payroll.example/attendance/scan#token=abc123def4567890'))
      .toEqual({ token: 'abc123def4567890' });
    expect(parseScanToken('https://payroll.example/attendance/scan?token=abc123def4567890'))
      .toEqual({ token: 'abc123def4567890' });
  });

  it('accepts a bare token for manual entry', () => {
    expect(parseScanToken('  abc123def4567890  ')).toEqual({ token: 'abc123def4567890' });
  });

  it('rejects a URL that carries no token', () => {
    const result = parseScanToken('https://example.com/');
    expect('error' in result).toBe(true);
  });

  it('rejects unparseable input', () => {
    expect('error' in parseScanToken('hello world')).toBe(true);
    expect('error' in parseScanToken('')).toBe(true);
  });
});

describe('shiftStanding', () => {
  const nineAm = 9 * 60;

  it('is early before the start time', () => {
    expect(shiftStanding(8 * 60 + 50, nineAm, 15)).toEqual({ kind: 'early', minutes: 10 });
  });

  it('is within grace up to and including the cutoff', () => {
    expect(shiftStanding(nineAm + 15, nineAm, 15).kind).toBe('grace');
  });

  it('is late one minute past the cutoff, matching the server rule', () => {
    expect(shiftStanding(nineAm + 16, nineAm, 15)).toEqual({ kind: 'late', minutes: 1 });
  });

  it('is unknown without a schedule', () => {
    expect(shiftStanding(nineAm, null, 15)).toEqual({ kind: 'unknown' });
  });
});

describe('parseScheduleTime and formatDuration', () => {
  it('parses HH:MM:SS and HH:MM', () => {
    expect(parseScheduleTime('09:00:00')).toBe(540);
    expect(parseScheduleTime('17:30')).toBe(1050);
    expect(parseScheduleTime('nonsense')).toBeNull();
    expect(parseScheduleTime(null)).toBeNull();
  });

  it('formats a shift start the same way recorded times are formatted', () => {
    // Both must come from the same locale path, or the card reads
    // "Shift starts 9:00 AM" next to "on the clock since 9:02 am".
    const start = formatScheduleTime('09:00:00');
    const recorded = formatZonedTime('2026-07-27T01:02:00Z', 'Asia/Kuala_Lumpur');
    expect(start).toMatch(/^9:00\s?[ap]m$/i);
    expect(recorded).toMatch(/^9:02\s?[ap]m$/i);
    // Same meridiem casing on both sides.
    expect(/AM|PM/.test(start ?? '')).toBe(/AM|PM/.test(recorded));
  });

  it('formats elapsed time', () => {
    expect(formatDuration(30_000)).toBe('just now');
    expect(formatDuration(48 * 60_000)).toBe('48m');
    expect(formatDuration((3 * 60 + 12) * 60_000)).toBe('3h 12m');
  });
});

// ─── CheckInCard ──────────────────────────────────────────────────────────────

const employee: User = userWithRoles(['employee'], {
  id: 'u1',
  email: 'staff@test.local',
  full_name: 'Siti Employee',
  company_id: 'c1',
  employee_id: 'e1',
});

function makeAuth(user: User | null): AuthContextType {
  return {
    user,
    token: 'test-token',
    login: vi.fn(),
    completeTwoFactorLogin: vi.fn(),
    logout: vi.fn(),
    switchCompany: vi.fn(),
    setSession: vi.fn(),
    isAuthenticated: true,
    isLoading: false,
  };
}

function renderCard(user: User | null = employee) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthContext.Provider value={makeAuth(user)}>
        <MemoryRouter initialEntries={['/portal/profile']}>
          <CheckInCard />
        </MemoryRouter>
      </AuthContext.Provider>
    </QueryClientProvider>,
  );
}

const methodMock = vi.mocked(getAttendanceMethod);
const todayMock = vi.mocked(getMyTodayAttendance);

// A stand-in for a completed WebAuthn assertion. These tests only assert that
// the ceremony ran and that the challenge id was forwarded, so the field values
// are arbitrary — but the shape has to be whole.
const faceIdAssertion: AuthenticationResponseJSON = {
  id: 'cred1',
  rawId: 'cred1',
  type: 'public-key',
  response: {
    authenticatorData: 'AA',
    clientDataJSON: 'AA',
    signature: 'AA',
    userHandle: null,
  },
};

function setMethod(
  method: 'qr_code' | 'face_id',
  geofence: 'none' | 'warn' | 'enforce' = 'none',
  allowSplitShifts = false,
) {
  methodMock.mockResolvedValue({
    method,
    allow_company_override: false,
    is_company_override: false,
    geofence_mode: geofence,
    network_mode: 'none',
    device_mode: 'none',
    device_auto_approve_first: true,
    photo_mode: 'none',
    photo_retention_days: 30,
    allow_split_shifts: allowSplitShifts,
    timezone: 'Asia/Kuala_Lumpur',
    shift_start_time: '09:00:00',
    grace_minutes: 15,
  });
}

beforeEach(() => {
  vi.clearAllMocks();
  camera.onScan = null;
  todayMock.mockResolvedValue({ record: null });
  setMethod('qr_code');
  vi.mocked(claimQrToken).mockResolvedValue({
    expires_at: '2026-12-01T00:00:30Z',
    ttl_seconds: 30,
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('CheckInCard', () => {
  it('shows flexible hours without company shift guidance for open attendance', async () => {
    todayMock.mockResolvedValue({ record: null, schedule: { mode: 'open' } });
    renderCard();
    expect(await screen.findByText('Flexible hours')).toBeInTheDocument();
    expect(screen.queryByText(/shift starts/i)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /clock in|check in/i })).toBeEnabled();
  });

  it('shows the assigned shift and keeps out-of-hours check-in available', async () => {
    todayMock.mockResolvedValue({
      record: null,
      schedule: { mode: 'shift', start_time: '22:00:00', end_time: '07:00:00', overnight: true, outside_hours: true },
    });
    renderCard();
    expect(await screen.findByText(/22:00–07:00/)).toBeInTheDocument();
    expect(screen.getByText('Outside assigned hours. You can still clock in.')).toBeInTheDocument();
    expect(screen.queryByText(/shift starts/i)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /clock in|check in/i })).toBeEnabled();
  });

  it('checks in with a single tap at a Face ID company', async () => {
    setMethod('face_id');
    vi.mocked(beginFaceIdCheckIn).mockResolvedValue({
      challenge_id: 'ch1',
      options: { publicKey: { challenge: 'x' } },
    });
    vi.mocked(getPasskeyCredential).mockResolvedValue(faceIdAssertion);
    vi.mocked(checkInFaceId).mockResolvedValue({ ...baseRecord, method: 'face_id' });

    renderCard();
    const button = await screen.findByRole('button', { name: /check in with face id/i });
    await userEvent.click(button);

    // One tap runs the whole ceremony — challenge, assertion, then the record.
    await waitFor(() => expect(checkInFaceId).toHaveBeenCalledTimes(1));
    expect(vi.mocked(checkInFaceId).mock.calls[0][0]).toBe('ch1');
    expect(checkInQr).not.toHaveBeenCalled();
  });

  it('opens the scanner and checks in without leaving the page at a QR company', async () => {
    setMethod('qr_code');
    vi.mocked(checkInQr).mockResolvedValue(baseRecord);

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));

    const sheet = await screen.findByRole('dialog', { name: /scan attendance qr/i });
    expect(sheet).toBeInTheDocument();

    await waitFor(() => expect(camera.onScan).not.toBeNull());
    // The decode callback comes from the camera, outside React's batching.
    await act(async () => {
      camera.onScan?.('https://payroll.example/attendance/scan#token=abc123def4567890');
    });

    await waitFor(() => expect(checkInQr).toHaveBeenCalledWith('abc123def4567890', undefined, undefined));
    expect(claimQrToken).toHaveBeenCalledWith('abc123def4567890');
    expect(vi.mocked(claimQrToken).mock.invocationCallOrder[0])
      .toBeLessThan(vi.mocked(checkInQr).mock.invocationCallOrder[0]);
    // The sheet closes on success rather than handing off to /attendance/scan.
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it.each(['success', 'failure'] as const)('discards an old claim after closing and reopening the scanner (%s)', async (outcome) => {
    type Claim = Awaited<ReturnType<typeof claimQrToken>>;
    let resolveOld!: (value: Claim) => void;
    let rejectOld!: (reason: Error) => void;
    vi.mocked(claimQrToken).mockReturnValueOnce(new Promise((resolve, reject) => {
      resolveOld = resolve;
      rejectOld = reject;
    }));
    vi.mocked(checkInQr).mockResolvedValue(baseRecord);
    renderCard();

    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBeNull());
    const oldScan = camera.onScan;
    await act(async () => oldScan?.('https://payroll.example/attendance/scan#token=oldtoken00000000'));
    expect(claimQrToken).toHaveBeenCalledWith('oldtoken00000000');
    await userEvent.click(screen.getByRole('button', { name: /close scanner/i }));

    await userEvent.click(screen.getByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBe(oldScan));
    await act(async () => {
      if (outcome === 'success') resolveOld({ expires_at: '2026-12-01T00:00:30Z', ttl_seconds: 30 });
      else rejectOld(new Error('Previous claim failed'));
    });
    expect(checkInQr).not.toHaveBeenCalled();
    expect(screen.queryByText('Previous claim failed')).not.toBeInTheDocument();
    expect(screen.getByRole('dialog', { name: /scan attendance qr/i })).toBeInTheDocument();

    await act(async () => camera.onScan?.('https://payroll.example/attendance/scan#token=newtoken00000000'));
    await waitFor(() => expect(checkInQr).toHaveBeenCalledWith('newtoken00000000', undefined, undefined));
  });

  it('does not submit a decoded scan closed while location was pending', async () => {
    setMethod('qr_code', 'enforce');
    let returnPosition!: PositionCallback;
    vi.stubGlobal('navigator', {
      ...navigator,
      geolocation: { getCurrentPosition: (resolve: PositionCallback) => { returnPosition = resolve; } },
    });
    vi.mocked(checkInQr).mockResolvedValue(baseRecord);
    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBeNull());
    await act(async () => camera.onScan?.('https://payroll.example/attendance/scan#token=oldtoken00000000'));
    expect(claimQrToken).toHaveBeenCalledWith('oldtoken00000000');
    expect(checkInQr).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole('button', { name: /close scanner/i }));
    await act(async () => returnPosition({ coords: { latitude: 3.14, longitude: 101.69 } } as GeolocationPosition));
    expect(checkInQr).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('keeps the camera on after an expired code and auto-retries the next one', async () => {
    setMethod('qr_code');
    vi.mocked(claimQrToken)
      .mockRejectedValueOnce({ response: { data: { error: 'Code expired, scan the new code on the kiosk' } } })
      .mockResolvedValue({ expires_at: '2026-12-01T00:00:30Z', ttl_seconds: 30 });
    vi.mocked(checkInQr).mockResolvedValue(baseRecord);

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBeNull());

    await act(async () => {
      camera.onScan?.('https://payroll.example/attendance/scan#token=oldtoken00000000');
    });

    expect((await screen.findAllByText(/code expired, scan the new code on the kiosk/i)).length).toBeGreaterThan(0);
    expect(screen.getByText(/keep pointing at the kiosk/i)).toBeInTheDocument();
    expect(screen.getByRole('dialog', { name: /scan attendance qr/i })).toBeInTheDocument();
    expect(checkInQr).not.toHaveBeenCalled();

    await act(async () => {
      camera.onScan?.('https://payroll.example/attendance/scan#token=newtoken00000000');
    });

    await waitFor(() => expect(checkInQr).toHaveBeenCalledWith('newtoken00000000', undefined, undefined));
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it('shows the signed-in company on a wrong-workplace code and does not treat it as expired', async () => {
    setMethod('qr_code');
    vi.mocked(claimQrToken).mockRejectedValue({
      response: {
        data: {
          error:
            "You're signed in to Salim Inn. This code is for a different workplace, so scan your own workplace's kiosk.",
        },
      },
    });

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBeNull());

    await act(async () => {
      camera.onScan?.('https://payroll.example/attendance/scan#token=hoteltoken0000000');
    });

    expect(
      (await screen.findAllByText(/you're signed in to salim inn/i)).length,
    ).toBeGreaterThan(0);
    expect(
      screen.getAllByText(/this code is for a different workplace, so scan your own workplace's kiosk/i)
        .length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/keep pointing at the kiosk/i)).not.toBeInTheDocument();
    expect(screen.getByRole('dialog', { name: /scan attendance qr/i })).toBeInTheDocument();
    expect(checkInQr).not.toHaveBeenCalled();
  });

  it('posts pre-warmed coordinates immediately after a successful claim', async () => {
    setMethod('qr_code', 'enforce');
    vi.mocked(checkInQr).mockResolvedValue(baseRecord);
    vi.stubGlobal('navigator', {
      ...navigator,
      geolocation: {
        getCurrentPosition: (ok: PositionCallback) => {
          ok({
            coords: {
              latitude: 3.14,
              longitude: 101.69,
              accuracy: 8,
              altitude: null,
              altitudeAccuracy: null,
              heading: null,
              speed: null,
              toJSON() { return this; },
            },
            timestamp: Date.now(),
          } as GeolocationPosition);
        },
      },
    });

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
    await waitFor(() => expect(camera.onScan).not.toBeNull());

    await act(async () => {
      camera.onScan?.('https://payroll.example/attendance/scan#token=abc123def4567890');
    });

    await waitFor(() => expect(checkInQr).toHaveBeenCalledWith('abc123def4567890', 3.14, 101.69));
    expect(claimQrToken).toHaveBeenCalledWith('abc123def4567890');
  });

  it('does not branch on the check-in method before it has loaded', async () => {
    // A tap while `method` is undefined used to open the QR camera even at a
    // Face ID company, so the button stays disabled until the answer arrives.
    methodMock.mockReturnValue(new Promise(() => { /* never resolves */ }));

    renderCard();
    const button = await screen.findByRole('button', { name: /loading/i });
    expect(button).toBeDisabled();

    await userEvent.click(button);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(beginFaceIdCheckIn).not.toHaveBeenCalled();
  });

  it('still offers check-in when the day carries an auto-absent placeholder', async () => {
    todayMock.mockResolvedValue({
      record: { ...baseRecord, status: 'absent', method: 'manual', check_out_at: baseRecord.check_in_at },
    });

    renderCard();
    expect(await screen.findByRole('button', { name: /^check in$/i })).toBeEnabled();
    expect(screen.getByText(/marked absent today/i)).toBeInTheDocument();
  });

  it('shows a retry card instead of a check-in button when today is unknown', async () => {
    todayMock.mockRejectedValue(new Error('network down'));

    renderCard();
    expect(await screen.findByRole('button', { name: /retry/i })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /check in/i })).not.toBeInTheDocument();
  });

  it('requires a confirming tap before ending an open session', async () => {
    todayMock.mockResolvedValue({ record: baseRecord });
    vi.mocked(checkOut).mockResolvedValue({ ...baseRecord, check_out_at: '2026-07-27T10:00:00Z' });

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /^check out$/i }));

    // A mistap must not end the session — re-check-in on the same day is blocked
    // server-side, so an accidental check-out strands the employee.
    expect(checkOut).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: /tap again to confirm/i }));
    await waitFor(() =>
      expect(checkOut).toHaveBeenCalledWith(undefined, undefined, { expected_record_id: baseRecord.id }),
    );
  });

  it('sends coordinates when the company enforces a geofence', async () => {
    setMethod('face_id', 'enforce');
    const getCurrentPosition = vi.fn((success: PositionCallback) =>
      success({ coords: { latitude: 3.1234, longitude: 101.6543 } } as GeolocationPosition));
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } });

    vi.mocked(beginFaceIdCheckIn).mockResolvedValue({ challenge_id: 'ch1', options: { publicKey: { challenge: 'x' } } });
    vi.mocked(getPasskeyCredential).mockResolvedValue(faceIdAssertion);
    vi.mocked(checkInFaceId).mockResolvedValue({ ...baseRecord, method: 'face_id' });

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /check in with face id/i }));

    await waitFor(() => expect(checkInFaceId).toHaveBeenCalled());
    const call = vi.mocked(checkInFaceId).mock.calls[0];
    expect(call[2]).toBeCloseTo(3.1234);
    expect(call[3]).toBeCloseTo(101.6543);
  });

  it('does not pay for a GPS fix when geofencing is off', async () => {
    setMethod('face_id', 'none');
    const getCurrentPosition = vi.fn();
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } });

    vi.mocked(beginFaceIdCheckIn).mockResolvedValue({ challenge_id: 'ch1', options: { publicKey: { challenge: 'x' } } });
    vi.mocked(getPasskeyCredential).mockResolvedValue(faceIdAssertion);
    vi.mocked(checkInFaceId).mockResolvedValue({ ...baseRecord, method: 'face_id' });

    renderCard();
    await userEvent.click(await screen.findByRole('button', { name: /check in with face id/i }));

    await waitFor(() => expect(checkInFaceId).toHaveBeenCalled());
    expect(getCurrentPosition).not.toHaveBeenCalled();
  });

  it('tells an unlinked account to contact HR instead of offering check-in', async () => {
    renderCard({ ...employee, employee_id: null });
    expect(await screen.findByText(/isn't linked to an employee profile/i)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /check in/i })).not.toBeInTheDocument();
  });

  it.each(['claimQrToken', 'checkInQr'] as const)(
    'closes the scanner, refreshes attendance, and links to history when %s hits a stale open session',
    async (failingCall) => {
      setMethod('qr_code');
      const staleMsg =
        'You have a check-in from 2026-12-14 that was never checked out. Check out from that session, or ask an administrator to correct it, before checking in today.';
      if (failingCall === 'claimQrToken') {
        vi.mocked(claimQrToken).mockRejectedValue({
          response: { data: { error: staleMsg } },
        });
      } else {
        vi.mocked(checkInQr).mockRejectedValue({
          response: { data: { error: staleMsg } },
        });
      }

      renderCard();
      await userEvent.click(await screen.findByRole('button', { name: /^check in$/i }));
      await waitFor(() => expect(camera.onScan).not.toBeNull());
      const todayCallsBefore = todayMock.mock.calls.length;

      await act(async () => {
        camera.onScan?.('https://payroll.example/attendance/scan#token=staletoken000000');
      });

      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
      const alert = await screen.findByRole('alert');
      expect(alert).toHaveTextContent(/check-in from 2026-12-14 that was never checked out/i);
      const historyLink = screen.getByRole('link', { name: /view history/i });
      expect(historyLink).toHaveAttribute('href', '/portal/attendance#attendance-history');
      await waitFor(() => expect(todayMock.mock.calls.length).toBeGreaterThan(todayCallsBefore));
    },
  );

  it('offers split-shift check-in after checkout only when allow_split_shifts is true', async () => {
    const checkedOutRecord: AttendanceRecord = {
      ...baseRecord,
      check_out_at: '2026-07-27T10:00:00Z',
    };
    todayMock.mockResolvedValue({ record: checkedOutRecord });

    setMethod('qr_code', 'none', false);
    const { unmount } = renderCard();
    expect(await screen.findByText(/all done for today/i)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /check in again \(split shift\)/i })).not.toBeInTheDocument();
    unmount();

    setMethod('qr_code', 'none', true);
    renderCard();
    expect(
      await screen.findByRole('button', { name: /check in again \(split shift\)/i }),
    ).toBeEnabled();
  });
});

// ─── Admin landing screen ─────────────────────────────────────────────────────

function renderCompanyProfile(user: User) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthContext.Provider value={makeAuth(user)}>
        <MemoryRouter initialEntries={['/company']}>
          <CompanyProfile />
        </MemoryRouter>
      </AuthContext.Provider>
    </QueryClientProvider>,
  );
}

describe('CompanyProfile check-in card', () => {
  beforeEach(() => {
    // Left pending on purpose: the first case is that the card does not wait for
    // the company payload.
    vi.mocked(getCompany).mockReturnValue(new Promise(() => { /* never resolves */ }));
    vi.mocked(getCompanyStats).mockReturnValue(new Promise(() => { /* never resolves */ }));
  });

  it('offers check-in to staff whose second role keeps them out of the portal', async () => {
    // AppLayout redirects only sole-role employees, so ['employee', 'hr_manager']
    // lands here and never sees the portal home's card. Check-in appears while
    // the company fetch is still in flight — the day's one time-critical action
    // must not queue behind an unrelated request.
    renderCompanyProfile(userWithRoles(['employee', 'hr_manager'], { employee_id: 'e1' }));

    expect(await screen.findByRole('button', { name: /^check in$/i })).toBeEnabled();
  });

  it('leaves the landing screen unchanged for a login with no employee record', () => {
    renderCompanyProfile(userWithRoles(['admin']));

    // Not even the card's "contact HR" state: an admin who was never an employee
    // has nothing to check into, so the page stays exactly as it was.
    expect(screen.queryByRole('button', { name: /check in/i })).not.toBeInTheDocument();
    expect(screen.queryByText(/isn't linked to an employee profile/i)).not.toBeInTheDocument();
  });
});
