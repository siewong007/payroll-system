import type { Claim } from '@/types';
import { FALLBACK_CLAIM_CATEGORIES } from '@/lib/codeFallbacks';
import i18n from '@/i18n';

export const ALLOWED_CLAIM_EXT_RE = /\.(jpg|jpeg|png|gif|webp|pdf|doc|docx|xls|xlsx)$/i;

const CLAIM_CODE_TO_ENUM_KEY: Record<string, string> = Object.fromEntries(
  FALLBACK_CLAIM_CATEGORIES.map((c) => [c.code.toUpperCase(), c.label]),
);

export const claimCategoryLabel = (category: string) => {
  const mappedKey = CLAIM_CODE_TO_ENUM_KEY[category.trim().toUpperCase()] ?? category;
  return i18n.t(`enums.claimCategory.${mappedKey}`, { defaultValue: mappedKey });
};

export const STATUS_TABS = [
  { key: null, labelKey: 'common.all' },
  { key: 'draft', labelKey: 'enums.requestStatus.draft' },
  { key: 'pending', labelKey: 'enums.requestStatus.pending' },
  { key: 'approved', labelKey: 'enums.requestStatus.approved' },
  { key: 'rejected', labelKey: 'enums.requestStatus.rejected' },
  { key: 'cancelled', labelKey: 'enums.requestStatus.cancelled' },
  { key: 'processed', labelKey: 'enums.requestStatus.processed' },
] as const;

export const CATEGORIES = FALLBACK_CLAIM_CATEGORIES.map((c) => c.code);

export const canCancelClaim = (c: Claim) => ['pending', 'approved', 'rejected'].includes(c.status);
export const canDeleteClaim = (c: Claim) =>
  ['draft', 'cancelled'].includes(c.status) && !c.reviewed_at;

export function isImageFile(filename: string | undefined): boolean {
  if (!filename) return false;
  return /\.(jpg|jpeg|png|gif|webp)$/i.test(filename);
}
