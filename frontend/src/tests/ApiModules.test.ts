import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const apiMocks = vi.hoisted(() => ({
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  delete: vi.fn(),
}));

vi.mock('@/api/client', () => ({ default: apiMocks }));

import {
  approvePayroll,
  deletePayrollRun,
  downloadRunPayslips,
  getPayrollEntries,
  getPayrollRun,
  getPayrollRunAuditLogs,
  getPayslipBreakdown,
  lockPayroll,
  previewPayroll,
  processPayroll,
  returnPayrollForChanges,
  submitPayrollForApproval,
  updatePayrollItemPcb,
} from '@/api/payroll';
import {
  downloadEaForm,
  downloadStatutoryExport,
  getClaimsReport,
  getPayrollByDepartment,
  getPayrollSummary,
  getStatutoryReport,
} from '@/api/reports';
import { getEmployee, getEmployees, updateEmployee } from '@/api/employees';
import { createCodeItem, deleteCodeItem, getCodeGroups, getCodeItems, updateCodeItem } from '@/api/codeSetup';
import { createPayComponent, deletePayComponent, getPayComponents, updatePayComponent } from '@/api/payComponents';
import { itemsByGroup, localizeCodeLabel } from '@/hooks/useCodeItems';
import { PAYROLL_SENSITIVE_EMPLOYEE_FIELDS, stripPayrollFields } from '@/lib/employeeFields';
import type { UpdateEmployeeRequest } from '@/types';
import { createKioskCredential, fetchKioskQr, revokeKioskCredential } from '@/api/kiosk';

/** Captures the synthetic <a download> the browser-download helpers create. */
function captureDownload() {
  const realCreateElement = document.createElement.bind(document);
  const anchor = realCreateElement('a');
  const click = vi.fn();
  anchor.click = click;
  vi.spyOn(document, 'createElement').mockImplementation((tag: string) =>
    tag === 'a' ? anchor : realCreateElement(tag as 'div'),
  );
  return { anchor, click };
}

beforeEach(() => {
  apiMocks.get.mockReset().mockResolvedValue({ data: {}, headers: {} });
  apiMocks.post.mockReset().mockResolvedValue({ data: {} });
  apiMocks.put.mockReset().mockResolvedValue({ data: {} });
  apiMocks.delete.mockReset().mockResolvedValue({ data: {} });
  vi.restoreAllMocks();

  globalThis.URL.createObjectURL = vi.fn(() => 'blob:mock-url');
  globalThis.URL.revokeObjectURL = vi.fn();
});

