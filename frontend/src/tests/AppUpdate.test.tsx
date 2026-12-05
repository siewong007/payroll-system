import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ReactNode } from 'react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AppInstallCard } from '@/components/pwa/AppInstallCard';
import { AppUpdatePrompt } from '@/components/pwa/AppUpdatePrompt';
import { ToastProvider } from '@/components/ui/Toast';
import { PwaProvider } from '@/context/PwaProvider';
import {
  APP_VERSION_INFO,
  fetchLatestVersionManifest,
  formatShortRevision,
  isNewerRelease,
  parseVersionManifest,
} from '@/lib/appVersion';
import { resetPwaStoreForTests } from '@/lib/pwa';

const authMocks = vi.hoisted(() => ({
  useAuth: vi.fn(),
}));

const notificationApiMocks = vi.hoisted(() => ({
  getNotificationCount: vi.fn(),
  getNotifications: vi.fn(),
  getPushConfig: vi.fn(),
  savePushSubscription: vi.fn(),
  deletePushSubscription: vi.fn(),
  sendTestPush: vi.fn(),
}));

vi.mock('@/context/AuthContext', () => ({ useAuth: authMocks.useAuth }));
vi.mock('@/api/notifications', () => notificationApiMocks);

const originalServiceWorkerDescriptor = Object.getOwnPropertyDescriptor(
  window.navigator,
  'serviceWorker',
);
const originalFetchDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'fetch');

function restoreDescriptor(
  target: object,
  prop: string,
  descriptor: PropertyDescriptor | undefined,
) {
  if (descriptor) {
    Object.defineProperty(target, prop, descriptor);
  } else {
    Reflect.deleteProperty(target, prop);
  }
}

interface MockSwHarness {
  registration: {
    waiting: { postMessage: ReturnType<typeof vi.fn> } | null;
    installing: {
      state: string;
      addEventListener: ReturnType<typeof vi.fn>;
      removeEventListener: ReturnType<typeof vi.fn>;
    } | null;
    update: ReturnType<typeof vi.fn>;
    showNotification: ReturnType<typeof vi.fn>;
    pushManager: {
      getSubscription: ReturnType<typeof vi.fn>;
      subscribe: ReturnType<typeof vi.fn>;
    };
    addEventListener: ReturnType<typeof vi.fn>;
    removeEventListener: ReturnType<typeof vi.fn>;
  };
  swContainer: {
    controller: object | null;
    register: ReturnType<typeof vi.fn>;
    getRegistration: ReturnType<typeof vi.fn>;
    addEventListener: ReturnType<typeof vi.fn>;
    removeEventListener: ReturnType<typeof vi.fn>;
  };
  emitRegistration: (eventName: string) => void;
  emitInstallingState: (state: string) => void;
  emitControllerChange: () => void;
}

function setupServiceWorkerMock({
  hasController = true,
  waitingPostMessage = null as ReturnType<typeof vi.fn> | null,
}: {
  hasController?: boolean;
  waitingPostMessage?: ReturnType<typeof vi.fn> | null;
} = {}): MockSwHarness {
  const regListeners = new Map<string, Set<() => void>>();
  const containerListeners = new Map<string, Set<() => void>>();
  const installingListeners = new Map<string, Set<() => void>>();

  const registration: MockSwHarness['registration'] = {
    waiting: waitingPostMessage ? { postMessage: waitingPostMessage } : null,
    installing: null,
    update: vi.fn().mockResolvedValue(undefined),
    showNotification: vi.fn().mockResolvedValue(undefined),
    pushManager: {
      getSubscription: vi.fn().mockResolvedValue(null),
      subscribe: vi.fn(),
    },
    addEventListener: vi.fn((event: string, cb: () => void) => {
      if (!regListeners.has(event)) regListeners.set(event, new Set());
      regListeners.get(event)!.add(cb);
    }),
    removeEventListener: vi.fn((event: string, cb: () => void) => {
      regListeners.get(event)?.delete(cb);
    }),
  };

  const swContainer: MockSwHarness['swContainer'] = {
    controller: hasController ? { state: 'activated' } : null,
    register: vi.fn().mockResolvedValue(registration),
    getRegistration: vi.fn().mockResolvedValue(registration),
    addEventListener: vi.fn((event: string, cb: () => void) => {
      if (!containerListeners.has(event)) containerListeners.set(event, new Set());
      containerListeners.get(event)!.add(cb);
    }),
    removeEventListener: vi.fn((event: string, cb: () => void) => {
      containerListeners.get(event)?.delete(cb);
    }),
  };

  Object.defineProperty(window.navigator, 'serviceWorker', {
    value: swContainer,
    configurable: true,
  });

  return {
    registration,
    swContainer,
    emitRegistration: (eventName: string) => {
      regListeners.get(eventName)?.forEach((cb) => cb());
    },
    emitInstallingState: (state: string) => {
      if (!registration.installing) {
        registration.installing = {
          state,
          addEventListener: vi.fn((event: string, cb: () => void) => {
            if (!installingListeners.has(event)) installingListeners.set(event, new Set());
            installingListeners.get(event)!.add(cb);
          }),
          removeEventListener: vi.fn((event: string, cb: () => void) => {
            installingListeners.get(event)?.delete(cb);
          }),
        };
        regListeners.get('updatefound')?.forEach((cb) => cb());
      }
      registration.installing.state = state;
      installingListeners.get('statechange')?.forEach((cb) => cb());
    },
    emitControllerChange: () => {
      containerListeners.get('controllerchange')?.forEach((cb) => cb());
    },
  };
}

