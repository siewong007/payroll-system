import { triggerBlobDownload } from '@/lib/download';
import api from './client';
import type {
  BackgroundJob,
  Cp38DirectiveRecord,
  CreateCp38DirectiveRequest,
  CreateEmployeeAllowanceRequest,
  CreateEmployeeRequest,
  CreateTp1ClaimRequest,
  CreateTp3Request,
  Employee,
  EmployeeAllowance,
  ImportConfirmRequest,
  ImportValidationResponse,
  PaginatedResponse,
  SalaryHistory,
  Tp1CatalogItem,
  Tp1ClaimRecord,
  Tp3Record,
  UpdateEmployeeAllowanceRequest,
  UpdateEmployeeRequest,
} from '@/types';

export async function getEmployees(params?: {
  search?: string;
  department?: string;
  is_active?: boolean;
  page?: number;
  per_page?: number;
}): Promise<PaginatedResponse<Employee>> {
  const { data } = await api.get('/employees', { params });
  return data;
}

export async function getEmployee(id: string): Promise<Employee> {
  const { data } = await api.get(`/employees/${id}`);
  return data;
}

export interface EmployeeAccountInfo {
  created: boolean;
  email: string;
  role: string;
  default_password: string | null;
  message: string;
}

export interface CreateEmployeeResponse {
  employee: Employee;
  account: EmployeeAccountInfo | null;
}

export async function createEmployee(req: CreateEmployeeRequest): Promise<CreateEmployeeResponse> {
  const { data } = await api.post('/employees', req);
  return data;
}

export async function updateEmployee(id: string, req: UpdateEmployeeRequest): Promise<Employee> {
  const { data } = await api.put(`/employees/${id}`, req);
  return data;
}

export async function deleteEmployee(id: string): Promise<void> {
  await api.delete(`/employees/${id}`);
}

export async function archiveEmployee(id: string): Promise<Employee> {
  const { data } = await api.post(`/employees/${id}/archive`);
  return data;
}

export async function unarchiveEmployee(id: string): Promise<Employee> {
  const { data } = await api.post(`/employees/${id}/unarchive`);
  return data;
}

export async function provisionEmployeeAccount(id: string): Promise<CreateEmployeeResponse> {
  const { data } = await api.post<CreateEmployeeResponse>(`/employees/${id}/provision-account`);
  return data;
}

export async function getSalaryHistory(employeeId: string): Promise<SalaryHistory[]> {
  const { data } = await api.get(`/employees/${employeeId}/salary-history`);
  return data;
}

// ─── Employee Import ───

export async function downloadImportTemplate(format: 'csv' | 'xlsx' = 'xlsx'): Promise<Blob> {
  const { data } = await api.get('/employees/import/template', {
    params: { format },
    responseType: 'blob',
  });
  return data;
}

export async function validateImport(file: File): Promise<ImportValidationResponse> {
  const formData = new FormData();
  formData.append('file', file);
  const { data } = await api.post('/employees/import/validate', formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  });
  return data;
}

/// Runs detached — returns the job; poll `getJob` until terminal and read
/// `result` for the same body the synchronous endpoint used to return.
export async function confirmImport(req: ImportConfirmRequest): Promise<BackgroundJob> {
  const { data } = await api.post('/employees/import/confirm', req);
  return data;
}

export async function downloadImportCredentialsCsv(jobId: string): Promise<void> {
  const res = await api.get(`/employees/import/jobs/${jobId}/credentials`, {
    responseType: 'blob',
  });
  const disposition = res.headers['content-disposition'] || '';
  const match = disposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || 'employee_import_credentials.csv';
  triggerBlobDownload(res.data, filename, 'text/csv;charset=utf-8');
}

// ─── TP1 Tax Relief Claims & CP38 Directives ───

export async function listTp1Claims(
  employeeId: string,
  taxYear?: number,
): Promise<Tp1ClaimRecord[]> {
  const { data } = await api.get(`/employees/${employeeId}/tp1-claims`, {
    params: taxYear !== undefined ? { tax_year: taxYear } : undefined,
  });
  return data;
}

export async function createTp1Claim(
  employeeId: string,
  req: CreateTp1ClaimRequest,
): Promise<Tp1ClaimRecord> {
  const { data } = await api.post(`/employees/${employeeId}/tp1-claims`, req);
  return data;
}

export async function deleteTp1Claim(employeeId: string, claimId: string): Promise<void> {
  await api.delete(`/employees/${employeeId}/tp1-claims/${claimId}`);
}

export async function getTp1Catalog(): Promise<Tp1CatalogItem[]> {
  const { data } = await api.get<Tp1CatalogItem[]>('/payroll/tp1-catalog');
  return data;
}

