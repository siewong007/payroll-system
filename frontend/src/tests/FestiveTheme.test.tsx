import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ThemeProvider } from '@/context/ThemeProvider';
import { FestiveAmbientLayer } from '@/components/ui/FestiveAmbientLayer';
import { FestiveThemeSwitcher } from '@/components/ui/FestiveThemeSwitcher';
import { AuthLayout } from '@/components/layout/AuthLayout';
import { LegalPage } from '@/pages/legal/LegalPage';
import { HelpCentre } from '@/pages/help/HelpCentre';
import { CommandPalette } from '@/components/ui/CommandPalette';
import { AttendanceKioskPublic } from '@/pages/attendance/AttendanceKioskPublic';
import {
  FESTIVE_MOTION_STORAGE_KEY,
  FESTIVE_STORAGE_KEY,
  getMetaThemeColor,
  resolveAutoFestiveTheme,
} from '@/lib/festiveThemes';

const authMocks = vi.hoisted(() => ({
  useAuth: vi.fn(),
}));

const kioskMocks = vi.hoisted(() => ({
  fetchKioskQr: vi.fn(),
  submitKioskCheckIn: vi.fn(),
  verifyKioskPin: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({
  useAuth: authMocks.useAuth,
}));

vi.mock('@/api/kiosk', () => ({
  fetchKioskQr: kioskMocks.fetchKioskQr,
  submitKioskCheckIn: kioskMocks.submitKioskCheckIn,
  verifyKioskPin: kioskMocks.verifyKioskPin,
}));

vi.mock('qrcode', () => ({
  default: { toCanvas: vi.fn().mockResolvedValue(undefined) },
}));

vi.mock('@/api/employees', () => ({
  getEmployees: vi.fn().mockResolvedValue({ data: [], total: 0 }),
}));

vi.mock('@/api/admin', () => ({
  getMyCompanies: vi.fn().mockResolvedValue([]),
}));

function createMockMatchMedia(reducedMotion = false, dark = false) {
  return vi.fn().mockImplementation((query: string) => ({
    matches:
      query === '(prefers-reduced-motion: reduce)'
        ? reducedMotion
        : query === '(prefers-color-scheme: dark)'
          ? dark
          : false,
    media: query,
    onchange: null,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }));
}

function createCanvasCtxMock() {
  const grad = { addColorStop: vi.fn() };
  return {
    clearRect: vi.fn(),
    setTransform: vi.fn(),
    save: vi.fn(),
    restore: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    strokeRect: vi.fn(),
    createRadialGradient: vi.fn(() => grad),
  } as unknown as CanvasRenderingContext2D;
}

const originalMatchMedia = window.matchMedia;
const originalDpr = window.devicePixelRatio;

describe('FestiveTheme system', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.removeItem(FESTIVE_STORAGE_KEY);
    localStorage.removeItem(FESTIVE_MOTION_STORAGE_KEY);
    localStorage.removeItem('payroll-appearance');
    document.documentElement.classList.remove('dark', 'theme-switching');
    document.documentElement.removeAttribute('data-festive-theme');
    window.matchMedia = createMockMatchMedia(false, false);
    authMocks.useAuth.mockReturnValue({
      user: null,
      isAuthenticated: false,
      isLoading: false,
      switchCompany: vi.fn(),
    });
  });

  afterEach(() => {
    window.matchMedia = originalMatchMedia;
    Object.defineProperty(window, 'devicePixelRatio', {
      value: originalDpr,
      configurable: true,
    });
    vi.useRealTimers();
    vi.restoreAllMocks();
    document.documentElement.classList.remove('dark', 'theme-switching');
    document.documentElement.removeAttribute('data-festive-theme');
    localStorage.removeItem(FESTIVE_STORAGE_KEY);
    localStorage.removeItem(FESTIVE_MOTION_STORAGE_KEY);
    localStorage.removeItem('payroll-appearance');
  });

  it('resolves seasonal calendar windows accurately for Malaysia', () => {
    expect(resolveAutoFestiveTheme(new Date(2026, 11, 25))).toBe('christmas');
    expect(resolveAutoFestiveTheme(new Date(2026, 11, 31))).toBe('new_year');
    expect(resolveAutoFestiveTheme(new Date(2027, 0, 1))).toBe('new_year');
    expect(resolveAutoFestiveTheme(new Date(2026, 2, 20))).toBe('hari_raya');
    expect(resolveAutoFestiveTheme(new Date(2026, 10, 8))).toBe('deepavali');
    expect(resolveAutoFestiveTheme(new Date(2026, 5, 15))).toBe('none');
  });

  it('defaults to none, switches across all 4 festivals, updates theme-color, and clears theme-switching', async () => {
    const user = userEvent.setup();
    const themeMeta = document.createElement('meta');
    themeMeta.name = 'theme-color';
    themeMeta.setAttribute('content', '#1B2E4B');
    document.head.appendChild(themeMeta);

    try {
      render(
        <ThemeProvider>
          <FestiveAmbientLayer />
          <FestiveThemeSwitcher variant="panel" />
        </ThemeProvider>,
      );

      expect(document.documentElement.hasAttribute('data-festive-theme')).toBe(false);
      expect(document.querySelector('[data-festive-layer]')).toBeNull();
      expect(themeMeta.getAttribute('content')).toBe('#1B2E4B');

      const targets: { label: string; attr: string; color: string }[] = [
        { label: 'Christmas', attr: 'christmas', color: getMetaThemeColor('light', 'christmas') },
        { label: 'New Year', attr: 'new_year', color: getMetaThemeColor('light', 'new_year') },
        { label: 'Hari Raya', attr: 'hari_raya', color: getMetaThemeColor('light', 'hari_raya') },
        { label: 'Deepavali', attr: 'deepavali', color: getMetaThemeColor('light', 'deepavali') },
      ];

      for (const item of targets) {
        await user.click(screen.getByRole('radio', { name: item.label }));
        expect(document.documentElement.getAttribute('data-festive-theme')).toBe(item.attr);
        expect(localStorage.getItem(FESTIVE_STORAGE_KEY)).toBe(item.attr);
        expect(themeMeta.getAttribute('content')).toBe(item.color);
        expect(document.querySelector('[data-festive-layer]')).not.toBeNull();
      }

      await user.click(screen.getByRole('radio', { name: 'Default' }));
      expect(document.documentElement.hasAttribute('data-festive-theme')).toBe(false);
      expect(document.querySelector('[data-festive-layer]')).toBeNull();
      expect(themeMeta.getAttribute('content')).toBe('#1B2E4B');
    } finally {
      document.head.removeChild(themeMeta);
    }
  });

  it('removes transient theme-switching class after 180ms', async () => {
    vi.useFakeTimers();
    localStorage.setItem(FESTIVE_STORAGE_KEY, 'none');

    render(
      <ThemeProvider>
        <FestiveThemeSwitcher variant="panel" />
      </ThemeProvider>,
    );

    const christmasRadio = screen.getByRole('radio', { name: 'Christmas' });
    act(() => {
      christmasRadio.click();
    });
    expect(document.documentElement.classList.contains('theme-switching')).toBe(true);

    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(document.documentElement.classList.contains('theme-switching')).toBe(false);
  });

  it('renders FestiveAmbientLayer strictly non-blocking, HiDPI scaled, and stops canvas when effects are toggled off', async () => {
    const user = userEvent.setup();
    const ctxMock = createCanvasCtxMock();
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctxMock);
    Object.defineProperty(window, 'devicePixelRatio', { value: 2, configurable: true });
    localStorage.setItem(FESTIVE_STORAGE_KEY, 'christmas');

    render(
      <ThemeProvider>
        <FestiveAmbientLayer />
        <FestiveThemeSwitcher variant="panel" />
      </ThemeProvider>,
    );

    const layer = document.querySelector('[data-festive-layer="true"]') as HTMLElement;
    expect(layer).not.toBeNull();
    expect(layer).toHaveClass('pointer-events-none', 'z-0', 'no-print');
    expect(layer).toHaveAttribute('aria-hidden', 'true');
    expect(ctxMock.setTransform).toHaveBeenCalledWith(2, 0, 0, 2, 0, 0);

    const toggleBtn = screen.getByRole('button', { name: /Ambient effects/i });
    expect(toggleBtn).toHaveAttribute('aria-pressed', 'true');

    await user.click(toggleBtn);
    expect(localStorage.getItem(FESTIVE_MOTION_STORAGE_KEY)).toBe('false');
    expect(document.querySelector('[data-festive-layer="true"]')).toBeNull();
    expect(document.querySelector('[data-festive-accent-bar="true"]')).not.toBeNull();
  });

  it('draws a single static frame and schedules zero requestAnimationFrame when prefers-reduced-motion matches', () => {
    window.matchMedia = createMockMatchMedia(true, false);
    const ctxMock = createCanvasCtxMock();
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctxMock);
    const rafSpy = vi.spyOn(window, 'requestAnimationFrame');
    localStorage.setItem(FESTIVE_STORAGE_KEY, 'christmas');

    render(
      <ThemeProvider>
        <FestiveAmbientLayer />
      </ThemeProvider>,
    );

    expect(ctxMock.clearRect).toHaveBeenCalledTimes(1);
    expect(rafSpy).not.toHaveBeenCalled();
  });

  it('exposes popover festive switcher without combobox elements on AuthLayout, LegalPage, and public HelpCentre', async () => {
    const user = userEvent.setup();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    const { unmount } = render(
      <QueryClientProvider client={client}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/login']}>
            <AuthLayout>
              <div>Login Body</div>
            </AuthLayout>
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    // LanguageSwitcher is the only combobox so E2E selectors keep targeting it.
    expect(screen.getAllByRole('combobox')).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Seasonal Theme' }));
    await user.click(screen.getByRole('radio', { name: 'Hari Raya' }));
    expect(document.documentElement.getAttribute('data-festive-theme')).toBe('hari_raya');
    unmount();

    const legal = render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/terms']}>
          <Routes>
            <Route path="/terms" element={<LegalPage />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );
    expect(screen.getByRole('button', { name: 'Seasonal Theme' })).toBeInTheDocument();
    legal.unmount();

    render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/help']}>
          <Routes>
            <Route path="/help" element={<HelpCentre audience="public" />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );
    expect(screen.getByRole('button', { name: 'Seasonal Theme' })).toBeInTheDocument();
  });

  it('keeps AttendanceKioskPublic BrandLogo locked to lockup-dark even in light appearance', async () => {
    localStorage.setItem('payroll-appearance', 'light');
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-festive',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-festive',
      expires_at: new Date().toISOString(),
      ttl_seconds: 30,
    });

    render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/kiosk#secret-1']}>
          <Routes>
            <Route path="/kiosk" element={<AttendanceKioskPublic />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );

    await waitFor(() => {
      expect(screen.getByAltText('PayrollMY')).toHaveAttribute(
        'src',
        '/branding/payrollmy-lockup-dark.svg',
      );
    });
  });

  it('exposes seasonal theme choices in CommandPalette and applies selection', async () => {
    const user = userEvent.setup();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-1',
        email: 'admin@example.com',
        full_name: 'Admin User',
        role: 'admin',
        roles: ['admin'],
        permissions: ['view_employees'],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });

    render(
      <QueryClientProvider client={client}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/dashboard']}>
            <CommandPalette defaultOpen />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    const deepavaliBtn = await screen.findByRole('button', { name: 'Seasonal Theme: Deepavali' });
    await user.click(deepavaliBtn);
    expect(document.documentElement.getAttribute('data-festive-theme')).toBe('deepavali');
  });
});
