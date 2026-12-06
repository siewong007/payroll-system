import api from './client';
import { triggerBlobDownload } from '@/lib/download';
import {
  assertPdfWasmSupported,
  type BulkPayslipsRenderResponse,
  CLIENT_MAX_BULK_PAYSLIPS,
  type PayslipRenderPayload,
  type PdfRenderCallOptions,
  renderBulkPayslipsPdfInWorker,
  renderPayslipPdfInWorker,
  sanitizePdfFilenameSegment,
} from '@/wasm/pdfClient';
import { runWithFallback } from '@/wasm/workerClient';
import type {
  AuditLog,
  BackgroundJob,
  CreatePayrollEntryRequest,
  GlExportFormat,
  ImportExternalPayrollRequest,
  ImportOpeningBalanceBatchRequest,
  JournalPreview,
  OpeningBalanceBatch,
  OpeningBalanceBatchDetail,
  ParallelValidatePayrollResponse,
  PaymentFileFormat,
  PayrollOverview,
  PayrollEntry,
  PayrollEntryWithEmployee,
  PayrollGroup,
  PayrollPreview,
  PayrollRun,
  PayrollSummary,
  PayslipBreakdown,
  PayslipEmailDispatchResponse,
  ProcessPayrollRequest,
  UpdatePayrollEntryRequest,
  UpdatePayrollPcbRequest,
} from '@/types';

export const getPayrollGroups = (): Promise<PayrollGroup[]> =>
  api.get('/payroll-groups').then((r) => r.data);

export async function listPayrollGroups(includeInactive = false): Promise<PayrollGroup[]> {
  const { data } = await api.get('/payroll-groups', {
    params: includeInactive ? { include_inactive: true } : undefined,
  });
  return data;
}

export interface CreatePayrollGroupRequest {
  name: string;
  description?: string;
  cutoff_day: number;
  payment_day: number;
}

export interface UpdatePayrollGroupRequest {
  name?: string;
  description?: string;
  clear_description?: boolean;
  cutoff_day?: number;
  payment_day?: number;
  is_active?: boolean;
}

export interface DeletePayrollGroupOutcome {
  deleted: boolean;
  deactivated: boolean;
}

export async function createPayrollGroup(
  req: CreatePayrollGroupRequest,
): Promise<PayrollGroup> {
  const { data } = await api.post<PayrollGroup>('/payroll-groups', req);
  return data;
}

export async function updatePayrollGroup(
  id: string,
  req: UpdatePayrollGroupRequest,
): Promise<PayrollGroup> {
  const { data } = await api.put<PayrollGroup>(`/payroll-groups/${id}`, req);
  return data;
}

export async function deletePayrollGroup(id: string): Promise<DeletePayrollGroupOutcome> {
  const { data } = await api.delete<DeletePayrollGroupOutcome>(`/payroll-groups/${id}`);
  return data;
}

export async function getPayrollRuns(): Promise<PayrollRun[]> {
  const { data } = await api.get('/payroll/runs');
  return data;
}

export async function getPayrollRun(id: string): Promise<PayrollSummary> {
  const { data } = await api.get(`/payroll/runs/${id}`);
  return data;
}

export async function getPayrollRunAuditLogs(id: string): Promise<AuditLog[]> {
  const { data } = await api.get(`/payroll/runs/${id}/audit-logs`);
  return data;
}

export async function deletePayrollRun(id: string): Promise<void> {
  await api.delete(`/payroll/runs/${id}`);
}

/// Submits the run for background processing — the response is the job, not
/// the run. Poll `getJob` until it leaves `pending`/`running`; `result.run_id`
/// then names the committed run.
export async function processPayroll(req: ProcessPayrollRequest): Promise<BackgroundJob> {
  const { data } = await api.post('/payroll/run', req);
  return data;
}

/// Dry-run the same calculation `processPayroll` would commit. Writes nothing.
export async function previewPayroll(req: ProcessPayrollRequest): Promise<PayrollPreview> {
  const { data } = await api.post('/payroll/preview', req);
  return data;
}

export async function getPayslipBreakdown(
  runId: string,
  employeeId: string,
): Promise<PayslipBreakdown> {
  const { data } = await api.get(`/payroll/runs/${runId}/items/${employeeId}/breakdown`);
  return data;
}

