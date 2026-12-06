import { beforeEach, describe, expect, it, vi } from 'vitest';

interface TestRequestConfig {
  headers: Record<string, string>;
  url?: string;
  _retry?: boolean;
}

interface TestResponseError {
  config: TestRequestConfig;
  response?: { status: number; data?: unknown };
}

type RequestHandler = (config: TestRequestConfig) => TestRequestConfig;
type ResponseHandler = (response: unknown) => unknown;
type ResponseErrorHandler = (error: TestResponseError) => Promise<unknown>;

const axiosMocks = vi.hoisted(() => {
  const requestUse = vi.fn();
  const responseUse = vi.fn();
  const apiInstance = vi.fn();

  Object.assign(apiInstance, {
    interceptors: {
      request: { use: requestUse },
      response: { use: responseUse },
    },
  });

  return {
    apiInstance,
    create: vi.fn(() => apiInstance),
    post: vi.fn(),
    requestUse,
    responseUse,
  };
});

vi.mock('axios', () => ({
  default: {
    create: axiosMocks.create,
    post: axiosMocks.post,
  },
}));

import {
  getAccessToken,
  isSessionInvalid,
  onAuthIdentityChanged,
  setAccessToken,
  setAuthIdentity,
} from '../api/client';

const createCalls = axiosMocks.create.mock.calls.slice();
const requestHandler = axiosMocks.requestUse.mock.calls[0][0] as RequestHandler;
const responseHandler = axiosMocks.responseUse.mock.calls[0][0] as ResponseHandler;
const responseErrorHandler = axiosMocks.responseUse.mock.calls[0][1] as ResponseErrorHandler;

const refreshedUser = {
  id: 'user-1',
  email: 'payroll@example.com',
  full_name: 'Payroll Admin',
  roles: ['payroll_admin'],
  company_id: 'company-1',
  employee_id: null,
};

function unauthorized(url: string): TestResponseError {
  return {
    config: { url, headers: {} },
    response: { status: 401 },
  };
}

