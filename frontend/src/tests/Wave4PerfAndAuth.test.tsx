import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { AxiosHeaders, type InternalAxiosRequestConfig } from 'axios';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import i18n from '@/i18n';
import api, {
  consumePrimedSessionRestore,
  isSessionInvalid,
  primeSessionRestore,
  resetPrimedSessionRestoreForTest,
  shouldSkipSessionRestore,
} from '@/api/client';
import * as auditApi from '@/api/audit';
import { AuthContext, type AuthContextType } from '@/context/AuthContext';
import { ToastProvider } from '@/components/ui/Toast';
import { AuditTrailPage } from '@/pages/audit/AuditTrailPage';
import type { AuditLog } from '@/types';

describe('Wave 4 performance and structured error-code behavior', () => {
  const originalAdapter = api.defaults.adapter;

  beforeEach(async () => {
    await i18n.changeLanguage('en');
    resetPrimedSessionRestoreForTest();
    window.history.replaceState(null, '', '/dashboard');
  });

  afterEach(() => {
    api.defaults.adapter = originalAdapter;
    resetPrimedSessionRestoreForTest();
    vi.restoreAllMocks();
  });

  it('recognizes session_invalid and skips /auth/refresh for non-session 401 codes', async () => {
    expect(isSessionInvalid({ response: { data: { code: 'session_invalid' } } })).toBe(true);
    expect(isSessionInvalid({ response: { data: { code: 'unauthorized' } } })).toBe(false);

    const calledUrls: string[] = [];
    api.defaults.adapter = async (config: InternalAxiosRequestConfig) => {
      calledUrls.push(config.url ?? '');
      return Promise.reject({
        isAxiosError: true,
        config,
        response: {
          status: 401,
          statusText: 'Unauthorized',
          headers: new AxiosHeaders(),
          config,
          data: {
            error: 'Invalid verification code',
            code: 'unauthorized',
            status: 401,
          },
        },
      });
    };

    await expect(api.post('/custom/step-up-check', {})).rejects.toMatchObject({
      response: { status: 401, data: { code: 'unauthorized' } },
    });
    expect(calledUrls).toEqual(['/custom/step-up-check']);
  });

  it('primes /auth/refresh once before mount, yields single-shot consumer, and skips /kiosk', async () => {
    expect(shouldSkipSessionRestore('/kiosk')).toBe(true);
    expect(shouldSkipSessionRestore('/kiosk/abc')).toBe(true);
    expect(shouldSkipSessionRestore('/dashboard')).toBe(false);

    let calls = 0;
    api.defaults.adapter = async (config: InternalAxiosRequestConfig) => {
      calls += 1;
      return {
        status: 200,
        statusText: 'OK',
        headers: new AxiosHeaders(),
        config,
        data: {
          token: 'primed-jwt',
          user: {
            id: 'u1',
            email: 'admin@example.com',
            full_name: 'Admin',
            roles: ['admin'],
            company_id: 'c1',
            employee_id: null,
          },
        },
      };
    };

    window.history.replaceState(null, '', '/kiosk');
    primeSessionRestore();
    expect(consumePrimedSessionRestore()).toBeNull();
    expect(calls).toBe(0);

    window.history.replaceState(null, '', '/dashboard');
    primeSessionRestore();
    primeSessionRestore();
    const first = consumePrimedSessionRestore();
    expect(first).not.toBeNull();
    expect(consumePrimedSessionRestore()).toBeNull();
    const res = await first;
    expect(res?.data.token).toBe('primed-jwt');
    expect(calls).toBe(1);
  });

  it('passes keyset cursor_created_at and cursor_id when advancing AuditTrailPage to page 2', async () => {
    vi.spyOn(auditApi, 'getAuditFilterOptions').mockResolvedValue({
      entity_types: [{ value: 'employee', label: 'Employee' }],
      actions: [{ value: 'update', label: 'Update' }],
    });

    const rowTemplate = (idx: number): AuditLog => ({
      id: `00000000-0000-0000-0000-0000000000${String(idx).padStart(2, '0')}`,
      company_id: 'c1',
      user_id: 'u1',
      user_email: 'admin@example.com',
      user_full_name: 'Admin User',
      action: 'update',
      entity_type: 'employee',
      entity_id: 'e1',
      old_values: null,
      new_values: null,
      ip_address: '203.0.113.10',
      user_agent: null,
      description: `Audit entry ${idx}`,
      created_at: `2026-12-06T12:00:${String(60 - idx).padStart(2, '0')}Z`,
    });

    const getAuditLogsSpy = vi
      .spyOn(auditApi, 'getAuditLogs')
      .mockResolvedValueOnce({
        data: [rowTemplate(1)],
        total: 30,
        page: 1,
        per_page: 25,
        next_cursor_created_at: '2026-12-06T11:59:59Z',
        next_cursor_id: '00000000-0000-0000-0000-000000000025',
      })
      .mockResolvedValueOnce({
        data: [rowTemplate(26)],
        total: 30,
        page: 2,
        per_page: 25,
        next_cursor_created_at: null,
        next_cursor_id: null,
      });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const authValue: AuthContextType = {
      user: {
        id: 'u1',
        email: 'admin@example.com',
        full_name: 'Admin User',
        roles: ['admin'],
        company_id: 'c1',
        employee_id: null,
        permissions: ['view_audit_log'],
      },
      token: 'jwt',
      isAuthenticated: true,
      isLoading: false,
      login: vi.fn(),
      completeTwoFactorLogin: vi.fn(),
      logout: vi.fn(),
      setSession: vi.fn(),
      switchCompany: vi.fn(),
    };

    render(
      <QueryClientProvider client={queryClient}>
        <MemoryRouter>
          <AuthContext.Provider value={authValue}>
            <ToastProvider>
              <AuditTrailPage />
            </ToastProvider>
          </AuthContext.Provider>
        </MemoryRouter>
      </QueryClientProvider>,
    );

    await waitFor(() => expect(getAuditLogsSpy).toHaveBeenCalledTimes(1));
    expect(getAuditLogsSpy).toHaveBeenNthCalledWith(
      1,
      expect.objectContaining({
        page: 1,
        per_page: 25,
        cursor_created_at: undefined,
        cursor_id: undefined,
      }),
    );

    const nextBtn = await screen.findByRole('button', { name: /next page/i });
    await userEvent.click(nextBtn);

    await waitFor(() => expect(getAuditLogsSpy).toHaveBeenCalledTimes(2));
    expect(getAuditLogsSpy).toHaveBeenNthCalledWith(
      2,
      expect.objectContaining({
        page: 2,
        per_page: 25,
        cursor_created_at: '2026-12-06T11:59:59Z',
        cursor_id: '00000000-0000-0000-0000-000000000025',
      }),
    );
  });
});
