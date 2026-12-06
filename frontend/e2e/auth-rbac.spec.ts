import {
  ACCOUNTS,
  SEED_PASSWORD,
} from './fixtures/env';
import {
  createFreshContext,
  expect,
  loginAs,
  logout,
  switchCompany,
  test,
} from './fixtures/auth';

test.describe('Authentication, MFA, Password Change & RBAC', () => {
  test('unauthenticated users visiting protected routes redirect to login', async ({
    page,
  }) => {
    await page.goto('/employees');
    await page.waitForURL((url) => url.pathname === '/login', { timeout: 10_000 });
    expect(new URL(page.url()).pathname).toBe('/login');

    await page.goto('/portal');
    await page.waitForURL((url) => url.pathname === '/login', { timeout: 10_000 });
    expect(new URL(page.url()).pathname).toBe('/login');
  });

  test('invalid credentials show error alert and remain on login page', async ({ page }) => {
    await page.goto('/login');
    await page.locator('#login-email').fill(ACCOUNTS.admin.email);
    await page.locator('#login-password').fill('WrongPassword!999');
    await page.locator('form button[type="submit"]').click();

    await expect(page.locator('[role="alert"]').first()).toBeVisible({ timeout: 10_000 });
    expect(new URL(page.url()).pathname).toBe('/login');
  });

  test('admin session persists across reload and invalidates cleanly on logout', async ({
    page,
  }) => {
    await loginAs(page, ACCOUNTS.admin);
    await page.waitForURL(/\/dashboard/, { timeout: 15_000 });

    await page.reload();
    await page.waitForURL(/\/dashboard/, { timeout: 15_000 });
    await expect(page.getByRole('heading').first()).toBeVisible();

    await logout(page);
    await page.goto('/dashboard');
    await page.waitForURL(/\/login/, { timeout: 10_000 });
  });

  test('super admin logs in with TOTP 2FA and accesses platform console', async ({ page }) => {
    await loginAs(page, ACCOUNTS.superAdmin);
    await page.waitForURL(/\/(companies|dashboard)/, { timeout: 15_000 });

    await page.goto('/admin/platform');
    await page.waitForURL(/\/admin\/platform/, { timeout: 10_000 });
    await expect(page.getByRole('heading').first()).toBeVisible();
    await expect(page.getByText(/Two-Factor|Background Jobs|Platform/i).first()).toBeVisible();
  });

  test('first-login forced password change updates credentials and logs back in', async ({
    page,
  }) => {
    const newPassword = 'E2eNewPassword!2026';

    await loginAs(page, ACCOUNTS.forceChange);
    await page.waitForURL(/\/change-password/, { timeout: 15_000 });

    await page.getByLabel(/Current Password/i).fill(SEED_PASSWORD);
    await page.getByLabel(/^New Password/i).fill(newPassword);
    await page.getByLabel(/Confirm New Password/i).fill(newPassword);
    await page.locator('form button[type="submit"]').click();

    await page.waitForURL(/\/login/, { timeout: 15_000 });

    await loginAs(page, ACCOUNTS.forceChange, { password: newPassword });
    await page.waitForURL(/\/dashboard/, { timeout: 15_000 });
  });

  test('employee role is isolated to self-service portal', async ({ browser }) => {
    const empCtx = await createFreshContext(browser);
    try {
      await loginAs(empCtx.page, ACCOUNTS.employee);
      await empCtx.page.waitForURL(/\/portal/, { timeout: 15_000 });

      await empCtx.page.goto('/payroll');
      await empCtx.page.waitForURL((u) => !u.pathname.startsWith('/payroll'), { timeout: 10_000 });
      expect(new URL(empCtx.page.url()).pathname).not.toBe('/login');
      await expect(empCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });

      await empCtx.page.goto('/employees');
      await empCtx.page.waitForURL((u) => !u.pathname.startsWith('/employees'), { timeout: 10_000 });
      expect(new URL(empCtx.page.url()).pathname).not.toBe('/login');
      await expect(empCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });
      empCtx.assertNoErrors();
    } finally {
      await empCtx.context.close();
    }
  });

  test('exec role gets read-only payroll, blocks user management, and switches company cleanly', async ({
    browser,
  }) => {
    const execCtx = await createFreshContext(browser);
    try {
      await loginAs(execCtx.page, ACCOUNTS.exec);
      await execCtx.page.waitForURL(/\/dashboard/, { timeout: 15_000 });

      await execCtx.page.goto('/payroll');
      await execCtx.page.waitForURL(/\/payroll/, { timeout: 10_000 });
      await expect(execCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });
      await expect(execCtx.page.getByRole('link', { name: /process payroll/i })).toHaveCount(0);

      await execCtx.page.goto('/users');
      await execCtx.page.waitForURL((u) => !u.pathname.startsWith('/users'), { timeout: 10_000 });
      expect(new URL(execCtx.page.url()).pathname).not.toBe('/login');

      if (!new URL(execCtx.page.url()).pathname.startsWith('/dashboard')) {
        await execCtx.page.goto('/dashboard');
      }
      await expect(execCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });
      await switchCompany(execCtx.page, 'Selatan Manufacturing');
      await switchCompany(execCtx.page, 'Aurelia Tech');
      execCtx.assertNoErrors();
    } finally {
      await execCtx.context.close();
    }
  });

  test('admin role is blocked from payroll and platform admin routes', async ({ browser }) => {
    const adminCtx = await createFreshContext(browser);
    try {
      await loginAs(adminCtx.page, ACCOUNTS.admin);
      await adminCtx.page.waitForURL(/\/dashboard/, { timeout: 15_000 });

      await adminCtx.page.goto('/payroll');
      await adminCtx.page.waitForURL((u) => !u.pathname.startsWith('/payroll'), { timeout: 10_000 });
      expect(new URL(adminCtx.page.url()).pathname).not.toBe('/login');
      await expect(adminCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });

      await adminCtx.page.goto('/admin/platform');
      await adminCtx.page.waitForURL((u) => !u.pathname.startsWith('/admin/platform'), {
        timeout: 10_000,
      });
      expect(new URL(adminCtx.page.url()).pathname).not.toBe('/login');
      await expect(adminCtx.page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });
      adminCtx.assertNoErrors();
    } finally {
      await adminCtx.context.close();
    }
  });
});