describe('API client', () => {
  beforeEach(() => {
    axiosMocks.post.mockReset();
    axiosMocks.apiInstance.mockReset();
    setAccessToken(null);
    localStorage.clear();
  });

  it('creates one credentialed JSON client at the API root', () => {
    expect(createCalls).toEqual([
      [
        {
          baseURL: '/api',
          timeout: 30000,
          headers: { 'Content-Type': 'application/json' },
          withCredentials: true,
        },
      ],
    ]);
  });

  it('stores the access token in memory only', () => {
    setAccessToken('test-token');

    expect(getAccessToken()).toBe('test-token');
    expect(localStorage.getItem('access_token')).toBeNull();

    setAccessToken(null);
    expect(getAccessToken()).toBeNull();
  });

  it('adds a bearer token while preserving an explicit authorization scheme', () => {
    setAccessToken('access-token');

    expect(requestHandler({ headers: {} }).headers.Authorization).toBe('Bearer access-token');
    expect(requestHandler({ headers: { Authorization: 'Kiosk kiosk-secret' } }).headers.Authorization)
      .toBe('Kiosk kiosk-secret');

    setAccessToken(null);
    expect(requestHandler({ headers: {} }).headers.Authorization).toBeUndefined();
  });

  it('passes successful responses through unchanged', () => {
    const response = { status: 200, data: { ok: true } };
    expect(responseHandler(response)).toBe(response);
  });

  it('refreshes once, updates session state, and retries the failed request', async () => {
    const retryResult = { status: 200, data: { employees: [] } };
    const error = unauthorized('/employees');
    axiosMocks.post.mockResolvedValueOnce({
      data: { token: 'fresh-token', user: refreshedUser },
    });
    axiosMocks.apiInstance.mockResolvedValueOnce(retryResult);

    await expect(responseErrorHandler(error)).resolves.toBe(retryResult);

    expect(axiosMocks.post).toHaveBeenCalledOnce();
    expect(axiosMocks.post).toHaveBeenCalledWith(
      '/api/auth/refresh',
      {},
      { withCredentials: true, timeout: 30000 },
    );
    expect(error.config._retry).toBe(true);
    expect(error.config.headers.Authorization).toBe('Bearer fresh-token');
    expect(axiosMocks.apiInstance).toHaveBeenCalledWith(error.config);
    expect(getAccessToken()).toBe('fresh-token');
    expect(JSON.parse(localStorage.getItem('user') ?? 'null')).toEqual(refreshedUser);
  });

  it('queues concurrent 401 responses behind a single refresh request', async () => {
    let resolveRefresh: ((value: { data: { token: string; user: typeof refreshedUser } }) => void) | undefined;
    axiosMocks.post.mockImplementationOnce(() => new Promise((resolve) => {
      resolveRefresh = resolve;
    }));
    axiosMocks.apiInstance.mockResolvedValue({ status: 200 });

    const firstError = unauthorized('/employees');
    const secondError = unauthorized('/payroll');
    const firstRetry = responseErrorHandler(firstError);
    const secondRetry = responseErrorHandler(secondError);

    expect(axiosMocks.post).toHaveBeenCalledOnce();
    expect(resolveRefresh).toBeDefined();
    resolveRefresh?.({ data: { token: 'shared-token', user: refreshedUser } });

    await expect(Promise.all([firstRetry, secondRetry])).resolves.toEqual([
      { status: 200 },
      { status: 200 },
    ]);
    expect(axiosMocks.apiInstance).toHaveBeenCalledTimes(2);
    expect(firstError.config.headers.Authorization).toBe('Bearer shared-token');
    expect(secondError.config.headers.Authorization).toBe('Bearer shared-token');
  });

  it('surfaces a revoked kiosk credential without refreshing or clearing the user session', async () => {
    setAccessToken('existing-token');
    localStorage.setItem('user', JSON.stringify(refreshedUser));
    const error = unauthorized('/attendance/kiosk/qr');

    await expect(responseErrorHandler(error)).rejects.toBe(error);

    expect(axiosMocks.post).not.toHaveBeenCalled();
    expect(axiosMocks.apiInstance).not.toHaveBeenCalled();
    expect(getAccessToken()).toBe('existing-token');
    expect(JSON.parse(localStorage.getItem('user') ?? 'null')).toEqual(refreshedUser);
  });

  // A 401 whose subject is the *body* of the request — a mistyped 2FA digit, a
  // rejected assertion — is not a session problem. Refreshing achieves nothing,
  // and replaying a WebAuthn assertion is worse than nothing: the challenge was
  // consumed, so the retry returns "challenge expired" and the user is told the
  // wrong thing.
  it.each([
    '/auth/2fa/setup/confirm',
    '/auth/2fa/disable',
    '/auth/2fa/backup-codes/regenerate',
    '/attendance/check-in/face-id',
  ])('rejects a content-level 401 from %s without refreshing or replaying', async (url) => {
    setAccessToken('existing-token');
    localStorage.setItem('user', JSON.stringify(refreshedUser));
    const error = unauthorized(url);

    await expect(responseErrorHandler(error)).rejects.toBe(error);

    expect(axiosMocks.post).not.toHaveBeenCalled();
    expect(axiosMocks.apiInstance).not.toHaveBeenCalled();
    expect(getAccessToken()).toBe('existing-token');
    expect(JSON.parse(localStorage.getItem('user') ?? 'null')).toEqual(refreshedUser);
  });

  it('keeps the session when a replayed request still returns 401', async () => {
    setAccessToken('fresh-token');
    localStorage.setItem('user', JSON.stringify(refreshedUser));
    const error = unauthorized('/employees');
    error.config._retry = true;

    await expect(responseErrorHandler(error)).rejects.toBe(error);

    // The refresh already succeeded, so this is the endpoint rejecting the
    // request, not the session expiring. Clearing the token and navigating here
    // is what unloaded the page before the error could be rendered.
    expect(axiosMocks.post).not.toHaveBeenCalled();
    expect(getAccessToken()).toBe('fresh-token');
    expect(JSON.parse(localStorage.getItem('user') ?? 'null')).toEqual(refreshedUser);
  });

  it('recognises the session-invalid marker the backend will start sending', () => {
    // Inert for now — nothing emits it yet — but this is the allow-list the
    // refresh branch collapses onto once AppError::SessionInvalid ships.
    expect(isSessionInvalid({ response: { data: { code: 'session_invalid' } } })).toBe(true);
    expect(isSessionInvalid({ response: { data: { error: 'Invalid code' } } })).toBe(false);
    expect(isSessionInvalid(new Error('nope'))).toBe(false);
    expect(isSessionInvalid(null)).toBe(false);
  });

  it('decodes JSON error payloads inside Blob responses', async () => {
    const blobError = {
      config: { url: '/reports/export', headers: {} },
      response: {
        status: 400,
        data: new Blob([JSON.stringify({ error: 'Invalid date range' })], {
          type: 'application/json',
        }),
      },
    } as unknown as TestResponseError;

    await expect(responseErrorHandler(blobError)).rejects.toBe(blobError);
    expect(blobError.response?.data).toEqual({ error: 'Invalid date range' });
  });

  it('rejects 429 responses without refreshing or attaching English rateLimitMessage', async () => {
    const rateLimited = {
      config: { url: '/auth/login', headers: {} },
      response: {
        status: 429,
        data: { error: 'Too many failed 2FA attempts. Please try again later.' },
      },
    } as unknown as TestResponseError;

    await expect(responseErrorHandler(rateLimited)).rejects.toBe(rateLimited);
    expect('rateLimitMessage' in rateLimited).toBe(false);
    expect(axiosMocks.post).not.toHaveBeenCalled();
  });

  it('aborts request replay and signals identity change when silent refresh switches user or company', async () => {
    setAccessToken('old-token');
    setAuthIdentity(refreshedUser);
    const identityListener = vi.fn();
    const unsub = onAuthIdentityChanged(identityListener);
    const otherUser = { ...refreshedUser, id: 'user-2', company_id: 'company-2' };
    axiosMocks.post.mockResolvedValueOnce({
      data: { token: 'user-2-token', user: otherUser },
    });

    const firstError = unauthorized('/portal/payslips');
    const secondError = unauthorized('/employees');

    try {
      await expect(Promise.allSettled([
        responseErrorHandler(firstError),
        responseErrorHandler(secondError),
      ])).resolves.toEqual([
        expect.objectContaining({ status: 'rejected' }),
        expect.objectContaining({ status: 'rejected' }),
      ]);
      expect(axiosMocks.apiInstance).not.toHaveBeenCalled();
      expect(identityListener).toHaveBeenCalledWith(otherUser);
      expect(getAccessToken()).toBe('user-2-token');
    } finally {
      unsub();
    }
  });

  it('does not trigger token refresh on 401 from kiosk or passkey ceremony endpoints', async () => {
    for (const url of [
      '/attendance/kiosk/qr',
      '/attendance/kiosk/check-in',
      '/auth/passkey/authenticate/begin',
      '/auth/passkey/authenticate/complete',
    ]) {
      const err = unauthorized(url);
      await expect(responseErrorHandler(err)).rejects.toBe(err);
    }
    expect(axiosMocks.post).not.toHaveBeenCalled();
    expect(axiosMocks.apiInstance).not.toHaveBeenCalled();
  });
});
