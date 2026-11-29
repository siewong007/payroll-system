import type { TFunction } from 'i18next';
import { todayLocalDate } from '@/lib/utils';

/** Both `/employees` and `/documents` clamp `per_page` to 100 server-side, so a
 *  page is asked for and paged through rather than pretending 200 arrives. */
export const PER_PAGE = 20;
export const ALLOWED_UPLOAD_ACCEPT = '.jpg,.jpeg,.png,.gif,.webp,.pdf,.doc,.docx,.xls,.xlsx';
export const MAX_UPLOAD_BYTES = 10 * 1024 * 1024;

export type DocsTarget =
  | { type: 'company' }
  | { type: 'employee'; id: string; name: string; number: string };

export function utcDayMillis(ymd: string): number | null {
  const parts = ymd.split('-');
  if (parts.length !== 3) return null;
  const [y, m, d] = parts.map(Number);
  if (!y || !m || !d) return null;
  return Date.UTC(y, m - 1, d);
}

export function daysBetweenYmd(fromYmd: string, toYmd: string): number | null {
  const fromMs = utcDayMillis(fromYmd);
  const toMs = utcDayMillis(toYmd);
  if (fromMs === null || toMs === null) return null;
  return Math.round((toMs - fromMs) / 86_400_000);
}

export function getStatusColor(status: string, expiryDate: string | null) {
  if (status === 'archived') {
    return 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-300';
  }
  const today = todayLocalDate();
  if (expiryDate && expiryDate < today) {
    return 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300';
  }
  if (status === 'expired') {
    return 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300';
  }
  if (expiryDate) {
    const daysUntil = daysBetweenYmd(today, expiryDate);
    if (daysUntil !== null && daysUntil <= 30) {
      return 'bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300';
    }
  }
  return 'bg-green-50 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300';
}

export function getStatusLabel(
  t: TFunction,
  status: string,
  expiryDate: string | null,
) {
  if (status === 'archived') return t('enums.docStatus.archived');
  const today = todayLocalDate();
  if (expiryDate && expiryDate < today) return t('enums.docStatus.expired');
  if (status === 'expired') return t('enums.docStatus.expired');
  if (expiryDate) {
    const daysUntil = daysBetweenYmd(today, expiryDate);
    if (daysUntil !== null && daysUntil <= 30) {
      return t('enums.docStatus.expiring', { days: daysUntil });
    }
  }
  return t('enums.docStatus.active');
}