function mockFetchJson(
  payload: unknown,
  {
    ok = true,
    contentType = 'application/json; charset=utf-8',
  }: { ok?: boolean; contentType?: string } = {},
) {
  const fetchMock = vi.fn().mockResolvedValue({
    ok,
    headers: new Headers({ 'content-type': contentType }),
    json: vi.fn().mockResolvedValue(payload),
  });
  Object.defineProperty(globalThis, 'fetch', {
    value: fetchMock,
    configurable: true,
    writable: true,
  });
  return fetchMock;
}

function renderWithUpdateProvider(
  ui: ReactNode,
  {
    initialEntry = '/',
    enableAutoUpdateChecks = false,
    onReload = vi.fn(),
  }: {
    initialEntry?: string;
    enableAutoUpdateChecks?: boolean;
    onReload?: () => void;
  } = {},
) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return {
    onReload,
    ...render(
      <QueryClientProvider client={queryClient}>
        <MemoryRouter initialEntries={[initialEntry]}>
          <ToastProvider>
            <PwaProvider
              enableAutoUpdateChecks={enableAutoUpdateChecks}
              onReload={onReload}
            >
              {ui}
            </PwaProvider>
          </ToastProvider>
        </MemoryRouter>
      </QueryClientProvider>,
    ),
  };
}

beforeEach(() => {
  resetPwaStoreForTests();
  localStorage.clear();
  sessionStorage.clear();
  authMocks.useAuth.mockReset().mockReturnValue({
    user: null,
    isAuthenticated: false,
    isLoading: false,
  });
  notificationApiMocks.getNotificationCount
    .mockReset()
    .mockResolvedValue({ unread: 0, total: 0 });
  notificationApiMocks.getNotifications.mockReset().mockResolvedValue([]);
  notificationApiMocks.getPushConfig
    .mockReset()
    .mockResolvedValue({ enabled: false, vapid_public_key: null });
});

afterEach(() => {
  vi.useRealTimers();
  resetPwaStoreForTests();
  sessionStorage.clear();
  restoreDescriptor(
    window.navigator,
    'serviceWorker',
    originalServiceWorkerDescriptor,
  );
  restoreDescriptor(globalThis, 'fetch', originalFetchDescriptor);
});

describe('appVersion helpers', () => {
  it('validates manifests, detects newer releases, and formats revisions', () => {
    expect(formatShortRevision('dev')).toBe('dev');
    expect(formatShortRevision('deadbeef1234567890')).toBe('deadbee');

    expect(parseVersionManifest(null)).toBeNull();
    expect(parseVersionManifest([])).toBeNull();
    expect(parseVersionManifest({ version: '0.3.0' })).toBeNull();

    const parsed = parseVersionManifest({
      version: '0.3.0',
      revision: 'deadbeef1234',
      buildId: '0.3.0+deadbee',
      builtAt: '2026-12-05T13:00:00.000Z',
    });
    expect(parsed).toEqual({
      version: '0.3.0',
      revision: 'deadbeef1234',
      buildId: '0.3.0+deadbee',
      builtAt: '2026-12-05T13:00:00.000Z',
    });

    expect(isNewerRelease(APP_VERSION_INFO, parsed!)).toBe(true);
    expect(isNewerRelease(APP_VERSION_INFO, APP_VERSION_INFO)).toBe(false);
  });

  it('ignores non-JSON HTML fallbacks and HTTP failures from /version.json', async () => {
    mockFetchJson(
      { version: '9.9.9', revision: 'abc', buildId: '9.9.9+abc', builtAt: '2026-12-05T00:00:00Z' },
      { ok: true, contentType: 'text/html; charset=utf-8' },
    );
    expect(await fetchLatestVersionManifest()).toBeNull();

    mockFetchJson(
      { version: '9.9.9', revision: 'abc', buildId: '9.9.9+abc', builtAt: '2026-12-05T00:00:00Z' },
      { ok: false, contentType: 'application/json' },
    );
    expect(await fetchLatestVersionManifest()).toBeNull();
  });
});

