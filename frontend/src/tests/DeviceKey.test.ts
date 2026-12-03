import { webcrypto } from 'node:crypto';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import * as attendance from '@/api/attendance';
import {
  clearDeviceKey,
  deviceScopeKey,
  getEnrolledDeviceId,
  getOrCreateDeviceKey,
  enrollReplacementKey,
  resolveRotation,
  setEnrolledDeviceId,
  signDeviceChallenge,
} from '@/lib/deviceKey';

function installMemoryIndexedDb(initialRecords: Record<string, unknown> = {}) {
  const backing = new Map<string, unknown>(Object.entries(initialRecords));
  const fire = <T,>(req: { result?: T; onsuccess?: (() => void) | null }, result: T) => {
    queueMicrotask(() => {
      req.result = result;
      req.onsuccess?.();
    });
  };

  const mockIndexedDb = {
    open: () => {
      const openReq: {
        result: unknown;
        onupgradeneeded?: (() => void) | null;
        onsuccess?: (() => void) | null;
        onerror?: (() => void) | null;
      } = {
        result: null,
      };
      const db = {
        objectStoreNames: { contains: () => true },
        createObjectStore: () => ({}),
        close: () => {},
        transaction: () => {
          const tx = {
            oncomplete: null as (() => void) | null,
            objectStore: () => ({
              get: (key: string) => {
                const req: { result?: unknown; onsuccess?: (() => void) | null; onerror?: null } = {};
                fire(req, backing.get(key));
                return req;
              },
              put: (value: { id: string }) => {
                const req: { result?: unknown; onsuccess?: (() => void) | null; onerror?: null } = {};
                backing.set(value.id, value);
                queueMicrotask(() => tx.oncomplete?.());
                fire(req, undefined);
                return req;
              },
              delete: (key: string) => {
                const req: { result?: unknown; onsuccess?: (() => void) | null; onerror?: null } = {};
                backing.delete(key);
                fire(req, undefined);
                return req;
              },
            }),
          };
          return tx;
        },
      };
      openReq.result = db;
      queueMicrotask(() => {
        openReq.onupgradeneeded?.();
        openReq.onsuccess?.();
      });
      return openReq;
    },
  };

  Object.defineProperty(globalThis, 'indexedDB', {
    value: mockIndexedDb,
    configurable: true,
    writable: true,
  });

  if (!window.crypto?.subtle) {
    Object.defineProperty(window, 'crypto', {
      value: webcrypto,
      configurable: true,
      writable: true,
    });
  }

  return backing;
}

