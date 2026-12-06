import { render, screen, fireEvent } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { HelpCentre } from '@/pages/help/HelpCentre';
import i18n, { i18nReady } from '@/i18n';
import { ROUTES } from '@/lib/routes';

const session = vi.hoisted(() => ({
  user: null as null | { company_id: string; permissions: string[] },
}));
vi.mock('@/context/AuthContext', () => ({ useAuth: () => session }));

function page(path: string, audience: 'public' | 'portal' | 'staff') {
  const roots = { public: ROUTES.HELP, portal: ROUTES.PORTAL_HELP, staff: ROUTES.APP_HELP };
  return (
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path={roots[audience]} element={<HelpCentre audience={audience} />} />
        <Route path={`${roots[audience]}/:slug`} element={<HelpCentre audience={audience} />} />
      </Routes>
    </MemoryRouter>
  );
}

describe('Help centre', () => {
  beforeEach(async () => {
    session.user = null;
    await i18nReady;
    await i18n.changeLanguage('en');
  });

  it('shows account recovery publicly and links to password reset', () => {
    render(page('/help/reset-password', 'public'));
    expect(screen.getByRole('heading', { name: 'Reset my password' })).toBeVisible();
    expect(screen.getByRole('link', { name: 'Forgot password?' })).toHaveAttribute(
      'href',
      '/forgot-password',
    );
  });

  it.each(['/help/preview-payroll', '/help/no-such-article'])(
    'rejects an unavailable article at %s',
    (path) => {
      render(page(path, 'public'));
      expect(screen.getByRole('heading', { name: 'Article unavailable' })).toBeVisible();
    },
  );

  it('uses effective company permissions for staff articles and updates an open article after switching', () => {
    session.user = { company_id: 'first', permissions: ['manage_payroll_draft'] };
    const view = render(page('/app/help/preview-payroll', 'staff'));
    expect(screen.getByRole('heading', { name: 'Preview a payroll run' })).toBeVisible();
    expect(screen.getByText(/Select Review Payroll/)).toBeVisible();
    expect(screen.getByRole('link', { name: 'Process Monthly Payroll' })).toHaveAttribute(
      'href',
      '/payroll/process',
    );
    session.user = { company_id: 'second', permissions: ['view_attendance', 'manage_attendance'] };
    view.rerender(page('/app/help/preview-payroll', 'staff'));
    expect(screen.getByRole('heading', { name: 'Article unavailable' })).toBeVisible();
  });

  it('lists management guides only when their action is available', () => {
    session.user = {
      company_id: 'first',
      permissions: ['view_attendance', 'manage_attendance', 'view_approvals'],
    };
    render(page('/app/help', 'staff'));
    expect(screen.getByRole('link', { name: 'Correct an attendance record' })).toBeVisible();
    expect(screen.queryByRole('link', { name: 'Import an Excel roster' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Review a leave request' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Preview a payroll run' })).toBeNull();
  });

  it('shows the Excel roster manual to schedule managers', () => {
    session.user = { company_id: 'first', permissions: ['manage_work_schedules'] };
    render(page('/app/help/import-roster', 'staff'));
    expect(screen.getByRole('heading', { name: 'Import an Excel roster' })).toBeVisible();
    expect(screen.getByText(/Employee roster/)).toBeVisible();
    expect(screen.getAllByText(/Shift settings/).length).toBeGreaterThan(0);
    expect(screen.getByText(/22:00-07:00 grace 10/)).toBeVisible();
    expect(screen.getByText(/Download Excel template/)).toBeVisible();
    expect(screen.getByText(/Publish changes/)).toBeVisible();
    expect(screen.getByRole('link', { name: 'Shifts' })).toHaveAttribute(
      'href',
      '/attendance?tab=shifts',
    );
  });

  it('searches without spaces in Chinese and clears an unmatched query', async () => {
    session.user = { company_id: 'first', permissions: [] };
    await i18n.changeLanguage('zh-CN');
    render(page('/portal/help', 'portal'));
    const search = screen.getByRole('searchbox');
    fireEvent.change(search, { target: { value: '工资' } });
    expect(screen.getByRole('link', { name: '查找工资单' })).toBeVisible();
    expect(screen.queryByRole('link', { name: '上下班打卡' })).toBeNull();
    fireEvent.change(search, { target: { value: 'zzzzz' } });
    fireEvent.click(screen.getByRole('button', { name: '清除搜索' }));
    expect(screen.getByRole('link', { name: '上下班打卡' })).toBeVisible();
  });

  it('exposes Milestone 1-5 operational guides with proper permission gating and action links', () => {
    session.user = {
      company_id: 'first',
      permissions: ['manage_payroll_draft', 'view_payroll', 'manage_merit'],
    };
    const view = render(page('/app/help', 'staff'));
    expect(
      screen.getByRole('link', { name: 'Import and reconcile YTD opening balances' }),
    ).toBeVisible();
    expect(
      screen.getByRole('link', { name: 'Stage unpaid absences from attendance' }),
    ).toBeVisible();
    expect(
      screen.getByRole('link', { name: 'Calculate final settlement and stage leave encashment' }),
    ).toBeVisible();
    expect(
      screen.getByRole('link', { name: 'Review late arrivals and export merit scores' }),
    ).toBeVisible();
    expect(screen.queryByRole('link', { name: 'Stage and verify statutory rule sets' })).toBeNull();

    session.user = {
      company_id: 'first',
      permissions: ['manage_platform_settings'],
    };
    view.unmount();
    render(page('/app/help/statutory-governance', 'staff'));
    expect(
      screen.getByRole('heading', { name: 'Stage and verify statutory rule sets' }),
    ).toBeVisible();
    expect(
      screen.getByRole('link', { name: 'Statutory Rule Sets & 2027 Readiness' }),
    ).toHaveAttribute('href', '/admin/platform');
  });

  it('shows Wave 5 operational and self-service guides with proper gating', () => {
    session.user = {
      company_id: 'first',
      permissions: ['manage_payroll_draft', 'manage_company_groups'],
    };
    const staffView = render(page('/app/help', 'staff'));
    expect(
      screen.getByRole('link', { name: 'Run an off-cycle, bonus, or final-settlement payroll' }),
    ).toBeVisible();
    expect(
      screen.getByRole('link', { name: 'Manage company permission groups safely' }),
    ).toBeVisible();
    expect(
      screen.queryByRole('link', {
        name: 'Configure multi-level approval rules, delegations, and profile changes',
      }),
    ).toBeNull();
    staffView.unmount();

    session.user = { company_id: 'first', permissions: [] };
    render(page('/portal/help/shift-swaps-and-breaks', 'portal'));
    expect(
      screen.getByRole('heading', { name: 'Log attendance breaks and request shift swaps' }),
    ).toBeVisible();
  });
});
