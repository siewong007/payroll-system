import { matchRouteLabelKey } from '@/hooks/useDocumentTitle';
import { ROUTES } from '@/lib/routes';

export interface RecentPageEntry {
  path: string;
  labelKey: string;
}

const STORAGE_KEY = 'payroll-recent-pages';
const MAX_RECENT = 4;

const IGNORED_PREFIXES: ReadonlyArray<string> = [
  ROUTES.LOGIN,
  ROUTES.FORGOT_PASSWORD,
  ROUTES.RESET_PASSWORD,
  ROUTES.CHANGE_PASSWORD,
  ROUTES.OAUTH2_CALLBACK,
  ROUTES.OAUTH2_LINK,
  ROUTES.TERMS,
  ROUTES.PRIVACY,
  ROUTES.COMPLIANCE,
  ROUTES.FORBIDDEN,
  ROUTES.KIOSK,
  ROUTES.ATTENDANCE_SCAN,
];

export function isTrackableRecentPath(pathname: string): boolean {
  if (!pathname || pathname === ROUTES.HOME || pathname === ROUTES.PORTAL) return false;
  return !IGNORED_PREFIXES.some((prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`));
}

export function getRecentPages(): RecentPageEntry[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (entry): entry is RecentPageEntry =>
        Boolean(entry) &&
        typeof entry === 'object' &&
        typeof (entry as RecentPageEntry).path === 'string' &&
        typeof (entry as RecentPageEntry).labelKey === 'string',
    );
  } catch {
    return [];
  }
}

export function recordRecentPage(pathname: string): void {
  if (typeof localStorage === 'undefined' || !isTrackableRecentPath(pathname)) return;
  const labelKey = matchRouteLabelKey(pathname);
  if (!labelKey) return;
  const current = getRecentPages().filter((item) => item.path !== pathname);
  const next: RecentPageEntry[] = [{ path: pathname, labelKey }, ...current].slice(0, MAX_RECENT);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota or privacy-mode restrictions
  }
}

export function clearRecentPages(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Ignore storage restrictions
  }
}