describe('payroll API', () => {
  it('unwraps the response body rather than returning the axios envelope', async () => {
    apiMocks.get.mockResolvedValue({ data: { id: 'run-1', total_net: '12345.67' } });

    await expect(getPayrollRun('run-1')).resolves.toEqual({ id: 'run-1', total_net: '12345.67' });
    expect(apiMocks.get).toHaveBeenCalledWith('/payroll/runs/run-1');
  });

  it('forwards entry filters as query params', async () => {
    apiMocks.get.mockResolvedValue({ data: [] });

    await getPayrollEntries({ period_year: 2026, period_month: 7, include_processed: false });

    expect(apiMocks.get).toHaveBeenCalledWith('/payroll/entries', {
      params: { period_year: 2026, period_month: 7, include_processed: false },
    });
  });

  it('omits the params object entirely when no filters are supplied', async () => {
    apiMocks.get.mockResolvedValue({ data: [] });

    await getPayrollEntries();

    expect(apiMocks.get).toHaveBeenCalledWith('/payroll/entries', { params: undefined });
  });

  it('posts a process request to the run endpoint', async () => {
    apiMocks.post.mockResolvedValue({ data: { id: 'run-9' } });

    await processPayroll({
      payroll_group_id: 'group-1',
      period_year: 2026,
      period_month: 7,
    } as Parameters<typeof processPayroll>[0]);

    expect(apiMocks.post).toHaveBeenCalledWith('/payroll/run', {
      payroll_group_id: 'group-1',
      period_year: 2026,
      period_month: 7,
    });
  });

  it('previews against its own endpoint so no run is created', async () => {
    apiMocks.post.mockResolvedValue({ data: { can_process: true } });

    const request = {
      payroll_group_id: 'group-1',
      period_year: 2026,
      period_month: 7,
    } as Parameters<typeof previewPayroll>[0];

    await expect(previewPayroll(request)).resolves.toEqual({ can_process: true });

    // The preview must never reach /payroll/run — that endpoint commits.
    expect(apiMocks.post).toHaveBeenCalledWith('/payroll/preview', request);
    expect(apiMocks.post).not.toHaveBeenCalledWith('/payroll/run', expect.anything());
  });

  it('fetches a payslip breakdown scoped to both the run and the employee', async () => {
    apiMocks.get.mockResolvedValue({ data: { lines: [] } });

    await getPayslipBreakdown('run-1', 'emp-7');

    expect(apiMocks.get).toHaveBeenCalledWith('/payroll/runs/run-1/items/emp-7/breakdown');
  });

  it('drives each lifecycle transition through its own endpoint', async () => {
    await submitPayrollForApproval('run-1');
    expect(apiMocks.put).toHaveBeenLastCalledWith('/payroll/runs/run-1/submit-approval');

    await approvePayroll('run-1');
    expect(apiMocks.put).toHaveBeenLastCalledWith('/payroll/runs/run-1/approve');

    await lockPayroll('run-1');
    expect(apiMocks.put).toHaveBeenLastCalledWith('/payroll/runs/run-1/lock');

    await deletePayrollRun('run-1');
    expect(apiMocks.delete).toHaveBeenLastCalledWith('/payroll/runs/run-1');
  });

  it('carries the reviewer reason when returning a run for changes', async () => {
    await returnPayrollForChanges('run-1', 'Overtime hours look wrong');

    expect(apiMocks.put).toHaveBeenCalledWith('/payroll/runs/run-1/return', {
      reason: 'Overtime hours look wrong',
    });
  });

  it('still sends a body when the return reason is omitted', async () => {
    await returnPayrollForChanges('run-1');

    expect(apiMocks.put).toHaveBeenCalledWith('/payroll/runs/run-1/return', { reason: undefined });
  });

  it('scopes a manual PCB override to one employee within one run', async () => {
    // PCB is entered manually until the calculator passes LHDN conformance, so
    // the override must never be addressable at run level alone.
    await updatePayrollItemPcb('run-1', 'emp-7', { pcb_amount: 25000 } as Parameters<
      typeof updatePayrollItemPcb
    >[2]);

    expect(apiMocks.put).toHaveBeenCalledWith('/payroll/runs/run-1/items/emp-7/pcb', {
      pcb_amount: 25000,
    });
  });

  it('reads a run audit trail from the run-scoped endpoint', async () => {
    apiMocks.get.mockResolvedValue({ data: [{ id: 'log-1' }] });

    await expect(getPayrollRunAuditLogs('run-1')).resolves.toEqual([{ id: 'log-1' }]);
    expect(apiMocks.get).toHaveBeenCalledWith('/payroll/runs/run-1/audit-logs');
  });

  it('requests payslips as a blob and names the download after the run', async () => {
    vi.useFakeTimers();
    try {
      const { anchor, click } = captureDownload();
      apiMocks.get.mockResolvedValue({ data: new Blob(['pdf']), headers: {} });

      await downloadRunPayslips('run-42');

      expect(apiMocks.get).toHaveBeenCalledWith('/payroll/runs/run-42/payslips/pdf', {
        responseType: 'blob',
      });
      expect(anchor.download).toBe('payslips_run-42.pdf');
      expect(click).toHaveBeenCalledOnce();
      vi.advanceTimersByTime(10_000);
      expect(globalThis.URL.revokeObjectURL).toHaveBeenCalledWith('blob:mock-url');
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('reports API', () => {
  it('sends period selectors as typed query params', async () => {
    apiMocks.get.mockResolvedValue({ data: [] });

    await getPayrollSummary(2026);
    expect(apiMocks.get).toHaveBeenLastCalledWith('/reports/payroll-summary', {
      params: { year: 2026 },
    });

    await getPayrollByDepartment(2026, 7);
    expect(apiMocks.get).toHaveBeenLastCalledWith('/reports/payroll-department', {
      params: { year: 2026, month: 7 },
    });

    await getStatutoryReport(2026, 7);
    expect(apiMocks.get).toHaveBeenLastCalledWith('/reports/statutory', {
      params: { year: 2026, month: 7 },
    });
  });

  it('maps camelCase arguments onto the snake_case contract', async () => {
    apiMocks.get.mockResolvedValue({ data: [] });

    await getClaimsReport('2026-01-01', '2026-06-30');

    expect(apiMocks.get).toHaveBeenCalledWith('/reports/claims', {
      params: { start_date: '2026-01-01', end_date: '2026-06-30' },
    });
  });

  it('honours the server-supplied filename for a statutory export', async () => {
    const { anchor } = captureDownload();
    apiMocks.get.mockResolvedValue({
      data: new Blob(['csv']),
      headers: { 'content-disposition': 'attachment; filename="EPF_202607.csv"' },
    });

    await downloadStatutoryExport('epf', 2026, 7);

    expect(apiMocks.get).toHaveBeenCalledWith('/reports/statutory/epf-export', {
      params: { year: 2026, month: 7 },
      responseType: 'blob',
    });
    expect(anchor.download).toBe('EPF_202607.csv');
  });

  it('falls back to a derived filename when the header is absent', async () => {
    const { anchor } = captureDownload();
    apiMocks.get.mockResolvedValue({ data: new Blob(['csv']), headers: {} });

    await downloadStatutoryExport('socso', 2026, 3);

    expect(anchor.download).toBe('socso_export_2026_3.csv');
  });

  it('parses an unquoted filename', async () => {
    const { anchor } = captureDownload();
    apiMocks.get.mockResolvedValue({
      data: new Blob(['csv']),
      headers: { 'content-disposition': 'attachment; filename=EIS_202607.csv' },
    });

    await downloadStatutoryExport('eis', 2026, 7);

    expect(anchor.download).toBe('EIS_202607.csv');
  });

  it('downloads an EA form scoped to one employee and tax year', async () => {
    const { anchor } = captureDownload();
    apiMocks.get.mockResolvedValue({ data: new Blob(['pdf']), headers: {} });

    await downloadEaForm(2026, 'emp-3');

    expect(apiMocks.get).toHaveBeenCalledWith('/reports/ea-form', {
      params: { year: 2026, employee_id: 'emp-3' },
      responseType: 'blob',
    });
    expect(anchor.download).toBe('EA_Form_2026.pdf');
  });
});

describe('employees API', () => {
  it('passes list filters and pagination through', async () => {
    apiMocks.get.mockResolvedValue({ data: { data: [], total: 0, page: 1, per_page: 20 } });

    await getEmployees({ search: 'siti', department: 'Finance', is_active: true, page: 2, per_page: 20 });

    expect(apiMocks.get).toHaveBeenCalledWith('/employees', {
      params: { search: 'siti', department: 'Finance', is_active: true, page: 2, per_page: 20 },
    });
  });

  it('preserves is_active=false rather than dropping a falsy filter', async () => {
    apiMocks.get.mockResolvedValue({ data: { data: [], total: 0, page: 1, per_page: 20 } });

    await getEmployees({ is_active: false });

    expect(apiMocks.get).toHaveBeenCalledWith('/employees', { params: { is_active: false } });
  });

  it('reads and partially updates a single employee', async () => {
    apiMocks.get.mockResolvedValue({ data: { id: 'emp-1' } });
    await expect(getEmployee('emp-1')).resolves.toEqual({ id: 'emp-1' });

    await updateEmployee('emp-1', { department: 'Engineering' });
    expect(apiMocks.put).toHaveBeenCalledWith('/employees/emp-1', { department: 'Engineering' });
  });

  it('sends the explicit resignation clear rather than an absent date', async () => {
    apiMocks.put.mockResolvedValue({ data: { id: 'emp-1' } });

    // Omitting date_resigned means "keep existing" on the backend, so an
    // un-termination has to travel as its own flag or it is silently a no-op.
    await updateEmployee('emp-1', { clear_date_resigned: true });

    expect(apiMocks.put).toHaveBeenCalledWith('/employees/emp-1', { clear_date_resigned: true });
  });

  it('sends a recorded resignation date and reason', async () => {
    apiMocks.put.mockResolvedValue({ data: { id: 'emp-1' } });

    await updateEmployee('emp-1', { date_resigned: '2026-05-15', resignation_reason: 'New role' });

    expect(apiMocks.put).toHaveBeenCalledWith('/employees/emp-1', {
      date_resigned: '2026-05-15',
      resignation_reason: 'New role',
    });
  });
});

describe('kiosk API', () => {
  it('authenticates the public QR fetch with the kiosk secret, not the user JWT', async () => {
    apiMocks.post.mockResolvedValue({ data: { token: 'qr-token', ttl_seconds: 300 } });

    const result = await fetchKioskQr('kiosk-secret');

    // An explicit Authorization header makes the client interceptor leave the
    // user's Bearer token off this request entirely.
    expect(apiMocks.post).toHaveBeenCalledWith('/attendance/kiosk/qr', null, {
      headers: { Authorization: 'Kiosk kiosk-secret' },
    });
    expect(result.ttl_seconds).toBe(300);
  });

  it('creates and revokes kiosk credentials', async () => {
    apiMocks.post.mockResolvedValue({ data: { secret: 'one-time-secret' } });

    await expect(
      createKioskCredential('Lobby tablet', { actor_password: 'pw' }),
    ).resolves.toEqual({
      secret: 'one-time-secret',
    });
    expect(apiMocks.post).toHaveBeenCalledWith('/attendance/kiosks', {
      label: 'Lobby tablet',
      actor_password: 'pw',
    });

    await expect(revokeKioskCredential('cred-1', { actor_password: 'pw' })).resolves.toBeUndefined();
    expect(apiMocks.delete).toHaveBeenCalledWith('/attendance/kiosks/cred-1', {
      data: { actor_password: 'pw' },
    });
  });
});

describe('payroll-sensitive employee fields', () => {
  /**
   * The literal expectation is the point: the backend rejects the WHOLE request
   * when any of these arrive without `view_payroll`, so a field added there and
   * forgotten here has to fail in CI rather than as a 403 an hr_manager cannot
   * interpret. Keep in step with `update_request_touches_payroll_fields` in
   * `backend/src/handlers/employee.rs`.
   */
  it('covers every field the API classifies as payroll-sensitive', () => {
    expect([...PAYROLL_SENSITIVE_EMPLOYEE_FIELDS].sort()).toEqual([
      'bank_account_number',
      'bank_account_type',
      'bank_name',
      'basic_salary',
      'bik_monthly_sen',
      'clear_bank_account_number',
      'clear_bank_name',
      'clear_epf_category',
      'daily_rate',
      'eis_number',
      'eis_prior_contributor',
      'epf_category',
      'epf_number',
      'hourly_rate',
      'hrdf_contribution',
      'is_disabled',
      'is_muslim',
      'is_tax_resident',
      'lindung_24h_opted_out',
      'num_children_18_plus_edu',
      'num_disabled_children',
      'payroll_group_id',
      'ptptn_monthly_amount',
      'salary_group',
      'socso_number',
      'socso_prior_contributor',
      'spouse_disabled',
      'tabung_haji_amount',
      'tax_identification_number',
      'vola_monthly_sen',
      'working_spouse',
      'zakat_eligible',
      'zakat_monthly_amount',
    ]);
  });

  it('strips the banking pair that used to 403 every hr_manager edit', () => {
    const form: UpdateEmployeeRequest = {
      full_name: 'Siti Nurhaliza',
      bank_name: 'Maybank',
      bank_account_number: '1234567890',
      basic_salary: 500000,
      epf_number: 'A1234',
    };

    const safe = stripPayrollFields(form);

    expect(safe).not.toHaveProperty('bank_name');
    expect(safe).not.toHaveProperty('bank_account_number');
    expect(safe).not.toHaveProperty('basic_salary');
    expect(safe).not.toHaveProperty('epf_number');
    expect(safe.full_name).toBe('Siti Nurhaliza');
  });

  /** Clearing banking wipes where salary lands, so an HR-only save must never
   *  carry the clear flags either — the server rejects them without
   *  `view_payroll`, and omitting them keeps the stored account intact. */
  it('strips the banking clear flags', () => {
    const safe = stripPayrollFields<UpdateEmployeeRequest>({
      full_name: 'Tan Mei Ling',
      clear_bank_name: true,
      clear_bank_account_number: true,
    });

    expect(safe).not.toHaveProperty('clear_bank_name');
    expect(safe).not.toHaveProperty('clear_bank_account_number');
    expect(safe.full_name).toBe('Tan Mei Ling');
  });

  it('keeps the non-payroll fields an HR edit depends on', () => {
    const form: UpdateEmployeeRequest = {
      full_name: 'Ahmad bin Ali',
      phone: '0123456789',
      department: 'Operations',
      date_resigned: '2026-06-30',
      resignation_reason: 'New role',
      clear_date_resigned: true,
      is_active: false,
    };

    expect(stripPayrollFields(form)).toEqual(form);
  });

  /** Deleted, not set to `undefined`: an explicit `null` on the wire still
   *  reads as `is_some()` server-side and trips the same 403. */
  it('emits no payroll key at all once serialized', () => {
    const payload = JSON.stringify(stripPayrollFields({
      full_name: 'Lim Wei',
      bank_name: 'CIMB Bank',
      zakat_monthly_amount: 0,
      payroll_group_id: 'group-1',
    }));

    for (const field of PAYROLL_SENSITIVE_EMPLOYEE_FIELDS) {
      expect(payload).not.toContain(field);
    }
  });
});

describe('pagination limits honoured by callers', () => {
  const srcRoot = join(dirname(fileURLToPath(import.meta.url)), '..');

  function tsFilesUnder(dir: string): string[] {
    return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
      const full = join(dir, entry.name);
      if (entry.isDirectory()) return tsFilesUnder(full);
      return /\.tsx?$/.test(entry.name) ? [full] : [];
    });
  }

  /**
   * `handlers/employee.rs` and `handlers/document.rs` both clamp `per_page` to
   * 100, and neither says so in the response. A caller asking for 200 or 500
   * gets the alphabetically-first 100 rows and no hint that anyone is missing,
   * which is how employees past the first page became unreachable from five
   * different screens. Raising the clamp is not the fix — honouring it is.
   */
  it('never requests a per_page the API silently clamps', () => {
    const offenders: string[] = [];

    // Comments in these files quote the old `per_page: 500` to explain why it was
    // wrong, so scanning raw text reports the explanation as the offence. Strip
    // comments first and the check sees only what is actually sent.
    const stripComments = (src: string) =>
      src.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');

    for (const file of [...tsFilesUnder(join(srcRoot, 'pages')), ...tsFilesUnder(join(srcRoot, 'components'))]) {
      for (const [, size] of stripComments(readFileSync(file, 'utf8')).matchAll(/per_page:\s*(\d+)/g)) {
        if (Number(size) > 100) offenders.push(`${file.slice(srcRoot.length + 1)} → per_page: ${size}`);
      }
    }

    expect(offenders).toEqual([]);
  });
});

describe('codeSetup & payComponents APIs', () => {
  it('routes code setup CRUD requests cleanly', async () => {
    apiMocks.get.mockResolvedValueOnce({ data: [{ code: 'MY_BANK' }] });
    await expect(getCodeGroups()).resolves.toEqual([{ code: 'MY_BANK' }]);
    expect(apiMocks.get).toHaveBeenCalledWith('/codes/groups');

    apiMocks.get.mockResolvedValueOnce({ data: [] });
    await getCodeItems({ groups: ['MY_BANK', 'MY_STATE'], includeInactive: true });
    expect(apiMocks.get).toHaveBeenCalledWith('/codes', {
      params: { groups: 'MY_BANK,MY_STATE', include_inactive: true },
    });

    apiMocks.post.mockResolvedValueOnce({ data: { id: 'c1' } });
    await createCodeItem({ group_code: 'DEPARTMENT', code: 'ENG', label: 'Engineering' });
    expect(apiMocks.post).toHaveBeenCalledWith('/codes', {
      group_code: 'DEPARTMENT',
      code: 'ENG',
      label: 'Engineering',
    });

    apiMocks.put.mockResolvedValueOnce({ data: { id: 'c1', label: 'Eng' } });
    await updateCodeItem('c1', { label: 'Eng' });
    expect(apiMocks.put).toHaveBeenCalledWith('/codes/c1', { label: 'Eng' });

    apiMocks.delete.mockResolvedValueOnce({ data: { deleted: true, deactivated: false } });
    await expect(deleteCodeItem('c1')).resolves.toEqual({ deleted: true, deactivated: false });
    expect(apiMocks.delete).toHaveBeenCalledWith('/codes/c1');
  });

  it('routes pay components CRUD requests cleanly', async () => {
    apiMocks.get.mockResolvedValueOnce({ data: [] });
    await getPayComponents({ category: 'earning', includeInactive: true });
    expect(apiMocks.get).toHaveBeenCalledWith('/pay-components', {
      params: { category: 'earning', include_inactive: true },
    });

    apiMocks.post.mockResolvedValueOnce({ data: { id: 'p1' } });
    await createPayComponent({
      code: 'TRAVEL',
      name: 'Travel Allowance',
      category: 'earning',
      item_type: 'monthly_allowance',
    });
    expect(apiMocks.post).toHaveBeenCalledWith('/pay-components', {
      code: 'TRAVEL',
      name: 'Travel Allowance',
      category: 'earning',
      item_type: 'monthly_allowance',
    });

    apiMocks.put.mockResolvedValueOnce({ data: { id: 'p1' } });
    await updatePayComponent('p1', { subject_to_epf: false });
    expect(apiMocks.put).toHaveBeenCalledWith('/pay-components/p1', { subject_to_epf: false });

    apiMocks.delete.mockResolvedValueOnce({ data: { deleted: false, deactivated: true } });
    await expect(deletePayComponent('p1')).resolves.toEqual({ deleted: false, deactivated: true });
    expect(apiMocks.delete).toHaveBeenCalledWith('/pay-components/p1');
  });

  it('localizes code labels and falls back to static lists when backend items are empty', () => {
    const sample = {
      id: '1',
      company_id: 'comp-1',
      group_code: 'CLAIM_CATEGORY',
      code: 'MEALS',
      label: 'Meals',
      labels_i18n: { ms: 'Makanan', 'zh-CN': '膳食', zh: '餐飲' },
      metadata: {},
      sort_order: 20,
      is_system: false,
      is_active: true,
      effective_from: null,
      effective_to: null,
      created_by: null,
      updated_by: null,
      created_at: '',
      updated_at: '',
    };

    expect(localizeCodeLabel(sample, 'ms')).toBe('Makanan');
    expect(localizeCodeLabel(sample, 'zh-CN')).toBe('膳食');
    expect(localizeCodeLabel(sample, 'zh-TW')).toBe('餐飲');
    expect(localizeCodeLabel(sample, 'fr')).toBe('Meals');

    expect(itemsByGroup([sample, { ...sample, id: '2', is_active: false }], 'CLAIM_CATEGORY')).toEqual([
      sample,
    ]);
    expect(itemsByGroup([], 'MY_BANK').length).toBeGreaterThan(10);
  });
});
