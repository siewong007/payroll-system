import { getMyAttendanceDevices } from '@/api/attendance';
import type { DeviceChallengePurpose, DeviceChallengeResponse, DeviceProofRequest } from '@/api/attendance';

const DB_NAME = 'payroll_attendance_device_v1';
const STORE_NAME = 'keys';
const LEGACY_RECORD_KEY = 'current';

function recordKeyForScope(scopeKey = 'default'): string {
  return `scope:${scopeKey}`;
}

interface DeviceKeyPair {
  privateKey: CryptoKey;
  publicKey: CryptoKey;
  publicKeyRawB64Url: string;
}

interface StoredDeviceRecord extends DeviceKeyPair {
  id: string;
  replacement?: DeviceKeyPair;
  /** Maps `${companyId}:${employeeId}` (or `'default'`) to the backend device UUID. */
  enrolledByScope: Record<string, string>;
}

function toBase64Url(input: ArrayBuffer | Uint8Array): string {
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input);
  let binary = '';
  for (let i = 0; i < bytes.byteLength; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function isDeviceKeySupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof indexedDB !== 'undefined' &&
    typeof window.crypto?.subtle?.generateKey === 'function'
  );
}

let cachedIndexedDbRef: IDBFactory | null = null;
let cachedDbPromise: Promise<IDBDatabase> | null = null;
const recordCache = new Map<string, StoredDeviceRecord | null>();

function syncIndexedDbCacheEpoch() {
  if (typeof indexedDB === 'undefined') {
    cachedIndexedDbRef = null;
    cachedDbPromise = null;
    recordCache.clear();
    return;
  }
  if (cachedIndexedDbRef !== indexedDB) {
    cachedIndexedDbRef = indexedDB;
    cachedDbPromise = null;
    recordCache.clear();
  }
}

function openKeyDb(): Promise<IDBDatabase> {
  syncIndexedDbCacheEpoch();
  if (cachedDbPromise) return cachedDbPromise;
  const pending = new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME, { keyPath: 'id' });
      }
    };
    req.onsuccess = () => {
      const db = req.result;
      const invalidate = () => {
        if (cachedDbPromise === pending) {
          cachedDbPromise = null;
        }
      };
      db.onclose = invalidate;
      db.onversionchange = () => {
        invalidate();
        db.close();
      };
      resolve(db);
    };
    req.onerror = () => {
      if (cachedDbPromise === pending) {
        cachedDbPromise = null;
      }
      reject(req.error ?? new Error('Failed to open device key store'));
    };
  });
  cachedDbPromise = pending;
  return pending;
}

async function readRecordByKey(key: string): Promise<StoredDeviceRecord | null> {
  if (!isDeviceKeySupported()) return null;
  syncIndexedDbCacheEpoch();
  if (recordCache.has(key)) {
    return recordCache.get(key) ?? null;
  }
  const db = await openKeyDb();
  const record = await new Promise<StoredDeviceRecord | null>((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readonly');
    const req = tx.objectStore(STORE_NAME).get(key);
    req.onsuccess = () => resolve((req.result as StoredDeviceRecord | undefined) ?? null);
    req.onerror = () => reject(req.error ?? new Error('Failed to read device key'));
  });
  recordCache.set(key, record);
  return record;
}

async function readStoredRecord(scopeKey = 'default'): Promise<StoredDeviceRecord | null> {
  const scoped = await readRecordByKey(recordKeyForScope(scopeKey));
  if (scoped) return scoped;
  // Backward compatibility: fall back to the pre-scope `'current'` record if present.
  return readRecordByKey(LEGACY_RECORD_KEY);
}

async function deleteRecordByKey(key: string): Promise<void> {
  if (!isDeviceKeySupported()) return;
  syncIndexedDbCacheEpoch();
  const db = await openKeyDb();
  await new Promise<void>((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readwrite');
    const req = tx.objectStore(STORE_NAME).delete(key);
    req.onsuccess = () => resolve();
    req.onerror = () => reject(req.error ?? new Error('Failed to clear device key'));
  });
  recordCache.set(key, null);
}

