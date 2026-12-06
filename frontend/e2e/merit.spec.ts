import { ACCOUNTS } from './fixtures/env';
import { expect, loginAs, test, verifyCsvDownload } from './fixtures/auth';

test.describe('Hotel Merit & Demerit Subsystem', () => {
  test('hotelManager filters scores, adds catalog item, records and removes mark, exports CSV, and deletes unused catalog item', async ({
    page,
  }) => {
    const suffix = String(Date.now()).slice(-5);
    const customItemName = `E2E Guest Praise ${suffix}`;

    await loginAs(page, ACCOUNTS.hotelManager);
    await page.waitForURL(/\/dashboard/, { timeout: 15_000 });

    await page.goto('/merit');
    await expect(page.getByRole('heading', { name: /Merit/i }).first()).toBeVisible();

    const monthInput = page.locator('input[type="month"]').first();
    await monthInput.fill('2026-12');

    // Verify seeded scores & department filter
    await expect(page.getByText('Nurul Hana Mansor').first()).toBeVisible({ timeout: 10_000 });
    const deptSelect = page.getByLabel(/Department/i).first();
    await deptSelect.selectOption({ index: 0 });

    // Switch to Catalog tab and create custom +4 merit item
    await page.getByRole('tab', { name: /^Catalog$/i }).click();
    await page.getByRole('button', { name: /Add item/i }).click();
    await page.getByRole('combobox', { name: 'Department (required)' }).fill('Housekeeping');
    await page.getByRole('textbox', { name: /^Item/i }).fill(customItemName);
    await page.getByRole('textbox', { name: 'Points (required)' }).fill('4');
    await page.getByRole('button', { name: /^Save$/i }).click();
    await expect(page.getByText(customItemName).first()).toBeVisible({ timeout: 10_000 });

    // Switch back to Scores tab -> choose Nurul Hana Mansor (seeded 108 in Dec 2026)
    await page.getByRole('tab', { name: /^Scores$/i }).click();
    const nurulBtn = page.getByRole('button', { name: /Nurul Hana Mansor/i }).first();
    await expect(nurulBtn).toContainText('108');
    await nurulBtn.click();

    await page.getByLabel(/Search items/i).fill(customItemName);
    await page.getByRole('button', { name: new RegExp(customItemName) }).first().click();
    await page.getByRole('button', { name: /Record a mark/i }).click();

    // Verify updated score (108 + 4 = 112) and persistence across reload
    await expect(nurulBtn).toContainText('112', { timeout: 10_000 });
    await page.reload();
    await page.locator('input[type="month"]').first().fill('2026-12');
    await expect(nurulBtn).toContainText('112', { timeout: 10_000 });

    // Re-select Nurul and delete the mark to restore 108
    await nurulBtn.click();
    const entryRow = page.locator('li', { hasText: customItemName }).first();
    await entryRow.getByRole('button', { name: /^Delete$/i }).click();
    const confirmModal = page.getByRole('dialog');
    await expect(confirmModal).toBeVisible();
    await confirmModal.getByRole('button', { name: /^Delete$/i }).click();
    await expect(confirmModal).toBeHidden({ timeout: 10_000 });
    await expect(nurulBtn).toContainText('108', { timeout: 10_000 });

    // Export CSV
    const csvPromise = page.waitForEvent('download');
    await page.getByRole('button', { name: /Export CSV/i }).click();
    await verifyCsvDownload(await csvPromise, 'Nurul Hana Mansor');

    // Clean up unused custom catalog item
    await page.getByRole('tab', { name: /^Catalog$/i }).click();
    await page.getByLabel(/Search items/i).fill(customItemName);
    const catalogRow = page.locator('li', { hasText: customItemName }).first();
    await catalogRow.getByRole('button', { name: /^Deactivate$/i }).click();
    const deleteItemDialog = page.getByRole('dialog');
    await expect(deleteItemDialog).toBeVisible();
    await deleteItemDialog.getByRole('button', { name: /^Delete$/i }).click();
    await expect(deleteItemDialog).toBeHidden({ timeout: 10_000 });
    await expect(page.locator('li', { hasText: customItemName })).toHaveCount(0);
  });
});
