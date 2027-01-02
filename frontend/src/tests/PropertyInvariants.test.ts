import fs from 'node:fs';
import path from 'node:path';
import * as fc from 'fast-check';
import { describe, expect, it } from 'vitest';

import type { AttendanceRecord } from '@/api/attendance';
import { enServerErrors } from '@/i18n/locales/en/serverErrors';
import { msServerErrors } from '@/i18n/locales/ms/serverErrors';
import { zhCNServerErrors } from '@/i18n/locales/zh-CN/serverErrors';
import { zhTWServerErrors } from '@/i18n/locales/zh-TW/serverErrors';
import { SERVER_ERROR_KEYS, SERVER_ERROR_PATTERNS } from '@/i18n/serverErrorMap';
import { deriveTodayState, parsePersonalQrToken, parseScanToken, zonedDateKey } from '@/lib/attendance';
import { csvCell, parseCsvRows, senToPlainRm, toCsv } from '@/lib/csv';
import { formatDate } from '@/lib/format';
import {
  ALL_ROLES,
  canAccessPayrollData,
  canApprovePayroll,
  canPreparePayroll,
  canUseAdminConsole,
  hasOnlyEmployeeRole,
  hidesPrivilegedUsers,
  SINGLE_COMPANY_ROLES,
  toggleRole,
} from '@/lib/roles';
import { parseRmToSen, rmStringToSen, safeRedirectPath } from '@/lib/utils';
import { extractBackupMetadataPreview } from '@/pages/backup/backupPreview';
import { containsCjkCharacters, sanitizePdfFilenameSegment } from '@/wasm/pdfClient';
import type { AppRole } from '@/types';

const NUM_RUNS = Math.max(20, Number(process.env.FAST_CHECK_NUM_RUNS ?? 100) || 100);

function allRoleSubsets(): AppRole[][] {
  const subsets: AppRole[][] = [];
  const total = 1 << ALL_ROLES.length;
  for (let mask = 0; mask < total; mask += 1) {
    const roles: AppRole[] = [];
    for (let i = 0; i < ALL_ROLES.length; i += 1) {
      if ((mask & (1 << i)) !== 0) roles.push(ALL_ROLES[i]);
    }
    subsets.push(roles);
  }
  return subsets;
}

interface SwHelpers {
  isSafeRelativeAssetPath: (value: unknown) => boolean;
  sanitizeNotificationUrl: (rawUrl: unknown) => string;
}

function loadSwHelpers(): SwHelpers {
  const swPath = path.resolve(__dirname, '../../public/sw.js');
  const source = fs.readFileSync(swPath, 'utf8');
  const start = source.indexOf('function hasControlOrBackslash');
  const end = source.indexOf("self.addEventListener('push'");
  if (start === -1 || end === -1 || end <= start) {
    throw new Error('Unable to locate sw.js pure helpers');
  }
  const snippet = source.slice(start, end);
  const factory = new Function(
    'self',
    'DEFAULT_NOTIFICATION_URL',
    `${snippet}\nreturn { isSafeRelativeAssetPath, sanitizeNotificationUrl };`,
  ) as (mockSelf: { location: { origin: string } }, defaultUrl: string) => SwHelpers;
  return factory({ location: { origin: 'https://payroll.example.com' } }, '/portal/profile');
}

