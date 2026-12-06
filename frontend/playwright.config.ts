import { defineConfig, devices } from '@playwright/test';

const apiPort = process.env.E2E_API_PORT || '18080';
const webPort = process.env.E2E_WEB_PORT || '15173';
const baseURL = `http://localhost:${webPort}`;

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  timeout: 60_000,
  expect: {
    timeout: 10_000,
  },
  reporter: process.env.CI
    ? [['github'], ['html', { open: 'never' }]]
    : [['list'], ['html', { open: 'never' }]],
  use: {
    baseURL,
    serviceWorkers: 'block',
    locale: 'en-MY',
    timezoneId: 'Asia/Kuala_Lumpur',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    video: 'retain-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
      },
    },
  ],
  webServer: {
    command: `VITE_DEV_API_PROXY_TARGET=http://127.0.0.1:${apiPort} E2E_DISABLE_TURNSTILE=1 VITE_TURNSTILE_SITE_KEY="" bunx vite --host localhost --port ${webPort} --strictPort`,
    url: `${baseURL}/login`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
