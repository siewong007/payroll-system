export type CheckInApiError = { response?: { status?: number; data?: { error?: string } } };

export type State =
  | 'authenticating'
  | 'locating'
  | 'needs-face-id'
  | 'needs-photo'
  | 'checking-in'
  | 'success'
  | 'already-checked-in'
  | 'location-required'
  | 'outside-geofence'
  | 'offsite-network'
  | 'device-not-approved'
  | 'photo-required'
  | 'expired-code'
  | 'stale-session'
  | 'no-employee'
  | 'error'
  | 'no-token';

export const PENDING_QR_TOKEN_KEY = 'pending_attendance_qr_token';

export function extractTokenParam(raw: string): string | null {
  const trimmed = raw.replace(/^[?#]/, '');
  if (!trimmed) return null;
  const val = new URLSearchParams(trimmed).get('token')?.trim();
  return val || null;
}

export function readInitialScanToken(locationHash: string, locationSearch: string): string | null {
  const hashToken =
    extractTokenParam(typeof window !== 'undefined' ? window.location.hash : '') ??
    extractTokenParam(locationHash);
  if (hashToken) return hashToken;

  const queryToken =
    extractTokenParam(typeof window !== 'undefined' ? window.location.search : '') ??
    extractTokenParam(locationSearch);
  if (queryToken) return queryToken;

  try {
    const stored = sessionStorage.getItem(PENDING_QR_TOKEN_KEY)?.trim();
    return stored || null;
  } catch {
    return null;
  }
}