describe('Domain 9: Frontend Property Invariants (fast-check)', () => {
  it('1a. CSV toCsv/parseCsvRows round-trips safe alphanumeric rows with embedded delimiters', () => {
    const safeCharArb = fc.constantFrom(
      'a', 'b', 'C', '0', '9', ' ', ',', '"', ';', ':', '/', '(', ')', '.', '&', '_', '-',
    );
    const safeCellArb = fc
      .tuple(
        fc.constantFrom('A', 'Z', '0', '9', 'm', 'K'),
        fc.array(safeCharArb, { minLength: 0, maxLength: 24 }),
        fc.constantFrom('a', 'z', '1', '8'),
      )
      .map(([head, mid, tail]) => `${head}${mid.join('')}${tail}`);

    const tableArb = fc
      .tuple(
        fc.array(safeCellArb, { minLength: 1, maxLength: 5 }),
        fc.array(fc.array(safeCellArb, { minLength: 1, maxLength: 5 }), { minLength: 1, maxLength: 6 }),
      )
      .map(([rawHeaders, rawRows]) => {
        const width = rawHeaders.length;
        const rows = rawRows.map((r) =>
          Array.from({ length: width }, (_, idx) => r[idx % r.length] ?? 'X0'),
        );
        return { headers: rawHeaders, rows };
      });

    fc.assert(
      fc.property(tableArb, ({ headers, rows }) => {
        const csv = toCsv(headers, rows);
        const parsed = parseCsvRows(csv);
        expect(parsed).toEqual([headers, ...rows]);
      }),
      { numRuns: NUM_RUNS },
    );
  });

  it('1b. CSV neutralizes formula injections while preserving numeric carve-out and RM<->sen round-trip', () => {
    const formulaPrefixArb = fc.constantFrom('=', '+', '-', '@', '\t', '\r');
    const nonNumericTailArb = fc.string({ minLength: 1, maxLength: 20 }).filter((s) => {
      const candidate = s.trim();
      return candidate === '' || !Number.isFinite(Number(candidate));
    });

    fc.assert(
      fc.property(formulaPrefixArb, nonNumericTailArb, (prefix, tail) => {
        const raw = `${prefix}${tail}`;
        const cell = csvCell(raw);
        const unquoted = cell.startsWith('"') && cell.endsWith('"')
          ? cell.slice(1, -1).replace(/""/g, '"')
          : cell;
        expect(unquoted.startsWith("'")).toBe(true);
      }),
      { numRuns: NUM_RUNS },
    );

    fc.assert(
      fc.property(fc.integer({ min: -100_000_000, max: 100_000_000 }), (sen) => {
        const plain = senToPlainRm(sen);
        expect(csvCell(plain)).toBe(plain);
        expect(parseRmToSen(plain, { allowNegative: true })).toBe(sen);
        if (sen >= 0) {
          expect(rmStringToSen(plain)).toBe(sen);
        }
      }),
      { numRuns: NUM_RUNS },
    );
  });

  it('2. formatDate and zonedDateKey never throw across valid dates (1970..2099)', () => {
    const validTsArb = fc.integer({
      min: Date.UTC(1970, 0, 1),
      max: Date.UTC(2099, 11, 31),
    });
    const tzArb = fc.constantFrom(undefined, 'UTC', 'Asia/Kuala_Lumpur');

    fc.assert(
      fc.property(validTsArb, tzArb, (ts, tz) => {
        const iso = new Date(ts).toISOString();
        const formatted = formatDate(iso);
        expect(typeof formatted).toBe('string');
        expect(formatted.length).toBeGreaterThan(0);

        const key = zonedDateKey(iso, tz);
        expect(key).toMatch(/^\d{4}-\d{2}-\d{2}$/);
      }),
      { numRuns: NUM_RUNS },
    );
  });

  it('3. safeRedirectPath rejects external/protocol-relative/backslash/control/login URLs and accepts clean relative paths', () => {
    fc.assert(
      fc.property(fc.string({ minLength: 0, maxLength: 80 }), (raw) => {
        const res = safeRedirectPath(raw);
        if (res !== null) {
          expect(res.startsWith('/')).toBe(true);
          expect(res.startsWith('//')).toBe(false);
          expect(res.startsWith('/\\')).toBe(false);
          expect(res === '/login' || res.startsWith('/login?') || res.startsWith('/login#')).toBe(false);
          for (let i = 0; i < res.length; i += 1) {
            const code = res.charCodeAt(i);
            expect(code >= 0x20 && code !== 0x7f).toBe(true);
          }
        }
      }),
      { numRuns: NUM_RUNS },
    );

    const safeSegmentArb = fc.stringMatching(/^[A-Za-z0-9_-]{1,16}$/);
    fc.assert(
      fc.property(safeSegmentArb, safeSegmentArb, (seg1, seg2) => {
        const clean = seg1 === 'login' ? `/portal/${seg2}` : `/${seg1}/${seg2}?tab=1`;
        expect(safeRedirectPath(clean)).toBe(clean);
      }),
      { numRuns: NUM_RUNS },
    );

    expect(safeRedirectPath('//evil.com')).toBeNull();
    expect(safeRedirectPath('/\\evil.com')).toBeNull();
    expect(safeRedirectPath('https://evil.com/steal')).toBeNull();
    expect(safeRedirectPath('javascript:alert(1)')).toBeNull();
  });

  it('4. deriveTodayState is total and absent beats check_out_at; QR parsers never throw', () => {
    const statusArb = fc.constantFrom('present', 'late', 'half_day', 'absent', 'on_leave');
    const optIsoArb = fc.option(
      fc.integer({ min: Date.UTC(2024, 0, 1), max: Date.UTC(2028, 0, 1) }).map((t) =>
        new Date(t).toISOString(),
      ),
      { nil: null },
    );

    fc.assert(
      fc.property(
        fc.option(fc.tuple(statusArb, optIsoArb, optIsoArb), { nil: null }),
        (tuple) => {
          if (!tuple) {
            expect(deriveTodayState(null)).toBe('not-checked-in');
            return;
          }
          const [status, checkIn, checkOut] = tuple;
          const record = {
            status,
            check_in_at: checkIn ?? '2026-01-01T00:00:00Z',
            check_out_at: checkOut,
          } as unknown as AttendanceRecord;
          const state = deriveTodayState(record);
          if (status === 'absent') {
            expect(state).toBe('absent');
          } else if (checkOut) {
            expect(state).toBe('checked-out');
          } else {
            expect(state).toBe('checked-in');
          }
        },
      ),
      { numRuns: NUM_RUNS },
    );

    fc.assert(
      fc.property(fc.string({ minLength: 0, maxLength: 160 }), (decoded) => {
        const personal = parsePersonalQrToken(decoded);
        if (personal !== null) {
          expect(personal).toMatch(/^[0-9a-f]{16,}$/i);
        }
        const scan = parseScanToken(decoded);
        expect('token' in scan || 'error' in scan).toBe(true);
      }),
      { numRuns: NUM_RUNS },
    );
  });

  it('5. RBAC predicates hold across all 256 subsets of ALL_ROLES', () => {
    const subsets = allRoleSubsets();
    expect(subsets).toHaveLength(256);

    for (const roles of subsets) {
      const onlyEmployee = roles.length === 1 && roles[0] === 'employee';
      expect(hasOnlyEmployeeRole(roles)).toBe(onlyEmployee);
      expect(canUseAdminConsole(roles)).toBe(roles.length > 0 && !onlyEmployee);

      const expectedPayrollData =
        roles.includes('super_admin') ||
        roles.includes('payroll_admin') ||
        roles.includes('finance');
      expect(canAccessPayrollData(roles)).toBe(expectedPayrollData);
      expect(canPreparePayroll(roles)).toBe(
        roles.includes('super_admin') || roles.includes('payroll_admin'),
      );
      expect(canApprovePayroll(roles)).toBe(
        roles.includes('super_admin') || roles.includes('finance'),
      );
      expect(hidesPrivilegedUsers(roles)).toBe(
        !roles.includes('super_admin') && !roles.includes('admin'),
      );

      const isValidSelection =
        roles.length > 0 &&
        (!roles.some((r) => SINGLE_COMPANY_ROLES.includes(r)) || roles.length === 1);
      if (isValidSelection) {
        for (const candidate of ALL_ROLES) {
          const toggled = toggleRole(roles, candidate);
          expect(toggled.length).toBeGreaterThanOrEqual(1);
          if (toggled.some((r) => SINGLE_COMPANY_ROLES.includes(r))) {
            expect(toggled).toHaveLength(1);
          }
        }
      }
    }
  });

  it('6. Server error catalog is 100% mapped across all 4 locales without unresolved placeholders', () => {
    const catalogs = [
      { locale: 'en', map: enServerErrors.serverErrors },
      { locale: 'ms', map: msServerErrors.serverErrors },
      { locale: 'zh-CN', map: zhCNServerErrors.serverErrors },
      { locale: 'zh-TW', map: zhTWServerErrors.serverErrors },
    ] as const;

    const allKeys = new Set<string>([
      ...Object.values(SERVER_ERROR_KEYS),
      ...SERVER_ERROR_PATTERNS.map((p) => p.key),
    ]);

    for (const fullKey of allKeys) {
      expect(fullKey.startsWith('serverErrors.')).toBe(true);
      const shortKey = fullKey.slice('serverErrors.'.length);
      for (const { locale, map } of catalogs) {
        const value = (map as Record<string, string>)[shortKey];
        expect(value, `Missing ${locale} serverErrors.${shortKey}`).toBeTypeOf('string');
        expect(value.trim().length, `Empty ${locale} serverErrors.${shortKey}`).toBeGreaterThan(0);
      }
    }

    for (const pattern of SERVER_ERROR_PATTERNS) {
      const shortKey = pattern.key.slice('serverErrors.'.length);
      for (const { locale, map } of catalogs) {
        let rendered = (map as Record<string, string>)[shortKey];
        for (const arg of pattern.args) {
          rendered = rendered.replaceAll(`{{${arg}}}`, `VAL_${arg}`);
        }
        expect(rendered, `Unresolved placeholder in ${locale} ${shortKey}`).not.toMatch(/\{\{[^}]+\}\}/);
      }
    }
  });

  it('7. PDF filename sanitizer, CJK detector, and backup metadata preview are total on arbitrary strings', () => {
    fc.assert(
      fc.property(fc.string({ minLength: 0, maxLength: 120 }), (input) => {
        const clean = sanitizePdfFilenameSegment(input);
        expect(clean).toMatch(/^[A-Za-z0-9_-]*$/);

        const cjk = containsCjkCharacters(input);
        expect(typeof cjk).toBe('boolean');
      }),
      { numRuns: NUM_RUNS },
    );

    expect(containsCjkCharacters('Employee Pay Slip RM 3,000.00')).toBe(false);
    expect(containsCjkCharacters('陈大文 Payslip')).toBe(true);

    fc.assert(
      fc.property(fc.string({ minLength: 0, maxLength: 300 }), (headText) => {
        const preview = extractBackupMetadataPreview(headText);
        if (preview !== undefined) {
          expect(typeof preview).toBe('object');
          expect(preview).not.toBeNull();
          expect(Array.isArray(preview)).toBe(false);
        }
      }),
      { numRuns: NUM_RUNS },
    );
  });

  it('8. Service Worker URL and asset path sanitizers enforce same-origin and traversal invariants', () => {
    const sw = loadSwHelpers();

    fc.assert(
      fc.property(fc.string({ minLength: 0, maxLength: 120 }), (raw) => {
        if (sw.isSafeRelativeAssetPath(raw)) {
          expect(raw.startsWith('/icons/')).toBe(true);
          expect(raw.includes('..')).toBe(false);
          expect(raw.includes('\\')).toBe(false);
          for (let i = 0; i < raw.length; i += 1) {
            const c = raw.charCodeAt(i);
            expect(c > 0x1f && c !== 0x7f).toBe(true);
          }
        }

        const safeUrl = sw.sanitizeNotificationUrl(raw);
        expect(safeUrl.startsWith('/')).toBe(true);
        expect(safeUrl.startsWith('//')).toBe(false);
        expect(safeUrl.includes('\\')).toBe(false);
        for (let i = 0; i < safeUrl.length; i += 1) {
          const c = safeUrl.charCodeAt(i);
          expect(c > 0x1f && c !== 0x7f).toBe(true);
        }
      }),
      { numRuns: NUM_RUNS },
    );

    expect(sw.sanitizeNotificationUrl('https://evil.example.com/phish')).toBe('/portal/profile');
    expect(sw.sanitizeNotificationUrl('//evil.example.com/phish')).toBe('/portal/profile');
    expect(sw.sanitizeNotificationUrl('/portal/leave?id=12#top')).toBe('/portal/leave?id=12#top');
    expect(sw.isSafeRelativeAssetPath('/icons/icon-192.png')).toBe(true);
    expect(sw.isSafeRelativeAssetPath('/icons/../manifest.json')).toBe(false);
  });
});
