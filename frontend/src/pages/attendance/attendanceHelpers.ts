import { QrCode, Fingerprint, User, ShieldCheck, Camera } from 'lucide-react';
import i18n, { intlLocale } from '@/i18n';
import {
  formatTime as formatTimeL,
  formatDateMedium,
  formatDateTime as formatDateTimeL,
} from '@/lib/format';

const zoneDateFormatters = new Map<string, Intl.DateTimeFormat>();

function getZoneDateFormatter(timeZone?: string): Intl.DateTimeFormat {
  const key = timeZone ?? '';
  let formatter = zoneDateFormatters.get(key);
  if (!formatter) {
    // i18n-ok: en-CA produces ISO YYYY-MM-DD for API params, not display.
    formatter = new Intl.DateTimeFormat(
      'en-CA',
      timeZone ? { timeZone, year: 'numeric', month: '2-digit', day: '2-digit' } : undefined,
    );
    zoneDateFormatters.set(key, formatter);
  }
  return formatter;
}

/**
 * Today's date on the *company* calendar, not the viewer's. Attendance days
 * are bucketed in the company timezone server-side, so a viewer in another
 * zone (or near midnight) would otherwise label the wrong day "today".
 */
export function todayInZone(timeZone: string | undefined): string {
  try {
    return getZoneDateFormatter(timeZone || 'Asia/Kuala_Lumpur').format(new Date());
  } catch {
    return getZoneDateFormatter().format(new Date());
  }
}

export function firstOfMonth(day: string): string {
  return `${day.slice(0, 7)}-01`;
}

export const STATUS_COLORS = {
  present: 'bg-emerald-50 text-emerald-800 border border-emerald-200 dark:bg-emerald-500/12 dark:text-emerald-300 dark:border-emerald-500/25',
  late: 'bg-amber-50 text-amber-800 border border-amber-200 dark:bg-amber-500/12 dark:text-amber-300 dark:border-amber-500/25',
  absent: 'bg-red-50 text-red-800 border border-red-200 dark:bg-red-500/12 dark:text-red-300 dark:border-red-500/25',
  half_day: 'bg-blue-50 text-blue-800 border border-blue-200 dark:bg-blue-500/12 dark:text-blue-300 dark:border-blue-500/25',
} as const;

export const METHOD_CONFIG = {
  qr_code: { icon: QrCode, color: 'text-[var(--accent-1)]' },
  face_id: { icon: Fingerprint, color: 'text-sky-600 dark:text-sky-400' },
  qr_and_face_id: { icon: ShieldCheck, color: 'text-emerald-600 dark:text-emerald-400' },
  kiosk_photo: { icon: Camera, color: 'text-amber-600 dark:text-amber-400' },
  manual: { icon: User, color: 'text-[var(--muted-foreground)]' },
} as const;

export function attStatusLabel(status: string): string {
  return i18n.t(`enums.attendanceStatus.${status}`, { defaultValue: status });
}

export function attMethodLabel(method: string): string {
  return i18n.t(`enums.attendanceMethod.${method}`, { defaultValue: method });
}

const zonedDisplayFormatters = new Map<string, Intl.DateTimeFormat>();

function getZonedDisplayFormatter(
  locale: string,
  timeZone: string,
  kind: 'time' | 'date',
): Intl.DateTimeFormat {
  const key = `${locale}|${timeZone}|${kind}`;
  let fmt = zonedDisplayFormatters.get(key);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(
      locale,
      kind === 'time'
        ? { timeZone, hour: '2-digit', minute: '2-digit' }
        : { timeZone, day: 'numeric', month: 'short', year: 'numeric' },
    );
    zonedDisplayFormatters.set(key, fmt);
  }
  return fmt;
}

export function formatTime(iso: string | null, timeZone?: string) {
  if (!iso) return '—';
  if (!timeZone) return formatTimeL(iso);
  try {
    return getZonedDisplayFormatter(intlLocale(), timeZone, 'time').format(new Date(iso));
  } catch {
    return formatTimeL(iso);
  }
}

export function formatDate(iso: string, timeZone?: string) {
  if (!timeZone) return formatDateMedium(iso);
  try {
    return getZonedDisplayFormatter(intlLocale(), timeZone, 'date').format(new Date(iso));
  } catch {
    return formatDateMedium(iso);
  }
}

export function formatDateTime(iso: string | null) {
  return iso ? formatDateTimeL(iso) : '—';
}
