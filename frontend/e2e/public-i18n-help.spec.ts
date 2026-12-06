import { ACCOUNTS } from './fixtures/env';
import { createFreshContext, expect, loginAs, test } from './fixtures/auth';

test.describe('Public Legal Pages, Help Centre, i18n, Command Palette & PWA Assets', () => {
  test('public legal pages render terms, privacy, and compliance tabs without auth', async ({
    page,
  }) => {
    await page.goto('/terms');
    await expect(page.getByRole('heading').first()).toBeVisible();

    await page.getByRole('link', { name: /privacy/i }).click();
    await page.waitForURL(/\/privacy/, { timeout: 10_000 });
    await expect(page.getByRole('heading').first()).toBeVisible();

    await page.getByRole('link', { name: /compliance|statutory/i }).click();
    await page.waitForURL(/\/compliance/, { timeout: 10_000 });
    await expect(page.getByText(/EPF|Employment Act|LHDN/i).first()).toBeVisible();
  });

  test('public help centre supports search, article view, and graceful missing-article state', async ({
    page,
  }) => {
    await page.goto('/help');
    await expect(page.getByRole('heading').first()).toBeVisible();

    const searchInput = page.locator('input[type="search"], input[placeholder*="Search" i]').first();
    await searchInput.fill('password');

    const articleLink = page.locator('a[href^="/help/"]').first();
    await expect(articleLink).toBeVisible();
    await articleLink.click();

    await page.waitForURL(/\/help\/[^/]+/, { timeout: 10_000 });
    await expect(page.getByRole('heading').first()).toBeVisible();

    await page.goto('/help/non-existent-article-slug-e2e');
    await expect(page.getByRole('heading').first()).toBeVisible();
  });

  test('language switcher updates UI across all 4 locales and persists in localStorage', async ({
    page,
  }) => {
    await page.goto('/login');
    const switcher = page.getByRole('combobox').first();

    const locales: { code: string; expectedText: RegExp }[] = [
      { code: 'ms', expectedText: /Log masuk/i },
      { code: 'zh-CN', expectedText: /登录/ },
      { code: 'zh-TW', expectedText: /登入/ },
      { code: 'en', expectedText: /Sign In/i },
    ];

    for (const loc of locales) {
      await switcher.selectOption(loc.code);

      await expect(page.locator('form button[type="submit"]')).toContainText(loc.expectedText);
      const stored = await page.evaluate(() => localStorage.getItem('payroll.lang'));
      expect(stored).toBe(loc.code);
    }

    await page.reload();
    expect(await page.evaluate(() => localStorage.getItem('payroll.lang'))).toBe('en');
    await expect(page.locator('form button[type="submit"]')).toContainText(/Sign In/i);
  });

  test('authenticated command palette, in-app help, portal help, and 404 route work cleanly', async ({
    browser,
  }) => {
    const adminCtx = await createFreshContext(browser);
    try {
      await loginAs(adminCtx.page, ACCOUNTS.admin);
      await adminCtx.page.waitForURL(/\/dashboard/, { timeout: 15_000 });

      await adminCtx.page.keyboard.press('Control+k');
      const paletteDialog = adminCtx.page.getByRole('dialog');
      await expect(paletteDialog).toBeVisible();
      await adminCtx.page.keyboard.press('Escape');
      await expect(paletteDialog).toBeHidden();

      await adminCtx.page.goto('/app/help');
      await expect(adminCtx.page.getByRole('heading').first()).toBeVisible();

      await adminCtx.page.goto('/does-not-exist-e2e-route');
      await expect(adminCtx.page.getByRole('heading').first()).toBeVisible();
      adminCtx.assertNoErrors();
    } finally {
      await adminCtx.context.close();
    }

    const empCtx = await createFreshContext(browser);
    try {
      await loginAs(empCtx.page, ACCOUNTS.employee);
      await empCtx.page.waitForURL(/\/portal/, { timeout: 15_000 });

      await empCtx.page.goto('/portal/help');
      await expect(empCtx.page.getByRole('heading').first()).toBeVisible();
      empCtx.assertNoErrors();
    } finally {
      await empCtx.context.close();
    }
  });

  test('PWA manifest, version metadata, and offline fallback serve cleanly', async ({
    request,
  }) => {
    const manifestRes = await request.get('/manifest.webmanifest');
    expect(manifestRes.status()).toBe(200);
    const manifest = (await manifestRes.json()) as { name?: string; start_url?: string };
    expect(manifest.name).toBeTruthy();
    expect(manifest.start_url).toBeTruthy();

    const versionRes = await request.get('/version.json');
    expect(versionRes.status()).toBe(200);
    const versionJson = (await versionRes.json()) as { version?: string; buildId?: string };
    expect(versionJson.version || versionJson.buildId).toBeTruthy();

    const offlineRes = await request.get('/offline.html');
    expect(offlineRes.status()).toBe(200);
    expect(await offlineRes.text()).toContain('<html');
  });
});
