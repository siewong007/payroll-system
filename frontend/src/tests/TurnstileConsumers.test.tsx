import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import i18n from '@/i18n';
import type { User } from '@/types';

const apiMocks = vi.hoisted(() => ({
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  delete: vi.fn(),
  setAccessToken: vi.fn(),
  forgotPassword: vi.fn(),
  resetPassword: vi.fn(),
  validateResetToken: vi.fn(),
  getGoogleAuthorizeUrl: vi.fn(),
  getLinkedAccounts: vi.fn(),
  getOAuth2Providers: vi.fn(),
  unlinkOAuth2Provider: vi.fn(),
  totpStatus: vi.fn(),
}));

vi.mock('@/api/client', () => ({
  default: {
    get: apiMocks.get,
    post: apiMocks.post,
    put: apiMocks.put,
    delete: apiMocks.delete,
  },
  setAccessToken: apiMocks.setAccessToken,
  setAuthIdentity: vi.fn(),
  runSerializedRefresh: <T,>(fn: () => Promise<T>) => fn(),
  consumePrimedSessionRestore: () => null,
  shouldSkipSessionRestore: (p: string) => p === '/kiosk' || p.startsWith('/kiosk/'),
  onAuthRefreshed: vi.fn(() => () => {}),
  onAuthIdentityChanged: vi.fn(() => () => {}),
}));

vi.mock('@/api/admin', () => ({
  forgotPassword: apiMocks.forgotPassword,
  resetPassword: apiMocks.resetPassword,
  validateResetToken: apiMocks.validateResetToken,
}));

vi.mock('@/api/oauth2', () => ({
  getGoogleAuthorizeUrl: apiMocks.getGoogleAuthorizeUrl,
  getLinkedAccounts: apiMocks.getLinkedAccounts,
  getOAuth2Providers: apiMocks.getOAuth2Providers,
  unlinkOAuth2Provider: apiMocks.unlinkOAuth2Provider,
}));

vi.mock('@/api/totp', () => ({
  totpStatus: apiMocks.totpStatus,
}));

import { AuthProvider } from '@/context/AuthProvider';
import { Login } from '@/pages/auth/Login';
import { ForgotPassword } from '@/pages/auth/ForgotPassword';
import { ResetPassword } from '@/pages/auth/ResetPassword';
import { LinkedAccounts } from '@/components/security/LinkedAccounts';
import { TwoFactorPrompt } from '@/components/security/TwoFactorPrompt';

type TurnstileRenderFn = (el: HTMLElement, opts: Record<string, unknown>) => string;
type TurnstileVoidFn = (id: string) => void;
type TurnstileGetResponseFn = (id: string) => string | undefined;

interface RenderedTurnstile {
  render: ReturnType<typeof vi.fn<TurnstileRenderFn>>;
  reset: ReturnType<typeof vi.fn<TurnstileVoidFn>>;
  remove: ReturnType<typeof vi.fn<TurnstileVoidFn>>;
  getResponse: ReturnType<typeof vi.fn<TurnstileGetResponseFn>>;
  getCallbacks: (call?: number) => {
    callback?: (token: string) => void;
    'expired-callback'?: () => void;
    'error-callback'?: (code?: string) => void;
  };
}

function installTurnstileMock(): RenderedTurnstile {
  let seq = 0;
  const api: RenderedTurnstile = {
    render: vi.fn<TurnstileRenderFn>(() => `w-${++seq}`),
    reset: vi.fn<TurnstileVoidFn>(),
    remove: vi.fn<TurnstileVoidFn>(),
    getResponse: vi.fn<TurnstileGetResponseFn>(),
    getCallbacks: (call = 0) => api.render.mock.calls[call][1] as ReturnType<RenderedTurnstile['getCallbacks']>,
  };
  window.turnstile = api;
  return api;
}

const staffUser: User = {
  id: 'u-staff',
  email: 'staff@example.com',
  full_name: 'Staff Member',
  roles: ['employee'],
  company_id: 'comp-1',
  employee_id: 'emp-1',
};

function wrapWithProviders(ui: React.ReactNode, initialEntries = ['/login']) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <MemoryRouter initialEntries={initialEntries}>{ui}</MemoryRouter>
      </AuthProvider>
    </QueryClientProvider>,
  );
}

