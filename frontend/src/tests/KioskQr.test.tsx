import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const kioskMocks = vi.hoisted(() => ({
  fetchKioskQr: vi.fn(),
  submitKioskCheckIn: vi.fn(),
  verifyKioskPin: vi.fn(),
}));
const qrMocks = vi.hoisted(() => ({ toCanvas: vi.fn() }));

vi.mock('@/api/kiosk', () => ({
  fetchKioskQr: kioskMocks.fetchKioskQr,
  submitKioskCheckIn: kioskMocks.submitKioskCheckIn,
  verifyKioskPin: kioskMocks.verifyKioskPin,
}));
// jsdom has no 2D canvas, and the QR bitmap is not what these tests are about.
vi.mock('qrcode', () => ({ default: { toCanvas: qrMocks.toCanvas } }));

import { AttendanceKioskPublic } from '@/pages/attendance/AttendanceKioskPublic';

/** Monotonic clock the component reads through `performance.now()`. */
let clock = 0;

function renderKiosk() {
  return render(
    <MemoryRouter initialEntries={['/kiosk/secret-1']}>
      <Routes>
        <Route path="/kiosk/:kioskKey" element={<AttendanceKioskPublic />} />
      </Routes>
    </MemoryRouter>,
  );
}

async function advance(ms: number) {
  clock += ms;
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  clock = 0;
  localStorage.clear();
  sessionStorage.clear();
  vi.spyOn(performance, 'now').mockImplementation(() => clock);
  kioskMocks.fetchKioskQr.mockReset();
  kioskMocks.submitKioskCheckIn.mockReset();
  kioskMocks.verifyKioskPin.mockReset();
  qrMocks.toCanvas.mockReset();
});

