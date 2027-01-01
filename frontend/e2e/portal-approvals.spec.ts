import { ACCOUNTS, VALID_PNG_BUFFER } from './fixtures/env';
import {
  createFreshContext,
  expect,
  loginAs,
  test,
  verifyPdfDownload,
} from './fixtures/auth';

test.describe('Employee Portal Self-Service & Manager Approvals Flow', () => {
  test('employee submits leave, receipt claim, and overtime; HR manager approves/rejects; employee sees updated statuses', async ({
    browser,
  }) => {
    const tag = String(Date.now()).slice(-5);
    const leaveReason = `E2E Annual Leave ${tag}`;
    const claimTitle = `E2E Grab Receipt ${tag}`;
    const otReason = `E2E Late Deployment ${tag}`;

    const empCtx = await createFreshContext(browser);
    try {
      const page = empCtx.page;
      await loginAs(page, ACCOUNTS.employee);
      await page.waitForURL(/\/portal/, { timeout: 15_000 });

      // 1. Portal Profile
      await page.goto('/portal/profile');
      await expect(page.getByText(/Aisyah/i).first()).toBeVisible();

      // 2. Portal Payslips PDF download
      await page.goto('/portal/payslips');
      const downloadBtn = page.getByRole('button', { name: /download.*pdf|payslip/i }).first();
      await expect(downloadBtn).toBeVisible({ timeout: 10_000 });
      const pdfPromise = page.waitForEvent('download');
      await downloadBtn.click();
      await verifyPdfDownload(await pdfPromise);

      // 3. Portal Team Calendar & Notifications smoke
      await page.goto('/portal/team-calendar');
      await expect(page.getByRole('heading').first()).toBeVisible();
      await page.goto('/portal/notifications');
      await expect(page.getByRole('heading').first()).toBeVisible();

      // 4. Submit Leave Request (full-page view swap inside /portal/leave)
      await page.goto('/portal/leave');
      await page.getByRole('button', { name: /Apply for Leave/i }).first().click();
      await expect(page.getByRole('heading', { name: /Apply for Leave/i })).toBeVisible({
        timeout: 10_000,
      });

      const leaveTypeSelect = page.getByRole('combobox', { name: /Select leave type/i });
      const annualOption = leaveTypeSelect.locator('option', { hasText: /Annual Leave/i }).first();
      const annualVal = await annualOption.getAttribute('value');
      if (annualVal) {
        await leaveTypeSelect.selectOption(annualVal);
      }

      await page.getByLabel(/Start Date/i).fill('2026-12-21');
      await page.getByLabel(/End Date/i).fill('2026-12-21');
      await page.getByLabel(/Reason/i).fill(leaveReason);
      await page.getByRole('button', { name: /Submit Leave Request/i }).click();

      const activitiesTab = page.getByRole('tab', { name: /Activities/i });
      await expect(activitiesTab).toBeVisible({ timeout: 10_000 });
      await activitiesTab.click();
      await expect(page.getByText(leaveReason).first()).toBeVisible({ timeout: 10_000 });

      // 5. Submit Claim with real PNG receipt upload (full-page view swap inside /portal/claims)
      await page.goto('/portal/claims');
      await page.getByRole('button', { name: /Add Expense/i }).first().click();
      const claimTitleInput = page.getByLabel(/^Title/i);
      await expect(claimTitleInput).toBeVisible({ timeout: 10_000 });

      await page.locator('#receipt-upload').setInputFiles({
        name: 'receipt.png',
        mimeType: 'image/png',
        buffer: VALID_PNG_BUFFER,
      });
      await expect(page.getByText('Uploaded successfully')).toBeVisible({ timeout: 10_000 });
      await claimTitleInput.fill(claimTitle);
      await page.getByLabel(/^Amount \(RM\)/i).fill('45.50');
      await page.getByLabel(/^Expense Date/i).fill('2026-12-03');
      await page.getByRole('button', { name: /Create & Submit/i }).click();
      await expect(page.getByText(claimTitle).first()).toBeVisible({ timeout: 10_000 });

      // 6. Submit Overtime Request
      await page.goto('/portal/overtime');
      await page.getByRole('button', { name: /Apply OT/i }).first().click();
      const otDialog = page.getByRole('dialog');
      await expect(otDialog).toBeVisible();

      await otDialog.locator('#ot-date').fill('2027-01-12');
      await otDialog.locator('#ot-reason').fill(otReason);
      await otDialog.getByRole('button', { name: /Submit Application/i }).click();
      await expect(otDialog).toBeHidden({ timeout: 10_000 });
      await expect(page.getByText(otReason).first()).toBeVisible();

      empCtx.assertNoErrors();
    } finally {
      await empCtx.context.close();
    }

    // Context B: HR Manager approves Leave & Claim and rejects Overtime
    const hrCtx = await createFreshContext(browser);
    try {
      const page = hrCtx.page;
      await loginAs(page, ACCOUNTS.hrManager);
      await page.waitForURL(/\/dashboard/, { timeout: 15_000 });

      await page.goto('/approvals');
      const leaveRow = page.locator('tr', { hasText: leaveReason }).first();
      await expect(leaveRow).toBeVisible({ timeout: 10_000 });
      await leaveRow.click();
      const approveDrawer = page.getByRole('dialog');
      await expect(approveDrawer).toBeVisible();
      await approveDrawer.getByRole('button', { name: /^Approve$/i }).click();
      await expect(approveDrawer).toBeHidden({ timeout: 10_000 });

      // Claims tab -> Approve Claim
      await page.getByRole('button', { name: /^Expense Claims$/i }).click();
      const claimRow = page.locator('tr', { hasText: claimTitle }).first();
      await expect(claimRow).toBeVisible({ timeout: 10_000 });
      await claimRow.click();
      const claimDrawer = page.getByRole('dialog');
      await expect(claimDrawer).toBeVisible();
      await claimDrawer.getByRole('button', { name: /^Approve$/i }).click();
      await expect(claimDrawer).toBeHidden({ timeout: 10_000 });

      // Overtime tab -> Reject Overtime with note
      await page.getByRole('button', { name: /^Overtime$/i }).click();
      const otRow = page.locator('tr', { hasText: otReason }).first();
      await expect(otRow).toBeVisible({ timeout: 10_000 });
      await otRow.click();
      const otDrawer = page.getByRole('dialog');
      await expect(otDrawer).toBeVisible();
      await otDrawer.locator('textarea').first().fill('Resubmit with supervisor pre-approval');
      await otDrawer.getByRole('button', { name: /^Reject$/i }).click();
      await expect(otDrawer).toBeHidden({ timeout: 10_000 });

      hrCtx.assertNoErrors();
    } finally {
      await hrCtx.context.close();
    }

    // Context A: Employee reloads and verifies final statuses
    const verifyCtx = await createFreshContext(browser);
    try {
      const page = verifyCtx.page;
      await loginAs(page, ACCOUNTS.employee);
      await page.waitForURL(/\/portal/, { timeout: 15_000 });

      await page.goto('/portal/leave');
      await page.getByRole('tab', { name: /Activities/i }).click();
      const leaveRow = page.locator('tr', { hasText: leaveReason }).first();
      await expect(leaveRow).toContainText(/Approved/i, { timeout: 10_000 });

      await page.goto('/portal/claims');
      const claimRow = page.locator('tr', { hasText: claimTitle }).first();
      await expect(claimRow).toContainText(/Approved/i, { timeout: 10_000 });

      await page.goto('/portal/overtime');
      const otRow = page.locator('div.px-4', { hasText: otReason }).first();
      await expect(otRow).toContainText(/Rejected/i, { timeout: 10_000 });
      await expect(otRow).toContainText('Resubmit with supervisor pre-approval');

      verifyCtx.assertNoErrors();
    } finally {
      await verifyCtx.context.close();
    }
  });
});
