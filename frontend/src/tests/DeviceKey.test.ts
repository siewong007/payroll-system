import { webcrypto } from 'node:crypto';
import { beforeEach, describe, expect, it } from 'vitest';

import {
  clearDeviceKey,
  deviceScopeKey,
  getEnrolledDeviceId,
  getOrCreateDeviceKey,
  rotateDeviceKeyForScope,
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
        transaction: () => ({
          objectStore: () => ({
            get: (key: string) => {
              const req: { result?: unknown; onsuccess?: (() => void) | null; onerror?: null } = {};
              fire(req, backing.get(key));
              return req;
            },
            put: (value: { id: string }) => {
              const req: { result?: unknown; onsuccess?: (() => void) | null; onerror?: null } = {};
              backing.set(value.id, value);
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
        }),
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

    const rotatedA = await rotateDeviceKeyForScope(scopeA);
    expect(rotatedA.publicKeyRawB64Url).not.toBe(keyA.publicKeyRawB64Url);
    expect(await getEnrolledDeviceId(scopeB)).toBe('dev-b-1');

    await clearDeviceKey(scopeA);
    expect(await getEnrolledDeviceId(scopeA)).toBeNull();
    expect(await getEnrolledDeviceId(scopeB)).toBe('dev-b-1');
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