export async function getPayrollEntries(params?: {
  period_year?: number;
  period_month?: number;
  employee_id?: string;
  item_type?: string;
  include_processed?: boolean;
}): Promise<PayrollEntryWithEmployee[]> {
  const { data } = await api.get('/payroll/entries', { params });
  return data;
}

export async function createPayrollEntry(req: CreatePayrollEntryRequest): Promise<PayrollEntry> {
  const { data } = await api.post('/payroll/entries', req);
  return data;
}

export async function updatePayrollEntry(id: string, req: UpdatePayrollEntryRequest): Promise<PayrollEntry> {
  const { data } = await api.put(`/payroll/entries/${id}`, req);
  return data;
}

export async function deletePayrollEntry(id: string): Promise<void> {
  await api.delete(`/payroll/entries/${id}`);
}

export async function updatePayrollItemPcb(
  runId: string,
  employeeId: string,
  req: UpdatePayrollPcbRequest,
): Promise<PayrollSummary> {
  const { data } = await api.put(`/payroll/runs/${runId}/items/${employeeId}/pcb`, req);
  return data;
}

export async function submitPayrollForApproval(id: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/submit-approval`);
  return data;
}

export async function approvePayroll(id: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/approve`);
  return data;
}

export async function returnPayrollForChanges(id: string, reason?: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/return`, { reason });
  return data;
}

export async function lockPayroll(id: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/lock`);
  return data;
}

export async function downloadRunPayslips(
  runId: string,
  opts?: PdfRenderCallOptions,
): Promise<void> {
  await runWithFallback(
    async () => {
      assertPdfWasmSupported();
      const { data } = await api.get<BulkPayslipsRenderResponse>(
        `/payroll/runs/${runId}/payslips/render-data`,
        {
          params: { max_items: CLIENT_MAX_BULK_PAYSLIPS },
          ...(opts?.signal ? { signal: opts.signal } : {}),
        },
      );
      const bytes = await renderBulkPayslipsPdfInWorker(data, opts);
      triggerBlobDownload(bytes, `payslips_${runId}.pdf`, 'application/pdf');
    },
    async () => {
      const res = await api.get(`/payroll/runs/${runId}/payslips/pdf`, {
        responseType: 'blob',
        ...(opts?.signal ? { signal: opts.signal } : {}),
      });
      triggerBlobDownload(res.data, `payslips_${runId}.pdf`);
    },
    { domain: 'pdf', op: 'bulkPayslipsPdf', signal: opts?.signal },
  );
}

export async function downloadEmployeePayslipPdf(
  runId: string,
  employeeId: string,
  opts?: PdfRenderCallOptions,
): Promise<void> {
  await runWithFallback(
    async () => {
      assertPdfWasmSupported();
      const { data } = await api.get<PayslipRenderPayload>(
        `/payroll/runs/${runId}/items/${employeeId}/payslip-render-data`,
        opts?.signal ? { signal: opts.signal } : undefined,
      );
      const bytes = await renderPayslipPdfInWorker(data, opts);
      const seg = sanitizePdfFilenameSegment(data.employee?.employee_no);
      triggerBlobDownload(bytes, `payslip_${seg || employeeId}.pdf`, 'application/pdf');
    },
    async () => {
      const res = await api.get(`/payroll/runs/${runId}/items/${employeeId}/payslip.pdf`, {
        responseType: 'blob',
        ...(opts?.signal ? { signal: opts.signal } : {}),
      });
      const cd = res.headers['content-disposition'] || '';
      const match = cd.match(/filename="?([^"]+)"?/);
      triggerBlobDownload(res.data, match?.[1] || `payslip_${employeeId}.pdf`);
    },
    { domain: 'pdf', op: 'employeePayslipPdf', signal: opts?.signal },
  );
}

export async function emailRunPayslips(runId: string): Promise<PayslipEmailDispatchResponse> {
  const { data } = await api.post<PayslipEmailDispatchResponse>(
    `/payroll/runs/${runId}/email-payslips`,
  );
  return data;
}

/// Operational dashboard payload: committed period totals, pipeline, variance,
/// department split and the live action queue.
export async function getPayrollOverview(): Promise<PayrollOverview> {
  const { data } = await api.get('/payroll/overview');
  return data;
}

