export interface AppVersionInfo {
  version: string;
  revision: string;
  buildId: string;
  builtAt: string;
}

const DISMISSED_UPDATE_BUILD_KEY = 'payroll-dismissed-update-build-id';

export const APP_VERSION_INFO: AppVersionInfo = {
  version: typeof __APP_VERSION__ === 'string' ? __APP_VERSION__ : '0.0.0',
  revision: typeof __APP_REVISION__ === 'string' ? __APP_REVISION__ : 'dev',
  buildId: typeof __APP_BUILD_ID__ === 'string' ? __APP_BUILD_ID__ : '0.0.0+dev',
  builtAt: typeof __APP_BUILT_AT__ === 'string' ? __APP_BUILT_AT__ : '',
};

export function formatShortRevision(revision: string): string {
  const trimmed = revision.trim();
  if (!trimmed || trimmed === 'dev') {
    return 'dev';
  }
  return trimmed.slice(0, 7);
}

export function parseVersionManifest(payload: unknown): AppVersionInfo | null {
  if (typeof payload !== 'object' || payload === null || Array.isArray(payload)) {
    return null;
  }
  const record = payload as Record<string, unknown>;
  const version = typeof record.version === 'string' ? record.version.trim() : '';
  const revision = typeof record.revision === 'string' ? record.revision.trim() : '';
  const buildId = typeof record.buildId === 'string' ? record.buildId.trim() : '';
  const builtAt = typeof record.builtAt === 'string' ? record.builtAt.trim() : '';

  if (!version || !revision || !buildId || !builtAt) {
    return null;
  }
  return { version, revision, buildId, builtAt };
}

export function isNewerRelease(current: AppVersionInfo, remote: AppVersionInfo): boolean {
  return Boolean(remote.buildId && current.buildId && remote.buildId !== current.buildId);
}

export async function fetchLatestVersionManifest(
  signal?: AbortSignal,
): Promise<AppVersionInfo | null> {
  if (typeof fetch !== 'function') {
    return null;
  }
  try {
    const response = await fetch(`/version.json?_=${Date.now()}`, {
      cache: 'no-store',
      credentials: 'same-origin',
      headers: { Accept: 'application/json' },
      signal,
    });
    if (!response.ok) {
      return null;
    }
    const contentType = (response.headers.get('content-type') ?? '').toLowerCase();
    if (!contentType.includes('application/json')) {
      return null;
    }
    const payload: unknown = await response.json();
    return parseVersionManifest(payload);
  } catch {
    return null;
  }
}

export function getDismissedUpdateBuildId(): string | null {
  try {
    return sessionStorage.getItem(DISMISSED_UPDATE_BUILD_KEY);
  } catch {
    return null;
  }
}

export function dismissUpdateBuildId(buildId: string): void {
  try {
    sessionStorage.setItem(DISMISSED_UPDATE_BUILD_KEY, buildId);
  } catch {
    // Ignore storage access errors in restricted/private browsing modes.
  }
}

export function clearDismissedUpdateBuildId(): void {
  try {
    sessionStorage.removeItem(DISMISSED_UPDATE_BUILD_KEY);
  } catch {
    // Ignore storage access errors in restricted/private browsing modes.
  }
}
