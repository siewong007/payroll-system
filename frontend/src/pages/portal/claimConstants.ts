import type { Claim } from '@/types';
import i18n from '@/i18n';

export const ALLOWED_CLAIM_EXT_RE = /\.(jpg|jpeg|png|gif|webp|pdf|doc|docx|xls|xlsx)$/i;

export const claimCategoryLabel = (category: string) =>
  i18n.t(`enums.claimCategory.${category}`, { defaultValue: category });

export const STATUS_TABS = [
  { key: null, labelKey: 'common.all' },
  { key: 'draft', labelKey: 'enums.requestStatus.draft' },
  { key: 'pending', labelKey: 'enums.requestStatus.pending' },
  { key: 'approved', labelKey: 'enums.requestStatus.approved' },
  { key: 'rejected', labelKey: 'enums.requestStatus.rejected' },
  { key: 'cancelled', labelKey: 'enums.requestStatus.cancelled' },
  { key: 'processed', labelKey: 'enums.requestStatus.processed' },
] as const;

export const CATEGORIES = [
  'Transport', 'Meals', 'Accommodation', 'Office Expenses',
  'Medical', 'Training', 'Entertainment', 'Other',
];

export const canCancelClaim = (c: Claim) => ['pending', 'approved', 'rejected'].includes(c.status);
export const canDeleteClaim = (c: Claim) => ['draft', 'cancelled'].includes(c.status);

export function isImageFile(filename: string | undefined): boolean {
  if (!filename) return false;
  return /\.(jpg|jpeg|png|gif|webp)$/i.test(filename);
}
