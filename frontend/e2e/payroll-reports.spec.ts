import { ACCOUNTS } from './fixtures/env';
import {
  createFreshContext,
  expect,
  loginAs,
  switchCompany,
  test,
  verifyCsvDownload,
  verifyPdfDownload,
} from './fixtures/auth';

test.describe('Payroll Processing, Four-Eyes Approval, Journal & Reports', () => {
  test('payrollAdmin processes Dec 2026 payroll and submits; superAdmin approves, previews journal, and downloads payslips PDF; reports render cleanly', async ({
    browser,
  }) => {
    let runUrl: string | undefined;

    // Context A: Payroll Admin inspects payroll routes and processes Dec 2026 on Monthly Executive
    const payrollCtx = await createFreshContext(browser);
    try {
      const page = payrollCtx.page;
      await loginAs(page, ACCOUNTS.payrollAdmin);
      await page.waitForURL(/\/dashboard/, { timeout: 15_000 });
      await switchCompany(page, 'Aurelia Tech');

      await page.goto('/payroll');
      await expect(page.getByRole('heading').first()).toBeVisible();

      await page.goto('/payroll/runs');
      await expect(page.getByRole('heading').first()).toBeVisible();

      await page.goto('/payroll/opening-balances');
      await expect(page.getByRole('heading').first()).toBeVisible();

      await page.goto('/payroll/process');
      const groupSelect = page.getByLabel(/Payroll Group/i);
      await expect(groupSelect).toBeVisible();
      const execOption = groupSelect.locator('option', { hasText: /Monthly Executive/i }).first();
      const execVal = await execOption.getAttribute('value');
      expect(execVal, 'Expected Monthly Executive payroll group in seed').toBeTruthy();
      await groupSelect.selectOption(execVal!);

      const yearSelect = page.getByLabel(/Year/i).first();
      if (await yearSelect.isVisible().catch(() => false)) {
        await yearSelect.selectOption('2026');
      }
      const monthSelect = page.getByLabel(/Month/i).first();
      if (await monthSelect.isVisible().catch(() => false)) {
        await monthSelect.selectOption('12');
      }

      await page.getByRole('button', { name: /Review Payroll/i }).click();

      const processBtn = page.getByRole('button', { name: /Process Payroll|Confirm & Process/i });
      await expect(processBtn).toBeVisible({ timeout: 15_000 });
      await expect(processBtn).toBeEnabled();
      await processBtn.click();

      // Background job redirects to /payroll/<runId> on completion
      await page.waitForURL(/\/payroll\/[0-9a-f-]{10,}$/i, { timeout: 30_000 });
      runUrl = new URL(page.url()).pathname;

      // Open Payslip Breakdown Drawer for the first employee row
      const firstRow = page.locator('tbody tr').first();
      await expect(firstRow).toBeVisible({ timeout: 10_000 });
      await firstRow.getByRole('button').first().click();
      const breakdownDrawer = page.getByRole('dialog');
      await expect(breakdownDrawer).toBeVisible({ timeout: 10_000 });
      await page.keyboard.press('Escape');
      await expect(breakdownDrawer).toBeHidden();

      // Submit for Approval -> wait for PUT 200 and verify Submit button disappears & Approve is hidden for payrollAdmin
      await page.getByRole('button', { name: /Submit for Approval/i }).click();
      const submitDialog = page.getByRole('dialog');
      await expect(submitDialog).toBeVisible();
      const submitResponse = page.waitForResponse(
        (res) =>
          res.url().includes('/submit-approval') &&
          res.request().method() === 'PUT' &&
          res.status() === 200,
        { timeout: 15_000 },
      );
      await submitDialog.getByRole('button', { name: /Submit|Confirm/i }).last().click();
      await submitResponse;
      await expect(submitDialog).toBeHidden({ timeout: 10_000 });

      await expect(page.getByRole('button', { name: /Submit for Approval/i })).toBeHidden({
        timeout: 10_000,
      });
      await expect(page.getByRole('button', { name: /^Approve$/i })).toHaveCount(0);

      // Verify all 7 Reports tabs render and export statutory CSV
      await page.goto('/reports');
      const tabNames = [
        /Payroll Summary/i,
        /Department/i,
        /Statutory/i,
        /Leave/i,
        /Claims/i,
        /EA Form/i,
        /Form E/i,
      ];
      for (const tabRegex of tabNames) {
        await page.getByRole('tab', { name: tabRegex }).click();
        await expect(page.getByRole('tabpanel')).toBeVisible();
      }

      await page.getByRole('tab', { name: /Statutory/i }).click();
      const csvBtn = page.getByRole('button', { name: /Export CSV/i }).first();
      await expect(csvBtn).toBeVisible({ timeout: 10_000 });
      const csvDownloadPromise = page.waitForEvent('download');
      await csvBtn.click();
      await verifyCsvDownload(await csvDownloadPromise, 'Employee,ID');

      payrollCtx.assertNoErrors();
    } finally {
      await payrollCtx.context.close();
    }

    expect(runUrl).toMatch(/^\/payroll\//);

    // Context B: Super Admin approves the submitted run, inspects balanced Journal Preview & downloads Payslips PDF
    const superCtx = await createFreshContext(browser);
    try {
      const page = superCtx.page;
      const lazyAssetRequests: string[] = [];
      page.on('request', (req) => {
        const url = req.url();
        if (/payroll_pdf_wasm.*\.wasm|NotoSans-.*\.ttf/i.test(url)) {
          lazyAssetRequests.push(url);
        }
      });

      await loginAs(page, ACCOUNTS.superAdmin);
      await page.waitForURL(/\/(companies|dashboard)/, { timeout: 15_000 });
      await switchCompany(page, 'Aurelia Tech');

      await page.goto(runUrl!);
      const approveBtn = page.getByRole('button', { name: /^Approve$/i });
      await expect(approveBtn).toBeEnabled({ timeout: 10_000 });
      await approveBtn.click();

      const approveDialog = page.getByRole('dialog');
      await expect(approveDialog).toBeVisible();
      await approveDialog.getByRole('button', { name: /Approve/i }).last().click();
      await expect(approveDialog).toBeHidden({ timeout: 10_000 });

      // Journal Preview lives inside the Actions menu once run is approved & caller has mark_payroll_paid
      await expect(approveBtn).toBeHidden({ timeout: 10_000 });
      await page.getByRole('button', { name: /^Actions$/i }).click();
      const journalBtn = page.getByRole('menuitem', { name: /Journal Preview/i });
      await expect(journalBtn).toBeVisible({ timeout: 10_000 });
      await journalBtn.click();
      const journalModal = page.getByRole('dialog');
      await expect(journalModal).toBeVisible({ timeout: 10_000 });
      await expect(journalModal.getByText(/Journal preview/i)).toBeVisible();
      await expect(journalModal.getByText(/does not balance/i)).toHaveCount(0);
      await page.keyboard.press('Escape');
      await expect(journalModal).toBeHidden();

      // Ensure zero PDF WASM or NotoSans font bytes were loaded before requesting a PDF
      expect(lazyAssetRequests).toHaveLength(0);

      // Download consolidated Payslips PDF (triggers lazy WASM + NotoSans worker load)
      const payslipsPromise = page.waitForEvent('download');
      await page.getByRole('button', { name: /Download Payslips/i }).click();
      await verifyPdfDownload(await payslipsPromise);
      expect(lazyAssetRequests.some((u) => /payroll_pdf_wasm.*\.wasm/i.test(u))).toBe(true);
      expect(lazyAssetRequests.some((u) => /NotoSans-.*\.ttf/i.test(u))).toBe(true);

      superCtx.assertNoErrors();
    } finally {
      await superCtx.context.close();
    }
  });
});
