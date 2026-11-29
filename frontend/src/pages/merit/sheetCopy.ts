import type { TFunction } from 'i18next';

/** Printed late-row note. A company-edited note is left as written. */
const PRINTED_LATE_GUIDANCE = 'Potongan markah dikira mengikut jumlah minit kelewatan';

/** Hotel-sheet line for the active language. Custom items keep the saved name. */
export function sheetItemName(
  t: TFunction,
  templateKey: string | null | undefined,
  fallback: string,
): string {
  if (!templateKey) return fallback;
  const value = t(`merit.sheet.${templateKey}`, { defaultValue: fallback });
  return typeof value === 'string' ? value : fallback;
}

/** Hotel-sheet guidance for the active language. */
export function sheetItemGuidance(
  t: TFunction,
  guidance: string | null | undefined,
): string | null {
  if (!guidance) return null;
  if (guidance !== PRINTED_LATE_GUIDANCE) return guidance;
  const value = t('merit.sheet.lateGuidance', { defaultValue: guidance });
  return typeof value === 'string' ? value : guidance;
}
