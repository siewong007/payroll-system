import { readFile } from 'node:fs/promises';
import {
  test as base,
  expect,
  type Browser,
  type BrowserContext,
  type BrowserContextOptions,
  type Download,
  type Page,
} from '@playwright/test';
import { SEED_PASSWORD, generateStableTotp, nextClientIp, type SeedAccount } from './env';

export interface E2EFixtures {
  allowServer5xx: boolean;
}

function attachSafetyMonitors(
  page: Page,
  pageErrors: string[],
  serverErrors: string[],
) {
  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });
  page.on('response', (res) => {
    if (res.url().includes('/api/') && res.status() >= 500) {
      serverErrors.push(`${res.status()} ${res.request().method()} ${res.url()}`);
    }
  });
}

export const test = base.extend<E2EFixtures>({
  allowServer5xx: [false, { option: true }],

  context: async ({ browser }, use) => {
    const context = await browser.newContext({
      extraHTTPHeaders: {
        'x-e2e-client-ip': nextClientIp(false),
      },
    });
    await context.addInitScript(() => {
      try {
        if (!localStorage.getItem('payroll.lang')) {
          localStorage.setItem('payroll.lang', 'en');
        }
      } catch {
        // Ignore storage restrictions
      }
    });
    await use(context);
    await context.close();
  },

  page: async ({ context, allowServer5xx }, use) => {
    const page = await context.newPage();
    const pageErrors: string[] = [];
    const serverErrors: string[] = [];
    attachSafetyMonitors(page, pageErrors, serverErrors);

    await use(page);

    expect(pageErrors, `Uncaught page errors:\n${pageErrors.join('\n')}`).toEqual([]);
    if (!allowServer5xx) {
      expect(serverErrors, `Unexpected 5xx API responses:\n${serverErrors.join('\n')}`).toEqual([]);
    }
  },
});

export { expect };

export async function createFreshContext(
  browser: Browser,
  options: BrowserContextOptions & { officeNetwork?: boolean; forceLocale?: string } = {},
): Promise<{
  context: BrowserContext;
  page: Page;
  assertNoErrors: () => void;
}> {
  const { officeNetwork = false, forceLocale = 'en', extraHTTPHeaders, ...rest } = options;
  const context = await browser.newContext({
    ...rest,
    extraHTTPHeaders: {
      'x-e2e-client-ip': nextClientIp(officeNetwork),
      ...extraHTTPHeaders,
    },
  });
  if (forceLocale) {
    await context.addInitScript((lng) => {
      try {
        if (!localStorage.getItem('payroll.lang')) {
          localStorage.setItem('payroll.lang', lng);
        }
      } catch {
        // Ignore storage restrictions
      }
    }, forceLocale);
  }
  const page = await context.newPage();
  const pageErrors: string[] = [];
  const serverErrors: string[] = [];
  attachSafetyMonitors(page, pageErrors, serverErrors);

  return {
    context,
    page,
    assertNoErrors: () => {
      expect(pageErrors, `Uncaught page errors:\n${pageErrors.join('\n')}`).toEqual([]);
      expect(serverErrors, `Unexpected 5xx API responses:\n${serverErrors.join('\n')}`).toEqual([]);
    },
  };
}

export async function submitLoginForm(
  page: Page,
  account: SeedAccount,
  password = SEED_PASSWORD,
): Promise<void> {
  await page.locator('#login-email').fill(account.email);
  await page.locator('#login-password').fill(password);
  await page.locator('form button[type="submit"]').click();

  if (account.totpSecret) {
    const otpInput = page.locator('input[autocomplete="one-time-code"]');
    await otpInput.waitFor({ state: 'visible', timeout: 10_000 });
    const code = await generateStableTotp(account.totpSecret);
    await otpInput.fill(code);
    await page.locator('form button[type="submit"]').click();
  }
}

export async function loginAs(
  page: Page,
  account: SeedAccount,
  opts: { password?: string; waitForNonLoginUrl?: boolean } = {},
): Promise<void> {
  const { password = SEED_PASSWORD, waitForNonLoginUrl = true } = opts;
  await page.goto('/login');
  await page.locator('#login-email').waitFor({ state: 'visible' });
  await submitLoginForm(page, account, password);

  if (waitForNonLoginUrl) {
    await page.waitForURL((url) => !url.pathname.startsWith('/login'), { timeout: 15_000 });
  }
}

export async function switchCompany(page: Page, companyName: string): Promise<void> {
  const switcher = page.locator('button[aria-haspopup="listbox"]:visible').first();
  await switcher.waitFor({ state: 'visible' });

  const currentLabel = await switcher.innerText();
  if (currentLabel.includes(companyName)) {
    return;
  }

  await switcher.click();
  const option = page.getByRole('option', { name: new RegExp(escapeRegex(companyName), 'i') }).first();
  await option.waitFor({ state: 'visible' });

  const switchResponse = page.waitForResponse(
    (res) => res.url().includes('/api/auth/switch-company') && res.request().method() === 'PUT',
  );
  await option.click();
  const res = await switchResponse;
  expect(res.status(), 'Expected company switch to succeed').toBe(200);

  await expect(page.locator('button[aria-haspopup="listbox"]:visible').first()).toContainText(
    companyName,
  );
}

export async function logout(page: Page): Promise<void> {
  const sidebarSignOut = page.getByRole('button', { name: /^sign out$/i });
  if (await sidebarSignOut.first().isVisible().catch(() => false)) {
    await sidebarSignOut.first().click();
  } else {
    // PortalLayout keeps Sign Out inside the user menu dropdown
    const userMenuBtn = page.locator('header button[aria-haspopup="menu"]').last();
    await userMenuBtn.click();
    await page.getByRole('button', { name: /sign out/i }).click();
  }
  await page.waitForURL((url) => url.pathname === '/login', { timeout: 15_000 });
}

export async function verifyPdfDownload(download: Download): Promise<Buffer> {
  const filePath = await download.path();
  expect(filePath, 'Expected Playwright download path').toBeTruthy();
  const buf = await readFile(filePath!);
  expect(buf.subarray(0, 5).toString('ascii')).toBe('%PDF-');
  expect(buf.length).toBeGreaterThan(200);
  return buf;
}

export async function verifyCsvDownload(
  download: Download,
  expectedSubstring?: string | RegExp,
): Promise<string> {
  const filePath = await download.path();
  expect(filePath, 'Expected Playwright download path').toBeTruthy();
  const text = await readFile(filePath!, 'utf8');
  expect(text.trim().length).toBeGreaterThan(0);
  if (expectedSubstring !== undefined) {
    if (typeof expectedSubstring === 'string') {
      expect(text).toContain(expectedSubstring);
    } else {
      expect(text).toMatch(expectedSubstring);
    }
  }
  return text;
}

function escapeRegex(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}