export async function listCp38Directives(
  employeeId: string,
  taxYear?: number,
): Promise<Cp38DirectiveRecord[]> {
  const { data } = await api.get(`/employees/${employeeId}/cp38-directives`, {
    params: taxYear !== undefined ? { tax_year: taxYear } : undefined,
  });
  return data;
}

export async function createCp38Directive(
  employeeId: string,
  req: CreateCp38DirectiveRequest,
): Promise<Cp38DirectiveRecord> {
  const { data } = await api.post(`/employees/${employeeId}/cp38-directives`, req);
  return data;
}

export async function deactivateCp38Directive(
  employeeId: string,
  directiveId: string,
): Promise<Cp38DirectiveRecord> {
  const { data } = await api.post(
    `/employees/${employeeId}/cp38-directives/${directiveId}/deactivate`,
  );
  return data;
}

// ─── TP3 Prior-Employer Tax Records ───

export async function listTp3Records(employeeId: string): Promise<Tp3Record[]> {
  const { data } = await api.get<Tp3Record[]>(`/employees/${employeeId}/tp3`);
  return data;
}

export async function createTp3Record(
  employeeId: string,
  req: CreateTp3Request,
): Promise<Tp3Record> {
  const { data } = await api.post<Tp3Record>(`/employees/${employeeId}/tp3`, req);
  return data;
}

// ─── Leave Balances Initialization & Year-End Carry-Forward ───

export async function initializeLeaveBalances(
  employeeId: string,
  year: number,
): Promise<{ message: string; count: number }> {
  const { data } = await api.post<{ message: string; count: number }>(
    `/employees/${employeeId}/leave-balances/initialize`,
    null,
    { params: { year } },
  );
  return data;
}

export async function processYearEndCarryForward(
  fromYear: number,
  toYear: number,
): Promise<{ message: string; count: number }> {
  const { data } = await api.post<{ message: string; count: number }>('/leave/year-end', {
    from_year: fromYear,
    to_year: toYear,
  });
  return data;
}

export interface FinalSettlementChecklist {
  has_resignation_date: boolean;
  cp22a_ready: boolean;
  has_open_attendance_session: boolean;
  active_device_count: number;
  is_archived: boolean;
  encashment_already_staged: boolean;
}

export interface FinalSettlementPreview {
  employee_id: string;
  employee_number: string;
  full_name: string;
  date_joined: string;
  resignation_date: string;
  is_what_if: boolean;
  basic_salary_sen: number;
  worked_days_in_final_month: number;
  days_in_final_month: number;
  prorated_salary_sen: number;
  earned_annual_leave_days?: string | number | null;
  unused_annual_leave_days: string | number;
  daily_orp_sen: number;
  leave_encashment_sen: number;
  pending_earnings_sen: number;
  pending_deductions_sen: number;
  estimated_gross_settlement_sen: number;
  checklist: FinalSettlementChecklist;
}

export interface StageFinalSettlementResponse {
  entry_id: string;
  amount_sen: number;
  unused_annual_leave_days: string | number;
  period_year: number;
  period_month: number;
}

export async function getFinalSettlementPreview(
  id: string,
  resignationDate?: string,
): Promise<FinalSettlementPreview> {
  const { data } = await api.get<FinalSettlementPreview>(`/employees/${id}/final-settlement`, {
    params: resignationDate ? { resignation_date: resignationDate } : undefined,
  });
  return data;
}

export async function stageFinalSettlementEncashment(
  id: string,
): Promise<StageFinalSettlementResponse> {
  const { data } = await api.post<StageFinalSettlementResponse>(
    `/employees/${id}/final-settlement/stage`,
  );
  return data;
}

// ─── Recurring Employee Allowances ───

export async function listEmployeeAllowances(employeeId: string): Promise<EmployeeAllowance[]> {
  const { data } = await api.get<EmployeeAllowance[]>(`/employees/${employeeId}/allowances`);
  return data;
}

export async function createEmployeeAllowance(
  employeeId: string,
  req: CreateEmployeeAllowanceRequest,
): Promise<EmployeeAllowance> {
  const { data } = await api.post<EmployeeAllowance>(`/employees/${employeeId}/allowances`, req);
  return data;
}

export async function updateEmployeeAllowance(
  employeeId: string,
  allowanceId: string,
  req: UpdateEmployeeAllowanceRequest,
): Promise<EmployeeAllowance> {
  const { data } = await api.put<EmployeeAllowance>(
    `/employees/${employeeId}/allowances/${allowanceId}`,
    req,
  );
  return data;
}

export async function deleteEmployeeAllowance(
  employeeId: string,
  allowanceId: string,
): Promise<void> {
  await api.delete(`/employees/${employeeId}/allowances/${allowanceId}`);
}
