import { createHmac } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

export const SEED_PASSWORD = 'SeedPass!2026';

export interface SeedAccount {
  readonly email: string;
  readonly totpSecret?: string;
}

export const ACCOUNTS = {
  superAdmin: {
    email: 'superadmin@payrollmy.test',
    totpSecret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
  },
  admin: { email: 'admin@aureliatech.test' },
  payrollAdmin: { email: 'payroll@aureliatech.test' },
  hrManager: { email: 'hr@aureliatech.test' },
  finance: { email: 'finance@aureliatech.test' },
  exec: { email: 'exec@aureliatech.test' },
  manager: { email: 'manager@aureliatech.test' },
  employee: { email: 'employee@aureliatech.test' },
  forceChange: { email: 'newbie@aureliatech.test' },
  hotelAdmin: { email: 'admin@saliminn-demo.test' },
  hotelManager: { email: 'manager@saliminn-demo.test' },
} as const satisfies Record<string, SeedAccount>;

export const KIOSK_SECRETS = {
  klActive: 'ksk-live-dev-seed-001',
  klRevoked: 'ksk-rev-dev-seed-002',
  hotelActive: 'ksk-hotel-dev-seed-003',
} as const;

export const KLCC_COORDS = {
  latitude: 3.1578,
  longitude: 101.7119,
} as const;

/**
 * Valid 1x1 transparent PNG (67 bytes) so `/api/uploads` magic-byte checks pass.
 */
export const VALID_PNG_BUFFER = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

const BASE32_ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';

function decodeBase32(input: string): Buffer {
  const cleaned = input.toUpperCase().replace(/=+$/g, '').replace(/\s+/g, '');
  let bits = 0;
  let value = 0;
  const bytes: number[] = [];

  for (const ch of cleaned) {
    const idx = BASE32_ALPHABET.indexOf(ch);
    if (idx === -1) {
      throw new Error(`Invalid base32 character: ${ch}`);
    }
    value = (value << 5) | idx;
    bits += 5;
    if (bits >= 8) {
      bytes.push((value >>> (bits - 8)) & 0xff);
      bits -= 8;
    }
  }
  return Buffer.from(bytes);
}

/**
 * Generate a 6-digit RFC 6238 TOTP code for a specific 30-second step.
 */
export function generateTotpForStep(base32Secret: string, step: number): string {
  const key = decodeBase32(base32Secret);
  const counterBuf = Buffer.alloc(8);
  counterBuf.writeBigUInt64BE(BigInt(step));

  const digest = createHmac('sha1', key).update(counterBuf).digest();
  const offset = digest[digest.length - 1] & 0x0f;
  const binary =
    ((digest[offset] & 0x7f) << 24) |
    ((digest[offset + 1] & 0xff) << 16) |
    ((digest[offset + 2] & 0xff) << 8) |
    (digest[offset + 3] & 0xff);

  return String(binary % 1_000_000).padStart(6, '0');
}

/**
 * Generate a 6-digit RFC 6238 TOTP code using HMAC-SHA1 (30-second step).
 */
export function generateTotp(base32Secret: string, timestampMs = Date.now()): string {
  return generateTotpForStep(base32Secret, Math.floor(timestampMs / 1000 / 30));
}

const lastUsedSteps = new Map<string, number>();

function getTotpStateFilePath(): string {
  return (
    process.env.E2E_TOTP_STATE_FILE ||
    join(tmpdir(), `payroll-e2e-totp-${process.ppid}.json`)
  );
}

function readPersistedLastStep(secretKey: string): number | undefined {
  try {
    const raw = readFileSync(getTotpStateFilePath(), 'utf8');
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const val = parsed[secretKey];
    return typeof val === 'number' && Number.isFinite(val) ? val : undefined;
  } catch {
    return undefined;
  }
}

function writePersistedLastStep(secretKey: string, step: number): void {
  const filePath = getTotpStateFilePath();
  let current: Record<string, number> = {};
  try {
    const raw = readFileSync(filePath, 'utf8');
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    for (const [k, v] of Object.entries(parsed)) {
      if (typeof v === 'number' && Number.isFinite(v)) {
        current[k] = v;
      }
    }
  } catch {
    current = {};
  }
  current[secretKey] = step;
  mkdirSync(dirname(filePath), { recursive: true });
  writeFileSync(filePath, JSON.stringify(current), 'utf8');
}

/**
 * Generate a strictly monotonically increasing TOTP code within the backend's
 * accepted `[-1, 0, +1]` step window so multiple logins never hit replay rejection.
 */
export async function generateStableTotp(base32Secret: string): Promise<string> {
  const secretKey = base32Secret.toUpperCase().replace(/=+$/g, '').replace(/\s+/g, '');
  const nowMs = Date.now();
  const nowStep = Math.floor(nowMs / 30_000);
  const remMs = 30_000 - (nowMs % 30_000);

  const memLast = lastUsedSteps.get(secretKey);
  const diskLast = readPersistedLastStep(secretKey);
  const lastUsed =
    memLast !== undefined && diskLast !== undefined
      ? Math.max(memLast, diskLast)
      : (memLast ?? diskLast);

  const minValidStep = remMs >= 5_000 ? nowStep - 1 : nowStep;
  let candidateStep = Math.max(minValidStep, (lastUsed ?? Number.NEGATIVE_INFINITY) + 1);

  if (candidateStep > nowStep + 1) {
    const targetReadyAtMs = (candidateStep - 1) * 30_000 + 250;
    const waitMs = Math.max(250, targetReadyAtMs - Date.now());
    await new Promise((resolve) => setTimeout(resolve, waitMs));
    const afterStep = Math.floor(Date.now() / 30_000);
    candidateStep = Math.max(candidateStep, afterStep);
  }

  lastUsedSteps.set(secretKey, candidateStep);
  writePersistedLastStep(secretKey, candidateStep);
  return generateTotpForStep(secretKey, candidateStep);
}

let ipSequence = 10;

/**
 * Return a unique test IP per browser context so `tower_governor` buckets
 * remain isolated across tests. Pass `officeNetwork = true` for Aurelia Tech's
 * seeded `203.0.113.0/24` approved office network range.
 */
export function nextClientIp(officeNetwork = false): string {
  const seq = ipSequence++;
  if (officeNetwork) {
    const host = 10 + (seq % 230);
    return `203.0.113.${host}`;
  }
  const hi = Math.floor(seq / 250) % 250;
  const lo = (seq % 250) + 1;
  return `198.18.${hi}.${lo}`;
}