describe('AppUpdatePrompt and update lifecycle', () => {
  it('surfaces AppUpdatePrompt when automatic /version.json polling detects a new release', async () => {
    vi.useFakeTimers();
    setupServiceWorkerMock({ hasController: false });
    mockFetchJson({
      version: '9.9.0',
      revision: 'cafebabe12345678',
      buildId: '9.9.0+cafebab',
      builtAt: '2026-12-05T13:30:00.000Z',
    });

    renderWithUpdateProvider(<AppUpdatePrompt />, { enableAutoUpdateChecks: true });
    expect(
      screen.queryByRole('status', { name: 'Website update available' }),
    ).not.toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });

    const prompt = screen.getByRole('status', { name: 'Website update available' });
    expect(prompt).toHaveTextContent('New update available');
    expect(prompt).toHaveTextContent('v9.9.0');
    expect(prompt).toHaveTextContent('Version 9.9.0 of PayrollMY has been released.');
  });

  it('prompts only when an existing controller sees a newly installed waiting SW, not on first install', async () => {
    mockFetchJson({
      version: APP_VERSION_INFO.version,
      revision: APP_VERSION_INFO.revision,
      buildId: APP_VERSION_INFO.buildId,
      builtAt: '2026-12-05T13:30:00.000Z',
    });

    // First install: controller is null -> should not prompt.
    const firstInstallHarness = setupServiceWorkerMock({ hasController: false });
    const { unmount } = renderWithUpdateProvider(<AppUpdatePrompt />);
    await waitFor(() => expect(firstInstallHarness.swContainer.register).toHaveBeenCalledOnce());

    await act(async () => {
      firstInstallHarness.emitInstallingState('installed');
    });
    expect(
      screen.queryByRole('status', { name: 'Website update available' }),
    ).not.toBeInTheDocument();
    unmount();

    // Upgrade with active controller: should prompt.
    resetPwaStoreForTests();
    const upgradeHarness = setupServiceWorkerMock({ hasController: true });
    renderWithUpdateProvider(<AppUpdatePrompt />);
    await waitFor(() => expect(upgradeHarness.swContainer.register).toHaveBeenCalledOnce());

    await act(async () => {
      upgradeHarness.emitInstallingState('installed');
    });

    expect(
      await screen.findByRole('status', { name: 'Website update available' }),
    ).toBeInTheDocument();
  });

  it('activates waiting service worker on Update now and reloads only when this tab requested it', async () => {
    const user = userEvent.setup();
    const postMessage = vi.fn();
    const harness = setupServiceWorkerMock({
      hasController: true,
      waitingPostMessage: postMessage,
    });
    mockFetchJson({
      version: '0.3.0',
      revision: '1234567890abcdef',
      buildId: '0.3.0+1234567',
      builtAt: '2026-12-05T13:30:00.000Z',
    });

    const onReload = vi.fn();
    renderWithUpdateProvider(<AppUpdatePrompt />, { onReload });

    // Unrelated controllerchange (e.g. another tab updated) must not force-reload this tab.
    await act(async () => {
      harness.emitControllerChange();
    });
    expect(onReload).not.toHaveBeenCalled();

    const updateBtn = await screen.findByRole('button', { name: 'Update now' });
    await user.click(updateBtn);

    expect(postMessage).toHaveBeenCalledWith({ type: 'SKIP_WAITING' });
    expect(onReload).not.toHaveBeenCalled();

    await act(async () => {
      harness.emitControllerChange();
    });
    expect(onReload).toHaveBeenCalledOnce();
  });

  it('reloads directly on Update now when no waiting service worker exists', async () => {
    const user = userEvent.setup();
    setupServiceWorkerMock({ hasController: false, waitingPostMessage: null });
    mockFetchJson({
      version: '0.3.0',
      revision: 'abcdef1234567890',
      buildId: '0.3.0+abcdef1',
      builtAt: '2026-12-05T13:30:00.000Z',
    });

    const onReload = vi.fn();
    renderWithUpdateProvider(
      <>
        <AppInstallCard />
        <AppUpdatePrompt />
      </>,
      { onReload },
    );

    await user.click(screen.getByRole('button', { name: 'Check for updates' }));
    const updateNowBtn = await screen.findByRole('button', { name: 'Update now' });
    await user.click(updateNowBtn);

    expect(onReload).toHaveBeenCalledOnce();
  });

  it('remembers dismissal per buildId in sessionStorage and re-prompts when a newer build ships', async () => {
    const user = userEvent.setup();
    setupServiceWorkerMock({ hasController: false });
    mockFetchJson({
      version: '0.3.0',
      revision: 'aaaaaaa1111111',
      buildId: '0.3.0+aaaaaaa',
      builtAt: '2026-12-05T13:30:00.000Z',
    });

    const { unmount } = renderWithUpdateProvider(
      <>
        <AppInstallCard />
        <AppUpdatePrompt />
      </>,
    );

    await user.click(screen.getByRole('button', { name: 'Check for updates' }));
    expect(
      await screen.findByRole('status', { name: 'Website update available' }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Later' }));
    expect(
      screen.queryByRole('status', { name: 'Website update available' }),
    ).not.toBeInTheDocument();
    expect(sessionStorage.getItem('payroll-dismissed-update-build-id')).toBe(
      '0.3.0+aaaaaaa',
    );
    unmount();

    // Fresh mount polling the same dismissed buildId keeps the popup suppressed,
    // while AppInstallCard still offers the explicit update action.
    vi.useFakeTimers();
    resetPwaStoreForTests();
    renderWithUpdateProvider(
      <>
        <AppInstallCard />
        <AppUpdatePrompt />
      </>,
      { enableAutoUpdateChecks: true },
    );

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });

    expect(
      screen.queryByRole('status', { name: 'Website update available' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Update to v0.3.0' }),
    ).toBeInTheDocument();
  });

  it('re-prompts automatically when a newer buildId is released after dismissing an earlier buildId', async () => {
    vi.useFakeTimers();
    sessionStorage.setItem('payroll-dismissed-update-build-id', '0.3.0+aaaaaaa');
    setupServiceWorkerMock({ hasController: false });
    mockFetchJson({
      version: '0.3.1',
      revision: 'bbbbbbb2222222',
      buildId: '0.3.1+bbbbbbb',
      builtAt: '2026-12-05T14:00:00.000Z',
    });

    renderWithUpdateProvider(<AppUpdatePrompt />, { enableAutoUpdateChecks: true });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });

    const prompt = screen.getByRole('status', { name: 'Website update available' });
    expect(prompt).toHaveTextContent('v0.3.1');
  });

  it('suppresses AppUpdatePrompt on /kiosk routes and shows up-to-date toast on manual check', async () => {
    const user = userEvent.setup();
    setupServiceWorkerMock({ hasController: false });
    mockFetchJson({
      version: APP_VERSION_INFO.version,
      revision: APP_VERSION_INFO.revision,
      buildId: APP_VERSION_INFO.buildId,
      builtAt: '2026-12-05T13:00:00.000Z',
    });

    renderWithUpdateProvider(<AppInstallCard />, { initialEntry: '/dashboard' });
    expect(
      screen.getByText(`Version ${APP_VERSION_INFO.version}`),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Check for updates' }));
    expect(
      await screen.findByText(
        `You are on the latest version (v${APP_VERSION_INFO.version}).`,
      ),
    ).toBeInTheDocument();

    // Kiosk route must suppress AppUpdatePrompt even when an update is available.
    resetPwaStoreForTests();
    mockFetchJson({
      version: '9.9.9',
      revision: 'ccccccc3333333',
      buildId: '9.9.9+ccccccc',
      builtAt: '2026-12-05T15:00:00.000Z',
    });
    const harness = setupServiceWorkerMock({
      hasController: true,
      waitingPostMessage: vi.fn(),
    });
    renderWithUpdateProvider(<AppUpdatePrompt />, { initialEntry: '/kiosk' });
    await waitFor(() => expect(harness.swContainer.register).toHaveBeenCalledOnce());
    expect(
      screen.queryByRole('status', { name: 'Website update available' }),
    ).not.toBeInTheDocument();
  });
});
