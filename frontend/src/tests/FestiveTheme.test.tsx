import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ThemeProvider } from '@/context/ThemeProvider';
import { ServerThemeSync } from '@/context/ServerThemeSync';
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

const themeApiMocks = vi.hoisted(() => ({
  getCompanyTheme: vi.fn(),
  updateCompanyTheme: vi.fn(),
  getPublicTheme: vi.fn(),
}));

const toastMocks = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
  info: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({
  useAuth: authMocks.useAuth,
}));

vi.mock('@/api/kiosk', () => ({
  fetchKioskQr: kioskMocks.fetchKioskQr,
  submitKioskCheckIn: kioskMocks.submitKioskCheckIn,
  verifyKioskPin: kioskMocks.verifyKioskPin,
}));

vi.mock('@/api/company', () => ({
  getCompanyTheme: themeApiMocks.getCompanyTheme,
  updateCompanyTheme: themeApiMocks.updateCompanyTheme,
}));

vi.mock('@/api/platform', () => ({
  getPublicTheme: themeApiMocks.getPublicTheme,
  consumePrimedPublicTheme: vi.fn().mockReturnValue(null),
}));

vi.mock('@/lib/toast', () => ({
  useToast: () => toastMocks,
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
    document.documentElement.removeAttribute('data-kiosk-dark');
    document.body.style.backgroundColor = '';
    window.matchMedia = createMockMatchMedia(false, false);
    themeApiMocks.getPublicTheme.mockResolvedValue({
      festive_theme: 'none',
      festive_motion_enabled: true,
    });
    themeApiMocks.getCompanyTheme.mockResolvedValue({
      festive_theme: 'none',
      festive_motion_enabled: true,
    });
    themeApiMocks.updateCompanyTheme.mockImplementation(async (req) => ({
      festive_theme: req.festive_theme ?? 'none',
      festive_motion_enabled: req.festive_motion_enabled ?? true,
    }));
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
    document.documentElement.removeAttribute('data-kiosk-dark');
    document.body.style.backgroundColor = '';
    localStorage.removeItem(FESTIVE_STORAGE_KEY);
    localStorage.removeItem(FESTIVE_MOTION_STORAGE_KEY);
    localStorage.removeItem('payroll-appearance');
  });

  it('resolves seasonal calendar windows accurately for Malaysia', () => {
    expect(resolveAutoFestiveTheme(new Date(2026, 11, 25))).toBe('christmas');
    expect(resolveAutoFestiveTheme(new Date(2026, 11, 31))).toBe('new_year');
    expect(resolveAutoFestiveTheme(new Date(2027, 0, 1))).toBe('new_year');
    expect(resolveAutoFestiveTheme(new Date(2026, 1, 17))).toBe('chinese_new_year');
    expect(resolveAutoFestiveTheme(new Date(2026, 2, 20))).toBe('hari_raya');
    expect(resolveAutoFestiveTheme(new Date(2026, 10, 8))).toBe('deepavali');
    expect(resolveAutoFestiveTheme(new Date(2026, 5, 15))).toBe('none');
  });

  it('allows admin switching across all 5 festivals without writing localStorage and clears theme-switching', async () => {
    const user = userEvent.setup();
    const themeMeta = document.createElement('meta');
    themeMeta.name = 'theme-color';
    themeMeta.setAttribute('content', '#1B2E4B');
    document.head.appendChild(themeMeta);

    try {
      render(
        <ThemeProvider initialCanManageFestive>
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
        { label: 'Chinese New Year', attr: 'chinese_new_year', color: getMetaThemeColor('light', 'chinese_new_year') },
        { label: 'Hari Raya', attr: 'hari_raya', color: getMetaThemeColor('light', 'hari_raya') },
        { label: 'Deepavali', attr: 'deepavali', color: getMetaThemeColor('light', 'deepavali') },
      ];

      for (const item of targets) {
        await user.click(screen.getByRole('radio', { name: item.label }));
        expect(document.documentElement.getAttribute('data-festive-theme')).toBe(item.attr);
        expect(localStorage.getItem(FESTIVE_STORAGE_KEY)).toBeNull();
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

  it('hides FestiveThemeSwitcher and ignores stale localStorage festive keys for non-admins', () => {
    localStorage.setItem(FESTIVE_STORAGE_KEY, 'christmas');
    localStorage.setItem(FESTIVE_MOTION_STORAGE_KEY, 'false');

    const { container } = render(
      <ThemeProvider>
        <FestiveAmbientLayer />
        <FestiveThemeSwitcher variant="panel" />
      </ThemeProvider>,
    );

    expect(container.querySelector('[role="radiogroup"]')).toBeNull();
    expect(document.documentElement.hasAttribute('data-festive-theme')).toBe(false);
    expect(document.querySelector('[data-festive-layer]')).toBeNull();
  });

  it('removes transient theme-switching class after 180ms', async () => {
    vi.useFakeTimers();

    render(
      <ThemeProvider initialFestiveMode="none" initialCanManageFestive>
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

    render(
      <ThemeProvider initialFestiveMode="christmas" initialCanManageFestive>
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
    expect(localStorage.getItem(FESTIVE_MOTION_STORAGE_KEY)).toBeNull();
    expect(document.querySelector('[data-festive-layer="true"]')).toBeNull();
    expect(document.querySelector('[data-festive-accent-bar="true"]')).not.toBeNull();
  });

  it('draws a single static frame and schedules zero requestAnimationFrame when prefers-reduced-motion matches', () => {
    window.matchMedia = createMockMatchMedia(true, false);
    const ctxMock = createCanvasCtxMock();
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctxMock);
    const rafSpy = vi.spyOn(window, 'requestAnimationFrame');

    render(
      <ThemeProvider initialFestiveMode="christmas">
        <FestiveAmbientLayer />
      </ThemeProvider>,
    );

    expect(ctxMock.clearRect).toHaveBeenCalledTimes(1);
    expect(rafSpy).not.toHaveBeenCalled();
  });

  it('hides Seasonal Theme on AuthLayout, LegalPage, and public HelpCentre while preserving Light/Dark toggle', () => {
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
    expect(screen.queryByRole('button', { name: 'Seasonal Theme' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Toggle light or dark mode' })).toBeInTheDocument();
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
    expect(screen.queryByRole('button', { name: 'Seasonal Theme' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Toggle light or dark mode' })).toBeInTheDocument();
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
    expect(screen.queryByRole('button', { name: 'Seasonal Theme' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Toggle light or dark mode' })).toBeInTheDocument();
  });

  it('keeps AttendanceKioskPublic BrandLogo locked to lockup-dark and applies company festive_theme from kiosk QR', async () => {
    localStorage.setItem('payroll-appearance', 'light');
    kioskMocks.fetchKioskQr.mockResolvedValue({
      token: 'tok-festive',
      scan_url: 'https://payroll.example/attendance/scan?token=tok-festive',
      expires_at: new Date().toISOString(),
      ttl_seconds: 30,
      festive_theme: 'hari_raya',
      festive_motion_enabled: true,
    });

    render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/kiosk/secret-1']}>
          <Routes>
            <Route path="/kiosk/:kioskKey" element={<AttendanceKioskPublic />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );

    await waitFor(() => {
      expect(screen.getByAltText('PayrollMY')).toHaveAttribute(
        'src',
        '/branding/payrollmy-lockup-dark.svg',
      );
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('hari_raya');
      expect(document.documentElement.getAttribute('data-kiosk-dark')).toBe('true');
    });
  });

  it('exposes seasonal theme choices in CommandPalette for admins and hides them for employees and managers', async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    // Non-admin employee: Light/Dark remains available, Seasonal Theme commands hidden.
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-emp',
        email: 'emp@example.com',
        full_name: 'Employee User',
        role: 'employee',
        roles: ['employee'],
        permissions: [],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });

    const empRender = render(
      <QueryClientProvider client={client}>
        <ThemeProvider initialFestiveMode="none" initialCanManageFestive={false}>
          <MemoryRouter initialEntries={['/portal']}>
            <CommandPalette defaultOpen />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    expect(await screen.findByRole('button', { name: 'Switch to Dark Mode' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Seasonal Theme:/i })).toBeNull();
    empRender.unmount();

    // Manager: still cannot see Seasonal Theme commands.
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-mgr',
        email: 'mgr@example.com',
        full_name: 'Manager User',
        role: 'manager',
        roles: ['manager'],
        permissions: ['manage_company_settings'],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });

    const mgrRender = render(
      <QueryClientProvider client={client}>
        <ThemeProvider initialFestiveMode="none" initialCanManageFestive={false}>
          <MemoryRouter initialEntries={['/dashboard']}>
            <CommandPalette defaultOpen />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    expect(await screen.findByRole('button', { name: 'Switch to Dark Mode' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Seasonal Theme:/i })).toBeNull();
    mgrRender.unmount();

    // Admin: sees and applies Seasonal Theme choices.
    const user = userEvent.setup();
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
        <ThemeProvider initialCanManageFestive>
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

  it('syncs public and company themes via ServerThemeSync and restricts writes to admin roles', async () => {
    const user = userEvent.setup();

    // 1. Unauthenticated -> reads /public/theme and hides switcher.
    themeApiMocks.getPublicTheme.mockResolvedValue({
      festive_theme: 'hari_raya',
      festive_motion_enabled: false,
    });
    const publicClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const pubView = render(
      <QueryClientProvider client={publicClient}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/login']}>
            <ServerThemeSync />
            <FestiveThemeSwitcher variant="panel" />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('hari_raya');
    });
    expect(screen.queryByRole('radiogroup')).toBeNull();
    pubView.unmount();

    // 2. Employee -> reads /company/theme and hides switcher.
    themeApiMocks.getCompanyTheme.mockResolvedValue({
      festive_theme: 'christmas',
      festive_motion_enabled: true,
    });
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-emp',
        email: 'emp@example.com',
        full_name: 'Employee',
        roles: ['employee'],
        permissions: [],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });
    const empClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const empView = render(
      <QueryClientProvider client={empClient}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/portal']}>
            <ServerThemeSync />
            <FestiveThemeSwitcher variant="panel" />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('christmas');
    });
    expect(screen.queryByRole('radiogroup')).toBeNull();
    empView.unmount();

    // 3. Manager -> sees company theme, still cannot manage it.
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-mgr',
        email: 'mgr@example.com',
        full_name: 'Manager',
        roles: ['manager'],
        permissions: ['manage_company_settings'],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });
    const mgrClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const mgrView = render(
      <QueryClientProvider client={mgrClient}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/dashboard']}>
            <ServerThemeSync />
            <FestiveThemeSwitcher variant="panel" />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('christmas');
    });
    expect(screen.queryByRole('radiogroup')).toBeNull();
    mgrView.unmount();

    // 4. Company Admin -> switcher shown and updates PUT /api/company/theme on click.
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-adm',
        email: 'admin@example.com',
        full_name: 'Company Admin',
        roles: ['admin'],
        permissions: ['manage_company_settings'],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });
    const adminClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={adminClient}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/settings']}>
            <ServerThemeSync />
            <FestiveThemeSwitcher variant="panel" />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    const deepavaliRadio = await screen.findByRole('radio', { name: 'Deepavali' });
    await user.click(deepavaliRadio);
    await waitFor(() => {
      expect(themeApiMocks.updateCompanyTheme).toHaveBeenCalledWith({
        festive_theme: 'deepavali',
        festive_motion_enabled: true,
      });
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('deepavali');
    });
  });

  it('keeps ambient theme strictly behind main text (z-0) while making cards translucent and dialogs solid', () => {
    render(
      <ThemeProvider initialFestiveMode="christmas">
        <FestiveAmbientLayer />
        <main className="relative z-[1]">
          <div className="card">Main card text</div>
        </main>
      </ThemeProvider>,
    );

    const layer = document.querySelector('[data-festive-layer="true"]') as HTMLElement;
    expect(layer).not.toBeNull();
    expect(layer).toHaveClass('fixed', 'inset-0', 'z-0', 'pointer-events-none');
    expect(layer).toHaveAttribute('aria-hidden', 'true');

    const indexCss = readFileSync(resolve(process.cwd(), 'src/index.css'), 'utf8');
    expect(indexCss).toContain('--festive-card-surface: color-mix(in srgb, var(--card) 68%, transparent);');
    expect(indexCss).toContain(':is(.card, .kpi-card, .surface-panel, .filter-bar, .festive-surface)');
    expect(indexCss).toContain(':is([role=\'dialog\'], [role=\'menu\'])');
  });

  it('resolves inherited company theme from ServerThemeSync and renders gallery previews', async () => {
    themeApiMocks.getPublicTheme.mockResolvedValue({
      festive_theme: 'chinese_new_year',
      festive_motion_enabled: true,
      effective_festive_theme: 'chinese_new_year',
      effective_festive_motion_enabled: true,
      inherits_platform: false,
    });
    themeApiMocks.getCompanyTheme.mockResolvedValue({
      festive_theme: 'inherit',
      festive_motion_enabled: true,
      effective_festive_theme: 'chinese_new_year',
      effective_festive_motion_enabled: true,
      inherits_platform: true,
    });
    authMocks.useAuth.mockReturnValue({
      user: {
        id: 'u-adm',
        email: 'admin@example.com',
        full_name: 'Company Admin',
        roles: ['admin'],
        permissions: ['manage_company_settings'],
        company_id: 'c-1',
      },
      isAuthenticated: true,
      isLoading: false,
      switchCompany: vi.fn(),
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <ThemeProvider>
          <MemoryRouter initialEntries={['/settings']}>
            <ServerThemeSync />
            <FestiveThemeSwitcher variant="panel" layout="gallery" />
          </MemoryRouter>
        </ThemeProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('chinese_new_year');
    });
    const inheritRadio = screen.getByRole('radio', { name: 'Follow Platform Default' });
    expect(inheritRadio).toHaveAttribute('aria-checked', 'true');
    expect(screen.getByRole('radio', { name: 'Chinese New Year' })).toBeInTheDocument();
  });

  it('applies platform fallback theme and dark obsidian chrome on unpaired kiosk route', async () => {
    themeApiMocks.getPublicTheme.mockResolvedValue({
      festive_theme: 'deepavali',
      festive_motion_enabled: true,
      effective_festive_theme: 'deepavali',
      effective_festive_motion_enabled: true,
      inherits_platform: false,
    });

    render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/kiosk']}>
          <Routes>
            <Route path="/kiosk" element={<AttendanceKioskPublic />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );

    await waitFor(() => {
      expect(document.documentElement.getAttribute('data-festive-theme')).toBe('deepavali');
      expect(document.documentElement.getAttribute('data-kiosk-dark')).toBe('true');
      expect(document.body.style.backgroundColor).toBe('');
    });
  });
});