beforeEach(async () => {
  await i18n.changeLanguage('en');
  vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
  localStorage.clear();
  sessionStorage.clear();

  apiMocks.setAccessToken.mockReset();
  apiMocks.get.mockReset().mockResolvedValue({ data: [] });
  apiMocks.put.mockReset().mockResolvedValue({ data: {} });
  apiMocks.delete.mockReset().mockResolvedValue({ data: {} });
  apiMocks.post.mockReset().mockImplementation((url: string) => {
    if (url === '/auth/refresh') return Promise.reject(new Error('No session'));
    return Promise.resolve({ data: { token: 'jwt-ok', user: staffUser } });
  });
  apiMocks.forgotPassword.mockReset().mockResolvedValue({ message: 'Sent' });
  apiMocks.resetPassword.mockReset().mockResolvedValue({ message: 'Done' });
  apiMocks.validateResetToken.mockReset().mockResolvedValue({ valid: true });
  apiMocks.getLinkedAccounts.mockReset().mockResolvedValue([]);
  apiMocks.getOAuth2Providers.mockReset().mockResolvedValue([{ provider: 'google', enabled: true }]);
  apiMocks.getGoogleAuthorizeUrl.mockReset().mockResolvedValue('https://accounts.google.com/o/oauth2/v2/auth');
  apiMocks.totpStatus.mockReset().mockResolvedValue({ enabled: false });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllEnvs();
  vi.restoreAllMocks();
  delete window.turnstile;
  document.querySelectorAll('script[data-turnstile-widget]').forEach((s) => s.remove());
});