describe('deviceKey per-scope IndexedDB isolation', () => {
  beforeEach(() => {
    installMemoryIndexedDb();
  });

  afterEach(() => vi.restoreAllMocks());

  it('isolates device keys across tenant/employee scopes and supports key rotation', async () => {
    const scopeA = deviceScopeKey('comp-a', 'emp-1');
    const scopeB = deviceScopeKey('comp-b', 'emp-2');

    const keyA = await getOrCreateDeviceKey(scopeA);
    await setEnrolledDeviceId('dev-a-1', scopeA);

    const keyB = await getOrCreateDeviceKey(scopeB);
    await setEnrolledDeviceId('dev-b-1', scopeB);

    expect(keyA.publicKeyRawB64Url).not.toBe(keyB.publicKeyRawB64Url);
    expect(await getEnrolledDeviceId(scopeA)).toBe('dev-a-1');
    expect(await getEnrolledDeviceId(scopeB)).toBe('dev-b-1');

    const proof = await signDeviceChallenge(
      { challenge_id: 'ch-1', nonce: 'nonce-123', expires_at: new Date().toISOString() },
      'check_in',
      scopeA,
    );
    expect(proof?.device_id).toBe('dev-a-1');
    expect(proof?.signature).toBeTruthy();

    const enroll = vi.fn(async (raw: string) => ({ id: 'dev-new', public_key_raw: raw, status: 'pending' as const }));
    await expect(enrollReplacementKey(scopeA, async () => { throw new Error('offline'); })).rejects.toThrow('offline');
    expect(await getEnrolledDeviceId(scopeA)).toBe('dev-a-1');
    const pending = await enrollReplacementKey(scopeA, enroll);
    expect(pending.public_key_raw).not.toBe(keyA.publicKeyRawB64Url);
    expect(await enrollReplacementKey(scopeA, enroll)).toEqual(pending);
    expect(await resolveRotation(scopeA, async () => [pending])).toBe('dev-a-1');
    expect(await resolveRotation(scopeA, async () => [{ ...pending, status: 'approved' }])).toBe('dev-new');
    expect((await getOrCreateDeviceKey(scopeA)).publicKeyRawB64Url).toBe(pending.public_key_raw);
    expect(await getEnrolledDeviceId(scopeB)).toBe('dev-b-1');

    await clearDeviceKey(scopeA);
    expect(await getEnrolledDeviceId(scopeA)).toBeNull();
    expect(await getEnrolledDeviceId(scopeB)).toBe('dev-b-1');
  });

  it('signs with the approved key after a failed lookup, rejection, and later approval', async () => {
    const scope = 'company:employee';
    const original = await getOrCreateDeviceKey(scope);
    await setEnrolledDeviceId('original', scope);
    const enroll = async (raw: string) => ({ id: 'replacement', public_key_raw: raw, status: 'pending' });
    const rejected = await enrollReplacementKey(scope, enroll);
    const list = vi.spyOn(attendance, 'getMyAttendanceDevices');
    const challenge = { challenge_id: 'challenge', nonce: 'nonce', expires_at: new Date().toISOString() };
    async function verify(id: string, raw: string) {
      const proof = await signDeviceChallenge(challenge, 'check_in', scope);
      expect(proof?.device_id).toBe(id);
      const key = await window.crypto.subtle.importKey(
        'raw', Uint8Array.from(Buffer.from(raw, 'base64url')), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify'],
      );
      expect(await window.crypto.subtle.verify(
        { name: 'ECDSA', hash: 'SHA-256' }, key, Uint8Array.from(Buffer.from(proof!.signature, 'base64url')),
        new TextEncoder().encode('payroll-att-device:v1:check_in:nonce'),
      )).toBe(true);
    }

    list.mockRejectedValueOnce(new Error('offline'));
    await verify('original', original.publicKeyRawB64Url);
    await resolveRotation(scope, async () => [{ ...rejected, status: 'revoked' }]);
    const replacement = await enrollReplacementKey(scope, enroll);
    expect(replacement.public_key_raw).not.toBe(rejected.public_key_raw);
    const approved = { ...replacement, status: 'approved' } as attendance.EmployeeAttendanceDevice;
    list.mockResolvedValueOnce([approved]);
    await verify(replacement.id, replacement.public_key_raw);
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('falls back to legacy current key record when reading pre-migration enrollment', async () => {
    const pair = await (window.crypto?.subtle ?? webcrypto.subtle).generateKey(
      { name: 'ECDSA', namedCurve: 'P-256' },
      false,
      ['sign', 'verify'],
    );
    const raw = await (window.crypto?.subtle ?? webcrypto.subtle).exportKey('raw', pair.publicKey);
    const rawB64 = Buffer.from(raw).toString('base64url');
    const scopeA = deviceScopeKey('comp-a', 'emp-legacy');

    installMemoryIndexedDb({
      current: {
        id: 'current',
        privateKey: pair.privateKey,
        publicKey: pair.publicKey,
        publicKeyRawB64Url: rawB64,
        enrolledByScope: { [scopeA]: 'legacy-dev-1' },
      },
    });

    expect(await getEnrolledDeviceId(scopeA)).toBe('legacy-dev-1');
    const migrated = await getOrCreateDeviceKey(scopeA);
    expect(migrated.publicKeyRawB64Url).toBe(rawB64);
    expect(migrated.enrolledByScope[scopeA]).toBe('legacy-dev-1');
  });
});
