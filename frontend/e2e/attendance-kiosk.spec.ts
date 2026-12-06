import type { Page } from '@playwright/test';
import { ACCOUNTS, KIOSK_SECRETS, KLCC_COORDS } from './fixtures/env';
import {
  createFreshContext,
  expect,
  loginAs,
  submitLoginForm,
  test,
} from './fixtures/auth';

async function performCheckOut(page: Page) {
  const checkOutBtn = page.getByRole('button', { name: /^Check out$/i });
  await expect(checkOutBtn).toBeVisible({ timeout: 10_000 });
  await checkOutBtn.click();

  const skipPhoto = page.getByRole('button', { name: /Continue Without Photo/i });
  const confirmOut = page.getByRole('button', { name: /Tap again to confirm/i });
  await expect(skipPhoto.or(confirmOut)).toBeVisible({ timeout: 10_000 });

  const checkOutPromise = page.waitForResponse(
    (res) =>
      res.url().includes('/api/attendance/check-out') &&
      res.request().method() === 'POST' &&
      res.status() === 200,
    { timeout: 10_000 },
  );

  if (await skipPhoto.isVisible()) {
    await skipPhoto.click();
  } else {
    await confirmOut.click();
    if (
      await skipPhoto
        .waitFor({ state: 'visible', timeout: 3_000 })
        .then(() => true)
        .catch(() => false)
    ) {
      await skipPhoto.click();
    }
  }

  await checkOutPromise;
  await expect(checkOutBtn).toBeHidden({ timeout: 10_000 });
  await expect(
    page.getByText(/All done for today|Ready when you are/i).first(),
  ).toBeVisible({ timeout: 10_000 });
}

test.describe('Attendance Console, Public Kiosk, QR Scan & Employee Check-Out', () => {
  test('admin views attendance tabs and live QR; public kiosk scrubs secret; manager checks in via scan QR & checks out; employee shows personal pass & checks out', async ({
    browser,
  }) => {
    // 1. Admin checks attendance console tabs and QrPanel canvas
    const adminCtx = await createFreshContext(browser);
    try {
      const page = adminCtx.page;
      await loginAs(page, ACCOUNTS.admin);
      await page.waitForURL(/\/dashboard/, { timeout: 15_000 });

      await page.goto('/attendance');
      await expect(page.getByRole('heading').first()).toBeVisible();
      await page.getByRole('button', { name: /Show QR code/i }).click();
      await expect(page.locator('canvas').first()).toBeVisible({ timeout: 10_000 });

      for (const tabRegex of [/Summary/i, /Anomalies/i, /Shifts/i, /Settings/i, /Records/i]) {
        const tab = page.getByRole('tab', { name: tabRegex }).first();
        if (await tab.isVisible().catch(() => false)) {
          await tab.click();
        }
      }
      adminCtx.assertNoErrors();
    } finally {
      await adminCtx.context.close();
    }

    // 2. Public Kiosk active secret: 0 auth refreshes, URL scrubbed to /kiosk, captures live token
    let liveQrToken: string | undefined;
    const kioskCtx = await createFreshContext(browser);
    try {
      const page = kioskCtx.page;
      let refreshCalls = 0;
      page.on('request', (req) => {
        if (req.url().includes('/api/auth/refresh')) {
          refreshCalls += 1;
        }
      });

      const qrResponsePromise = page.waitForResponse(
        (res) =>
          res.url().includes('/api/attendance/kiosk/qr') &&
          res.request().method() === 'POST' &&
          res.status() === 200,
        { timeout: 15_000 },
      );

      await page.goto(`/kiosk#${KIOSK_SECRETS.klActive}`);
      const qrRes = await qrResponsePromise;
      const qrJson = (await qrRes.json()) as { token?: string };
      liveQrToken = qrJson.token ?? '';
      expect(liveQrToken.length).toBeGreaterThan(10);

      expect(new URL(page.url()).pathname).toBe('/kiosk');
      expect(new URL(page.url()).hash).toBe('');
      expect(refreshCalls).toBe(0);
      await expect(page.locator('canvas').first()).toBeVisible({ timeout: 10_000 });

      kioskCtx.assertNoErrors();
    } finally {
      await kioskCtx.context.close();
    }

    // 3. Public Kiosk revoked secret shows disconnected/error card
    const revokedCtx = await createFreshContext(browser);
    try {
      const page = revokedCtx.page;
      await page.goto(`/kiosk#${KIOSK_SECRETS.klRevoked}`);
      await expect(
        page.getByText(/disconnected|revoked|invalid|unavailable/i).first(),
      ).toBeVisible({ timeout: 15_000 });
      revokedCtx.assertNoErrors();
    } finally {
      await revokedCtx.context.close();
    }

    // 4. Manager scans live QR at office IP & KLCC coordinates -> auto check-in -> two-tap check-out
    const managerCtx = await createFreshContext(browser, {
      officeNetwork: true,
      geolocation: KLCC_COORDS,
      permissions: ['geolocation'],
    });
    try {
      const page = managerCtx.page;
      await page.goto(`/attendance/scan?token=${encodeURIComponent(liveQrToken ?? '')}`);
      await page.waitForURL(/\/login/, { timeout: 10_000 });
      expect(new URL(page.url()).searchParams.get('redirect')).toContain('/attendance/scan');

      await submitLoginForm(page, ACCOUNTS.manager);
      await page.waitForURL(/\/attendance\/scan/, { timeout: 15_000 });
      const scanSkipPhoto = page.getByRole('button', { name: /Continue Without Photo/i });
      if (
        await scanSkipPhoto
          .waitFor({ state: 'visible', timeout: 8_000 })
          .then(() => true)
          .catch(() => false)
      ) {
        await scanSkipPhoto.click();
      }
      await expect(
        page.getByText(/checked in|recorded|success|all done/i).first(),
      ).toBeVisible({ timeout: 15_000 });

      await page.goto('/my/attendance');
      await performCheckOut(page);
      managerCtx.assertNoErrors();
    } finally {
      await managerCtx.context.close();
    }

    // 5. Employee (Aisyah, seeded open session) views Personal Kiosk Pass & performs two-tap check-out
    const empCtx = await createFreshContext(browser, {
      officeNetwork: true,
      geolocation: KLCC_COORDS,
      permissions: ['geolocation'],
    });
    try {
      const page = empCtx.page;
      await loginAs(page, ACCOUNTS.employee);
      await page.waitForURL(/\/portal/, { timeout: 15_000 });

      await page.goto('/portal/attendance');
      const showPassBtn = page.getByRole('button', { name: /Show Kiosk.*Pass/i });
      await expect(showPassBtn).toBeVisible({ timeout: 10_000 });
      await showPassBtn.click();

      const passModal = page.getByRole('dialog');
      await expect(passModal).toBeVisible({ timeout: 10_000 });
      await expect(
        passModal.getByRole('img', { name: /Personal Kiosk Pass/i }),
      ).toBeVisible({ timeout: 10_000 });
      await page.keyboard.press('Escape');
      await expect(passModal).toBeHidden();

      await performCheckOut(page);
      empCtx.assertNoErrors();
    } finally {
      await empCtx.context.close();
    }
  });
});