// Read and update in one IndexedDB transaction so tabs cannot replace each
// other's staged key. Resolve only after the private key is durably stored.
async function updateRecord(
  id: string,
  update: (current: StoredDeviceRecord | undefined) => StoredDeviceRecord,
): Promise<StoredDeviceRecord> {
  syncIndexedDbCacheEpoch();
  const db = await openKeyDb();
  const saved = await new Promise<StoredDeviceRecord>((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readwrite');
    const store = tx.objectStore(STORE_NAME);
    const read = store.get(id);
    let next: StoredDeviceRecord;
    read.onsuccess = () => {
      try {
        next = update(read.result);
        store.put(next);
      } catch (error) {
        tx.abort();
        reject(error);
      }
    };
    tx.oncomplete = () => resolve(next);
    tx.onabort = () => reject(tx.error ?? new Error('Failed to store device key'));
  });
  recordCache.set(id, saved);
  return saved;
}

async function generateKeyPair(): Promise<DeviceKeyPair> {
  const pair = await window.crypto.subtle.generateKey(
    { name: 'ECDSA', namedCurve: 'P-256' },
    false,
    ['sign', 'verify'],
  );
  const rawPub = await window.crypto.subtle.exportKey('raw', pair.publicKey);
  return { ...pair, publicKeyRawB64Url: toBase64Url(rawPub) };
}

export async function getOrCreateDeviceKey(scopeKey = 'default'): Promise<{
  publicKeyRawB64Url: string;
  privateKey: CryptoKey;
  enrolledByScope: Record<string, string>;
}> {
  if (!isDeviceKeySupported()) {
    throw new Error('WebCrypto or IndexedDB is unavailable in this browser');
  }
  const scopedKey = recordKeyForScope(scopeKey);
  const scoped = await readRecordByKey(scopedKey);
  if (scoped?.privateKey && scoped?.publicKeyRawB64Url) {
    return {
      publicKeyRawB64Url: scoped.publicKeyRawB64Url,
      privateKey: scoped.privateKey,
      enrolledByScope: scoped.enrolledByScope ?? {},
    };
  }
  const legacy = await readRecordByKey(LEGACY_RECORD_KEY);
  const legacyDeviceId = legacy?.enrolledByScope?.[scopeKey];
  if (legacy?.privateKey && legacy?.publicKeyRawB64Url && legacyDeviceId) {
    const migrated: StoredDeviceRecord = {
      id: scopedKey,
      privateKey: legacy.privateKey,
      publicKey: legacy.publicKey,
      publicKeyRawB64Url: legacy.publicKeyRawB64Url,
      enrolledByScope: { [scopeKey]: legacyDeviceId },
    };
    return updateRecord(scopedKey, current => current ?? migrated);
  }
  const key = await generateKeyPair();
  return updateRecord(scopedKey, current => current ?? { ...key, id: scopedKey, enrolledByScope: {} });
}

type RotationDevice = { id: string; status: string; public_key_raw: string };

export async function enrollReplacementKey<T extends RotationDevice>(
  scopeKey: string, enroll: (raw: string) => Promise<T>,
): Promise<T> {
  const key = await getOrCreateDeviceKey(scopeKey);
  const current = await readRecordByKey(recordKeyForScope(scopeKey));
  const candidate = current?.replacement ?? await generateKeyPair();
  const saved = await updateRecord(recordKeyForScope(scopeKey), latest => {
    if (!latest?.enrolledByScope?.[scopeKey] || latest.publicKeyRawB64Url !== key.publicKeyRawB64Url) {
      throw new Error('Device enrollment changed');
    }
    return { ...latest, replacement: latest.replacement ?? candidate };
  });
  return enroll((saved.replacement ?? candidate).publicKeyRawB64Url);
}

export async function resolveRotation(
  scopeKey: string, listDevices: () => Promise<RotationDevice[]>,
): Promise<string | null> {
  const current = await readStoredRecord(scopeKey);
  const candidate = current?.replacement;
  const currentId = current?.enrolledByScope?.[scopeKey] ?? null;
  if (!candidate) return currentId;
  const devices = await listDevices();
  const match = devices.find(d => d.public_key_raw === candidate.publicKeyRawB64Url);
  if (!match || match.status === 'pending') return currentId;
  const saved = await updateRecord(recordKeyForScope(scopeKey), latest => {
    if (!latest) throw new Error('Device enrollment changed');
    if (latest.replacement?.publicKeyRawB64Url !== candidate.publicKeyRawB64Url) return latest;
    if (match.status === 'approved') {
      return { ...candidate, id: latest.id, enrolledByScope: { [scopeKey]: match.id } };
    }
    return { ...latest, replacement: undefined };
  });
  return saved.enrolledByScope[scopeKey] ?? null;
}