describe('Turnstile consumer reliability across slow/failed networks', () => {
  it('Login survives 16s verification without resetting the widget, clears verificationSlow when token arrives, and submits smoothly', async () => {
    vi.useFakeTimers();
    const api = installTurnstileMock();
    wrapWithProviders(<Login />);

    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });
    expect(api.render).toHaveBeenCalledOnce();

    fireEvent.change(screen.getByPlaceholderText('Enter your email'), {
      target: { value: 'staff@example.com' },
    });
    fireEvent.change(screen.getByPlaceholderText('Enter your password'), {
      target: { value: 'CorrectHorse99!' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^sign in$/i }));

    // Advance past 15s wait timeout -> shows slow alert WITHOUT resetting the healthy widget.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/verification is taking too long/i);
    expect(api.reset).not.toHaveBeenCalled();

    // Token finally arrives at 16s -> alert clears immediately via onVerified.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1_000);
      api.getCallbacks(0).callback?.('tok-16s-login');
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    // Second submit uses cached token right away and calls /auth/login.
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /^sign in$/i }));
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(apiMocks.post).toHaveBeenCalledWith(
      '/auth/login',
      expect.objectContaining({
        email: 'staff@example.com',
        turnstile_token: 'tok-16s-login',
      }),
    );
  });

  it('Login shows verificationFailed (not verificationSlow) when Turnstile script fails and cancels cleanly on Back from code login', async () => {
    vi.useFakeTimers();
    wrapWithProviders(<Login />);

    // Open code-login flow so Back button exercises resetWidget cancellation.
    fireEvent.click(screen.getByRole('button', { name: /more sign-in options/i }));
    fireEvent.click(screen.getByRole('button', { name: /^authenticator$/i }));

    const script1 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!;
    await act(async () => {
      script1.dispatchEvent(new Event('error'));
      await vi.advanceTimersByTimeAsync(260);
    });
    const script2 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!;
    await act(async () => {
      script2.dispatchEvent(new Event('error'));
    });

    fireEvent.change(screen.getByPlaceholderText('Enter your email'), {
      target: { value: 'staff@example.com' },
    });
    fireEvent.change(screen.getByPlaceholderText('6-digit code'), {
      target: { value: '123456' },
    });

    // Mock Turnstile API ready for submit retry that then fails again via error-callback.
    const api = installTurnstileMock();
    fireEvent.click(screen.getByRole('button', { name: /^sign in$/i }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    await act(async () => {
      api.getCallbacks(0)['error-callback']?.('110200');
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/human verification could not be completed/i);

    // Start another submit wait and hit Back immediately: button must not remain stuck in submitting state.
    fireEvent.click(screen.getByRole('button', { name: /^sign in$/i }));
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /back to all sign-in options/i }));
    });
    expect(screen.getByRole('button', { name: /^sign in$/i })).toBeEnabled();
  });

  it('TwoFactorPrompt handles timeout without resetting widget and forwards token when verified', async () => {
    vi.useFakeTimers();
    const api = installTurnstileMock();
    const completeTwoFactorLogin = vi.fn().mockResolvedValue(staffUser);
    const onSuccess = vi.fn();
    const { AuthContext } = await import('@/context/AuthContext');
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthContext.Provider
          value={{
            user: null,
            token: null,
            login: vi.fn(),
            completeTwoFactorLogin,
            logout: vi.fn(),
            switchCompany: vi.fn(),
            setSession: vi.fn(),
            isAuthenticated: false,
            isLoading: false,
          }}
        >
          <MemoryRouter initialEntries={['/login']}>
            <TwoFactorPrompt mfaToken="mfa-1" onSuccess={onSuccess} />
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>,
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    fireEvent.change(screen.getByPlaceholderText('123456'), { target: { value: '654321' } });
    fireEvent.click(screen.getByRole('button', { name: /^verify$/i }));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/verification is taking too long/i);
    expect(api.reset).not.toHaveBeenCalled();

    await act(async () => {
      api.getCallbacks(0).callback?.('tok-2fa');
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /^verify$/i }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(completeTwoFactorLogin).toHaveBeenCalledWith('mfa-1', '654321', 'tok-2fa');
  });

  it('ForgotPassword handles timeout cleanly without resetting healthy widget and clears error on verification', async () => {
    vi.useFakeTimers();
    const api = installTurnstileMock();
    wrapWithProviders(<ForgotPassword />);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    fireEvent.change(screen.getByPlaceholderText('Enter your email'), {
      target: { value: 'staff@example.com' },
    });
    fireEvent.click(screen.getByRole('button', { name: /request password reset/i }));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/verification is taking too long/i);
    expect(api.reset).not.toHaveBeenCalled();

    await act(async () => {
      api.getCallbacks(0).callback?.('tok-forgot');
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /request password reset/i }));
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(apiMocks.forgotPassword).toHaveBeenCalledWith('staff@example.com', 'tok-forgot');
  });

  it('ResetPassword handles timeout without resetting widget and forwards verified token', async () => {
    vi.useFakeTimers();
    const api = installTurnstileMock();
    wrapWithProviders(<ResetPassword />, ['/reset-password#token=reset-abc']);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    fireEvent.change(screen.getByLabelText('New Password'), {
      target: { value: 'NewStrongPass99!' },
    });
    fireEvent.change(screen.getByLabelText('Confirm Password'), {
      target: { value: 'NewStrongPass99!' },
    });
    fireEvent.click(screen.getByRole('button', { name: /reset password/i }));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/verification is taking too long/i);
    expect(api.reset).not.toHaveBeenCalled();

    await act(async () => {
      api.getCallbacks(0).callback?.('tok-reset');
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /reset password/i }));
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(apiMocks.resetPassword).toHaveBeenCalledWith('reset-abc', 'NewStrongPass99!', 'tok-reset');
  });

  it('LinkedAccounts handles timeout and failure without resetting healthy widget', async () => {
    vi.useFakeTimers();
    const api = installTurnstileMock();
    const assignSpy = vi.fn();
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: { ...window.location, href: 'http://localhost/', assign: assignSpy },
    });

    wrapWithProviders(<LinkedAccounts />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    fireEvent.click(screen.getByRole('button', { name: /link account/i }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/verification is taking too long/i);
    expect(api.reset).not.toHaveBeenCalled();

    // Next wait gets an immediate failure callback -> shows verificationFailed.
    fireEvent.click(screen.getByRole('button', { name: /link account/i }));
    await act(async () => {
      api.getCallbacks(0)['error-callback']?.('600010');
    });
    expect(screen.getByRole('alert')).toHaveTextContent(/human verification could not be completed/i);
    expect(screen.getByRole('button', { name: /link account/i })).toBeEnabled();
  });
});
