import { ACCOUNTS } from './fixtures/env';
import { createFreshContext, expect, loginAs, switchCompany, test } from './fixtures/auth';

test.describe('Admin Directory, Calendar, Audit Trail, Operations & Mobile Viewports', () => {
  test('superAdmin accesses all organization/admin consoles and filters audit logs', async ({
    page,
  }) => {
    await loginAs(page, ACCOUNTS.superAdmin);
    await page.waitForURL(/\/(companies|dashboard)/, { timeout: 15_000 });

    await page.goto('/companies');
    await expect(
      page.getByRole('button', { name: /Switch to Aurelia Tech/i }),
    ).toBeVisible({ timeout: 10_000 });
    await switchCompany(page, 'Aurelia Tech');

    const routesToSmoke = [
      '/users',
      '/roles',
      '/user-groups',
      '/teams',
      '/documents',
      '/letters',
      '/backup',
      '/admin/attendance-settings',
      '/admin/platform',
    ];

    for (const route of routesToSmoke) {
      await page.goto(route);
      await expect(page.getByRole('heading').first()).toBeVisible({ timeout: 10_000 });
    }

    // Calendar shows seeded Malaysian/company holidays in December 2026
    await page.goto('/calendar');
    await expect(page.getByRole('heading').first()).toBeVisible();
    await expect(
      page.getByText(/Aurelia Founders Day|Hari Raya|Merdeka|Christmas|holiday/i).first(),
    ).toBeVisible({
      timeout: 10_000,
    });

    // Audit Trail renders logs and supports filtering
    await page.goto('/audit-trail');
    await expect(page.getByRole('heading').first()).toBeVisible();
    await expect(page.locator('tbody tr, [role="row"]').first()).toBeVisible({ timeout: 10_000 });
    const filterSelects = page.locator('select');
    if ((await filterSelects.count()) > 0) {
      await filterSelects.first().selectOption({ index: 1 });
    }
  });

  test('mobile viewport (390x844) renders admin and portal shells without horizontal overflow', async ({
    browser,
  }) => {
    const adminCtx = await createFreshContext(browser, {
      viewport: { width: 390, height: 844 },
    });
    try {
      await loginAs(adminCtx.page, ACCOUNTS.admin);
      await adminCtx.page.waitForURL(/\/dashboard/, { timeout: 15_000 });
      const overflow = await adminCtx.page.evaluate(
        () => document.documentElement.scrollWidth - window.innerWidth,
      );
      expect(overflow).toBeLessThanOrEqual(2);
      adminCtx.assertNoErrors();
    } finally {
      await adminCtx.context.close();
    }

    const portalCtx = await createFreshContext(browser, {
      viewport: { width: 390, height: 844 },
    });
    try {
      await loginAs(portalCtx.page, ACCOUNTS.employee);
      await portalCtx.page.waitForURL(/\/portal/, { timeout: 15_000 });
      await portalCtx.page.goto('/portal/profile');
      const overflow = await portalCtx.page.evaluate(
        () => document.documentElement.scrollWidth - window.innerWidth,
      );
      expect(overflow).toBeLessThanOrEqual(2);
      portalCtx.assertNoErrors();
    } finally {
      await portalCtx.context.close();
    }
  });
});