afterEach(() => {
  // Restore the spy before the fake timers, or the fake `performance.now` gets
  // put back onto the real object.
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe('public kiosk QR lifecycle', () => {
  it('drives the countdown from ttl_seconds, ignoring a skewed device clock', async () => {
    // The tablet's clock runs five minutes fast, so the server's absolute
    // `expires_at` is already in the past the instant the token arrives. That
    // used to read as "expired", and the expiry effect minted again immediately
    // — for as long as the kiosk was powered on.
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-1',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-1',
      expires_at: new Date(Date.now() - 5 * 60_000).toISOString(),
      ttl_seconds: 300,
    });

    renderKiosk();
    await advance(0);

    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);
    expect(screen.getByText('300s')).toBeInTheDocument();

    await advance(60_000);
    expect(screen.getByText('240s')).toBeInTheDocument();
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);

    // One refresh, armed a guard interval before the server deadline.
    await advance(240_000);
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(2);
  });

  it('falls back to a usable TTL when the server reports zero', async () => {
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-1',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-1',
      expires_at: new Date().toISOString(),
      ttl_seconds: 0,
    });

    renderKiosk();
    await advance(0);

    // A zero TTL must degrade to a short countdown, not to an instantly expired
    // token that re-mints on every tick.
    expect(screen.getByText('60s')).toBeInTheDocument();
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);
  });

  it('holds a short backoff retry to the minimum mint interval', async () => {
    kioskMocks.fetchKioskQr.mockRejectedValue(new Error('network down'));

    renderKiosk();
    await advance(0);

    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/Retrying in 2s/)).toBeInTheDocument();

    // The backoff asks for 2 s; the floor defers it rather than dropping it, so
    // the kiosk still recovers but can never mint twice inside five seconds.
    await advance(2_500);
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);

    await advance(2_600);
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(2);
  });

  it('stops permanently on a revoked kiosk credential', async () => {
    kioskMocks.fetchKioskQr.mockRejectedValue({ response: { status: 401 } });

    renderKiosk();
    await advance(0);

    expect(screen.getByText(/This kiosk has been disconnected/)).toBeInTheDocument();

    await advance(600_000);
    expect(kioskMocks.fetchKioskQr).toHaveBeenCalledTimes(1);
  });

  it('scrubs a legacy /kiosk/:kioskKey URL path via history.replaceState', async () => {
    const replaceSpy = vi.spyOn(window.history, 'replaceState');
    window.history.replaceState(null, '', '/kiosk/legacy-secret');
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-1',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-1',
      expires_at: new Date().toISOString(),
      ttl_seconds: 300,
    });

    renderKiosk();
    await advance(0);

    expect(replaceSpy).toHaveBeenCalledWith(null, '', '/kiosk');
    expect(window.location.pathname).toBe('/kiosk');
    window.history.replaceState(null, '', '/');
  });

  it('clears fixed inline px dimensions written by qrcode and sets dark body/theme chrome', async () => {
    const prevBg = document.body.style.backgroundColor;
    document.body.style.backgroundColor = 'rgb(243, 244, 246)';
    const themeMeta = document.createElement('meta');
    themeMeta.name = 'theme-color';
    themeMeta.setAttribute('content', '#1B2E4B');
    document.head.appendChild(themeMeta);

    qrMocks.toCanvas.mockImplementation((canvas: HTMLCanvasElement) => {
      canvas.width = 400;
      canvas.height = 400;
      canvas.style.width = '400px';
      canvas.style.height = '400px';
      return Promise.resolve();
    });
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-1',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-1',
      expires_at: new Date().toISOString(),
      ttl_seconds: 300,
    });

    try {
      const { unmount } = renderKiosk();
      await advance(0);

      expect(qrMocks.toCanvas).toHaveBeenCalledTimes(1);
      const canvas = screen.getByRole('img', { name: 'Attendance Kiosk' }) as HTMLCanvasElement;
      expect(canvas.style.width).toBe('');
      expect(canvas.style.height).toBe('');
      expect(canvas).toHaveClass('!w-full', '!h-auto', 'max-w-full');

      const main = screen.getByRole('main');
      expect(main).toHaveClass('overflow-x-clip');
      expect(main).not.toHaveClass('safe-area-top', 'safe-area-bottom');

      expect(document.documentElement.getAttribute('data-kiosk-dark')).toBe('true');
      expect(document.body.style.backgroundColor).toBe('rgb(243, 244, 246)');
      expect(themeMeta.getAttribute('content')).toBe('#030712');

      unmount();
      expect(document.documentElement.hasAttribute('data-kiosk-dark')).toBe(false);
      expect(document.body.style.backgroundColor).toBe('rgb(243, 244, 246)');
      expect(themeMeta.getAttribute('content')).toBe('#1B2E4B');
    } finally {
      document.head.removeChild(themeMeta);
      document.body.style.backgroundColor = prevBg;
    }
  });

  it('displays company metadata, remembers kiosk credential on demand, and gates mode switch with PIN', async () => {
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-pin',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-pin',
      expires_at: new Date().toISOString(),
      ttl_seconds: 30,
      company_name: 'Grand Horizon Hotel',
      timezone: 'Asia/Kuala_Lumpur',
      pin_locked: true,
    });
    kioskMocks.verifyKioskPin
      .mockRejectedValueOnce(new Error('bad pin'))
      .mockResolvedValueOnce({ valid: true });

    renderKiosk();
    await advance(0);

    expect(screen.getByText('Grand Horizon Hotel')).toBeInTheDocument();

    // Remember this kiosk writes the secret into localStorage; Unpair clears it (after PIN unlock).
    const rememberBox = screen.getByRole('checkbox', { name: /remember this kiosk/i });
    fireEvent.click(rememberBox);
    expect(localStorage.getItem('kiosk_remember_v1')).toBe('1');
    expect(localStorage.getItem('kiosk_secret_v1')).toBe('secret-1');

    // Switching to Camera Check-In opens PIN unlock dialog when pin_locked is true.
    fireEvent.click(screen.getByRole('button', { name: /camera check-in/i }));
    const dialog = screen.getByRole('dialog', { name: /enter kiosk pin/i });
    const pinInput = within(dialog).getByLabelText(/4–8 digit pin/i);
    fireEvent.change(pinInput, { target: { value: '0000' } });
    fireEvent.click(within(dialog).getByRole('button', { name: /unlock kiosk mode/i }));
    await advance(0);
    expect(kioskMocks.verifyKioskPin).toHaveBeenCalledWith('secret-1', '0000');
    expect(within(dialog).getByRole('alert')).toBeInTheDocument();

    fireEvent.change(pinInput, { target: { value: '1357' } });
    fireEvent.click(within(dialog).getByRole('button', { name: /unlock kiosk mode/i }));
    await advance(0);
    expect(kioskMocks.verifyKioskPin).toHaveBeenCalledWith('secret-1', '1357');
    expect(screen.queryByRole('dialog', { name: /enter kiosk pin/i })).not.toBeInTheDocument();

    // Unchecking "Remember this kiosk" when pin_locked is true also requires PIN unlock before clearing storage.
    kioskMocks.verifyKioskPin.mockResolvedValueOnce({ valid: true });
    fireEvent.click(rememberBox);
    expect(localStorage.getItem('kiosk_remember_v1')).toBe('1');
    const unrememberDialog = screen.getByRole('dialog', { name: /enter kiosk pin/i });
    const unrememberPin = within(unrememberDialog).getByLabelText(/4–8 digit pin/i);
    fireEvent.change(unrememberPin, { target: { value: '1357' } });
    fireEvent.click(within(unrememberDialog).getByRole('button', { name: /unlock kiosk mode/i }));
    await advance(0);
    expect(kioskMocks.verifyKioskPin).toHaveBeenLastCalledWith('secret-1', '1357');
    expect(localStorage.getItem('kiosk_remember_v1')).toBeNull();
    expect(localStorage.getItem('kiosk_secret_v1')).toBeNull();
  });
});