/// Cancel a run before money moves. `reason` is mandatory and is written to
/// the run row and the audit trail. `paid` runs cannot be cancelled.
export async function cancelPayrollRun(id: string, reason: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/cancel`, { reason });
  return data;
}

/// Void a paid run: records the reversal in audit logs and releases consumed claims/entries.
export async function reversePayrollRun(id: string, reason: string): Promise<PayrollRun> {
  const { data } = await api.put(`/payroll/runs/${id}/reverse`, { reason });
  return data;
}

/// Bank payment file for an approved/paid run — finance-facing.
export async function downloadPaymentFile(
  runId: string,
  format: PaymentFileFormat = 'csv',
  valueDate?: string,
): Promise<void> {
  const res = await api.get(`/payroll/runs/${runId}/payment-file`, {
    params: { format, ...(valueDate ? { value_date: valueDate } : {}) },
    responseType: 'blob',
  });
  const cd = res.headers['content-disposition'] || '';
  const match = cd.match(/filename="?([^"]+)"?/);
  triggerBlobDownload(res.data, match?.[1] || `payment_file_${format}_${runId}.csv`);
}

/// Balanced journal preview for an approved/paid run. Writes nothing.
export async function getJournalPreview(runId: string): Promise<JournalPreview> {
  const { data } = await api.get(`/payroll/runs/${runId}/journal-preview`);
  return data;
}

export async function downloadGlExport(
  runId: string,
  format: GlExportFormat = 'csv',
): Promise<void> {
  const res = await api.get(`/payroll/runs/${runId}/gl-export`, {
    params: { format },
    responseType: 'blob',
  });
  const cd = res.headers['content-disposition'] || '';
  const match = cd.match(/filename="?([^"]+)"?/);
  triggerBlobDownload(res.data, match?.[1] || `payroll-gl-${format}-${runId}.csv`);
}

/// Record an independently reviewed external payroll calculation (`external_verified`).
export async function importExternalPayroll(
  req: ImportExternalPayrollRequest,
): Promise<PayrollSummary> {
  const { data } = await api.post('/payroll/runs/import-external', req);
  return data;
}

/// Compare a stored run against a non-destructive engine dry-run for parallel validation.
export async function parallelValidatePayrollRun(
  runId: string,
): Promise<ParallelValidatePayrollResponse> {
  const { data } = await api.get(`/payroll/runs/${runId}/parallel-validate`);
  return data;
}

export async function listOpeningBalanceBatches(
  taxYear?: number,
): Promise<OpeningBalanceBatch[]> {
  const { data } = await api.get('/payroll/opening-balances', {
    params: taxYear !== undefined ? { tax_year: taxYear } : undefined,
  });
  return data;
}

export async function getOpeningBalanceBatch(
  id: string,
): Promise<OpeningBalanceBatchDetail> {
  const { data } = await api.get(`/payroll/opening-balances/${id}`);
  return data;
}

export async function importOpeningBalanceBatch(
  req: ImportOpeningBalanceBatchRequest,
): Promise<OpeningBalanceBatchDetail> {
  const { data } = await api.post('/payroll/opening-balances', req);
  return data;
}

export async function reconcileOpeningBalanceBatch(
  id: string,
  reconciliationNotes?: string,
): Promise<OpeningBalanceBatch> {
  const { data } = await api.post(`/payroll/opening-balances/${id}/reconcile`, {
    reconciliation_notes: reconciliationNotes,
  });
  return data;
}

export async function discardOpeningBalanceBatch(id: string): Promise<void> {
  await api.delete(`/payroll/opening-balances/${id}`);
}

export interface AttendanceStagingCandidate {
  employee_id: string;
  employee_number: string;
  full_name: string;
  department: string | null;
  basic_salary_sen: number;
  absent_dates: string[];
  absent_days: number;
  daily_rate_sen: number;
  suggested_deduction_sen: number;
  already_staged: boolean;
}

export interface ApplyAttendanceStagingResponse {
  staged_count: number;
  skipped_count: number;
  total_deduction_sen: number;
}

export async function getAttendanceStagingPreview(
  period_year: number,
  period_month: number,
): Promise<AttendanceStagingCandidate[]> {
  const { data } = await api.get<AttendanceStagingCandidate[]>('/payroll/attendance-staging', {
    params: { period_year, period_month },
  });
  return data;
}

export async function applyAttendanceStaging(body: {
  period_year: number;
  period_month: number;
  employee_ids: string[];
}): Promise<ApplyAttendanceStagingResponse> {
  const { data } = await api.post<ApplyAttendanceStagingResponse>(
    '/payroll/attendance-staging/apply',
    body,
  );
  return data;
}
