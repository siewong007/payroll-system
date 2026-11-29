import api from './client';
import type {
  BackgroundJob,
  Cp38DirectiveRecord,
  CreateCp38DirectiveRequest,
  CreateEmployeeRequest,
  CreateTp1ClaimRequest,
  Employee,
  ImportConfirmRequest,
  ImportValidationResponse,
  PaginatedResponse,
  SalaryHistory,
  Tp1ClaimRecord,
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
