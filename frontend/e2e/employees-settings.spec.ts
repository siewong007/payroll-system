import { ACCOUNTS } from './fixtures/env';
import {
  expect,
  loginAs,
  switchCompany,
  test,
  verifyPdfDownload,
} from './fixtures/auth';

test.describe('Employee Lifecycle, Statutory Forms & Settings CRUD', () => {
  test('employee search, creation, CP22/CP22A PDFs, resignation edit, archive/restore & settings leave types', async ({
    page,
  }) => {
    const suffix = String(Date.now()).slice(-6);
    const empNumber = `E2E-${suffix}`;
    const fullName = `E2E Ahmad Zaki ${suffix}`;
    const leaveTypeName = `E2E Study Leave ${suffix}`;

    await loginAs(page, ACCOUNTS.superAdmin);
    await page.waitForURL(/\/(companies|dashboard)/, { timeout: 15_000 });
    await switchCompany(page, 'Aurelia Tech');

    // 1. Search seeded employee Aisyah and inspect detail via drawer -> View link
    await page.goto('/employees');
    const searchInput = page.getByPlaceholder(/search/i).first();
    await searchInput.fill('Aisyah');
    await expect(page.getByText(/Aisyah/i).first()).toBeVisible();
    await page.getByText(/Aisyah/i).first().click();
    const drawer = page.getByRole('dialog');
    await expect(drawer).toBeVisible({ timeout: 10_000 });
    await drawer.getByRole('link', { name: /^View$/i }).click();
    await page.waitForURL(/\/employees\/[^/]+$/, { timeout: 10_000 });
    await expect(page.getByRole('heading', { name: /Aisyah/i })).toBeVisible();

    // 2. Create new employee
    await page.goto('/employees/new');
    await page.getByLabel(/Employee Number/i).fill(empNumber);
    await page.getByLabel(/Full Name/i).fill(fullName);
    await page.getByLabel(/Email/i).first().fill(`e2e.zaki.${suffix}@aureliatech.test`);
    await page.getByLabel(/Date Joined/i).fill('2026-01-15');
    await page.getByLabel(/Basic Salary/i).fill('3500');

    // Once dirty, UnsavedChangesBar renders Create Employee CTA
    await page.getByRole('button', { name: /Create Employee/i }).first().click();

    const accountDialog = page.getByRole('dialog');
    await expect(accountDialog).toBeVisible({ timeout: 15_000 });
    await accountDialog.getByRole('button', { name: /^Done$/i }).click();
    await page.waitForURL(/\/employees$/, { timeout: 10_000 });

    // 3. Reload to confirm DB persistence and open created employee
    await page.reload();
    await page.getByPlaceholder(/search/i).first().fill(empNumber);
    await expect(page.getByText(fullName).first()).toBeVisible({ timeout: 10_000 });
    await page.getByText(fullName).first().click();
    const createdDrawer = page.getByRole('dialog');
    await expect(createdDrawer).toBeVisible({ timeout: 10_000 });
    await createdDrawer.getByRole('link', { name: /^View$/i }).click();
    await page.waitForURL(/\/employees\/[^/]+$/, { timeout: 10_000 });

    // 4. Download Form CP22 PDF
    const cp22Promise = page.waitForEvent('download');
    await page.getByRole('button', { name: /Form CP22\b/i }).click();
    await verifyPdfDownload(await cp22Promise);

    // 5. Edit employee to set resignation date -> triggers Offboarding card + Form CP22A
    await page.getByRole('button', { name: /^Edit Employee$/i }).click();
    const editModal = page.getByRole('dialog');
    await expect(editModal).toBeVisible();
    await editModal.getByLabel(/Date Resigned/i).fill('2026-12-20');
    await editModal.getByRole('button', { name: /Save/i }).click();
    await expect(editModal).toBeHidden({ timeout: 10_000 });

    await expect(page.getByText(/Offboarding|Final Settlement/i).first()).toBeVisible({
      timeout: 10_000,
    });

    const cp22aPromise = page.waitForEvent('download');
    await page.getByRole('button', { name: /Form CP22A/i }).click();
    await verifyPdfDownload(await cp22aPromise);

    // 6. Archive & Restore employee
    await page.getByRole('button', { name: /^Archive$/i }).click();
    const archiveDialog = page.getByRole('dialog');
    await expect(archiveDialog).toBeVisible();
    await archiveDialog.getByRole('button', { name: /^Archive$/i }).click();
    await expect(page.getByText(/^Archived$/i).first()).toBeVisible({ timeout: 10_000 });

    await page.getByRole('button', { name: /^Restore$/i }).click();
    const restoreDialog = page.getByRole('dialog');
    await expect(restoreDialog).toBeVisible();
    await restoreDialog.getByRole('button', { name: /^Restore$/i }).click();
    await expect(page.getByRole('button', { name: /^Archive$/i })).toBeVisible({
      timeout: 10_000,
    });

    // 7. Settings: Leave Types CRUD & config sections
    await page.goto('/settings');
    await page.getByRole('button', { name: /Leave Types/i }).click();
    await page.getByRole('button', { name: /Add Leave Type/i }).click();

    const leaveModal = page.getByRole('dialog');
    await expect(leaveModal).toBeVisible();
    await leaveModal.getByLabel(/Name/i).first().fill(leaveTypeName);
    await leaveModal.getByLabel(/Default Days/i).fill('5');
    await leaveModal.getByRole('button', { name: /Save|Create/i }).click();
    await expect(leaveModal).toBeHidden({ timeout: 10_000 });

    await expect(page.getByText(leaveTypeName).first()).toBeVisible();
    await page.reload();
    await page.getByRole('button', { name: /Leave Types/i }).click();
    await expect(page.getByText(leaveTypeName).first()).toBeVisible();

    const customRow = page.locator('tr', { hasText: leaveTypeName });
    await customRow.getByRole('button', { name: /^Delete$/i }).click();
    const deleteDialog = page.getByRole('dialog');
    await expect(deleteDialog).toBeVisible();
    await deleteDialog.getByRole('button', { name: /^Delete$/i }).click();
    await expect(page.getByText(leaveTypeName)).toHaveCount(0);

    // Smoke-check Payroll Groups, Pay Components, Code Setup
    await page.getByRole('button', { name: /Payroll Groups/i }).click();
    await expect(page.getByText(/Operations|Monthly Executive/i).first()).toBeVisible();

    await page.getByRole('button', { name: /Pay Components/i }).click();
    await expect(page.getByRole('heading').first()).toBeVisible();

    await page.getByRole('button', { name: /Code Setup/i }).click();
    await expect(page.getByRole('heading').first()).toBeVisible();
  });
});