export function deviceScopeKey(companyId?: string | null, employeeId?: string | null): string {
  if (companyId && employeeId) return `${companyId}:${employeeId}`;
  return 'default';
}

export async function getEnrolledDeviceId(scopeKey = 'default'): Promise<string | null> {
  try {
    const rec = await readStoredRecord(scopeKey);
    return rec?.enrolledByScope?.[scopeKey] ?? null;
  } catch {
    return null;
  }
}

export async function setEnrolledDeviceId(deviceId: string, scopeKey = 'default', publicKeyRaw?: string): Promise<void> {
  await getOrCreateDeviceKey(scopeKey);
  await updateRecord(recordKeyForScope(scopeKey), current => {
    if (!current || (publicKeyRaw && current.publicKeyRawB64Url !== publicKeyRaw)) {
      throw new Error('Device enrollment changed');
    }
    return { ...current, enrolledByScope: { ...current.enrolledByScope, [scopeKey]: deviceId } };
  });
}

export async function clearEnrolledDeviceId(scopeKey = 'default'): Promise<void> {
  for (const id of [recordKeyForScope(scopeKey), LEGACY_RECORD_KEY]) {
    if (!(await readRecordByKey(id))?.enrolledByScope?.[scopeKey]) continue;
    await updateRecord(id, latest => {
      if (!latest) throw new Error('Device enrollment changed');
      const enrolledByScope = { ...latest.enrolledByScope };
      delete enrolledByScope[scopeKey];
      return { ...latest, enrolledByScope, replacement: undefined };
    }).catch(() => undefined);
  }
}

export async function clearDeviceKey(scopeKey = 'default'): Promise<void> {
  await deleteRecordByKey(recordKeyForScope(scopeKey));
}

export async function signDeviceChallenge(
  challenge: DeviceChallengeResponse,
  purpose: DeviceChallengePurpose,
  scopeKey = 'default',
): Promise<DeviceProofRequest | null> {
  if (!isDeviceKeySupported()) return null;
  // A failed status refresh can still use the existing approved key.
  await resolveRotation(scopeKey, getMyAttendanceDevices).catch(() => undefined);
  const record = await readStoredRecord(scopeKey);
  if (!record?.privateKey) return null;
  const deviceId = record.enrolledByScope?.[scopeKey];
  if (!deviceId) return null;

  const payload = new TextEncoder().encode(`payroll-att-device:v1:${purpose}:${challenge.nonce}`);
  const sig = await window.crypto.subtle.sign(
    { name: 'ECDSA', hash: 'SHA-256' },
    record.privateKey,
    payload,
  );
  return {
    device_id: deviceId,
    challenge_id: challenge.challenge_id,
    signature: toBase64Url(sig),
  };
}

export function detectDefaultDeviceLabel(): string {
  if (typeof navigator === 'undefined') return 'Browser device';
  const ua = navigator.userAgent;
  let os = 'Device';
  if (/iPhone/i.test(ua)) os = 'iPhone';
  else if (/iPad/i.test(ua)) os = 'iPad';
  else if (/Android/i.test(ua)) os = 'Android';
  else if (/Macintosh|Mac OS X/i.test(ua)) os = 'Mac';
  else if (/Windows/i.test(ua)) os = 'Windows';
  else if (/Linux/i.test(ua)) os = 'Linux';

  let browser = 'Browser';
  if (/Edg\//i.test(ua)) browser = 'Edge';
  else if (/Chrome|CriOS/i.test(ua)) browser = 'Chrome';
  else if (/Firefox|FxiOS/i.test(ua)) browser = 'Firefox';
  else if (/Safari/i.test(ua)) browser = 'Safari';

  return `${os} · ${browser}`;
}
