import api from './client';
import { triggerBlobDownload } from '@/lib/download';
import type { EaEmployeeSummary, FormESummary, ReportPeriodsResponse } from '@/types';

export interface PayrollSummaryRow {
  period: string;
  employee_count: number;
  total_gross: number;
  total_net: number;
  total_epf_employee: number;
  total_epf_employer: number;
  total_socso_employee: number;
  total_socso_employer: number;
  total_eis_employee: number;
  total_eis_employer: number;
  total_pcb: number;
  total_zakat: number;
  total_employer_cost: number;
}

export interface DepartmentPayrollRow {
  department: string | null;
  employee_count: number;
  total_gross: number;
  total_net: number;
  total_employer_cost: number;
}

export interface LeaveReportRow {
  employee_name: string;
  employee_number: string;
  department: string | null;
  gender: string | null;
  marital_status: string | null;
  num_children: number | null;
  leave_type_name: string;
  entitled_days: string;
  taken_days: string;
  pending_days: string;
  balance: string;
}

export interface ClaimsReportRow {
  employee_name: string;
  employee_number: string;
  department: string | null;
  total_claims: number;
  total_amount: number;
  approved_count: number;
  approved_amount: number;
  pending_count: number;
  pending_amount: number;
  rejected_count: number;
}

export interface StatutoryReportRow {
  employee_name: string;
  employee_number: string;
  ic_number: string | null;
  epf_number: string | null;
  socso_number: string | null;
  basic_salary: number;
  gross_salary: number;
  epf_employee: number;
  epf_employer: number;
  socso_employee: number;
  socso_employer: number;
  eis_employee: number;
  eis_employer: number;
  lindung_24h_employee: number;
  pcb_amount: number;
  cp38_amount: number;
  zakat_amount: number;
}

export const getPayrollSummary = (year: number) =>
  api.get<PayrollSummaryRow[]>('/reports/payroll-summary', { params: { year } }).then(r => r.data);

export const getPayrollByDepartment = (year: number, month: number) =>
  api.get<DepartmentPayrollRow[]>('/reports/payroll-department', { params: { year, month } }).then(r => r.data);

export const getLeaveReport = (year: number) =>
  api.get<LeaveReportRow[]>('/reports/leave', { params: { year } }).then(r => r.data);

export const getClaimsReport = (startDate: string, endDate: string) =>
  api.get<ClaimsReportRow[]>('/reports/claims', { params: { start_date: startDate, end_date: endDate } }).then(r => r.data);

export const getStatutoryReport = (year: number, month: number) =>
  api.get<StatutoryReportRow[]>('/reports/statutory', { params: { year, month } }).then(r => r.data);

export const getReportPeriods = () =>
  api.get<ReportPeriodsResponse>('/reports/periods').then(r => r.data);

// Statutory File Exports
export interface HrdfEmployeeRow {
  employee_id: string;
  employee_number: string;
  employee_name: string;
  ic_number: string | null;
  liable_wages: number;
  levy_amount: number;
}

export interface HrdfSummaryReport {
  year: number;
  month: number;
  hrdf_enabled: boolean;
  hrdf_number: string | null;
  rate_percent: string | number;
  eligible_employee_count: number;
  total_liable_wages: number;
  total_levy: number;
  employees: HrdfEmployeeRow[];
}

export const getHrdfSummary = (year: number, month: number) =>
  api.get<HrdfSummaryReport>('/reports/hrdf', { params: { year, month } }).then(r => r.data);

export const downloadStatutoryExport = async (
  type: 'epf' | 'socso' | 'eis' | 'pcb' | 'lindung-24h' | 'hrdf',
  year: number,
  month: number,
) => {
  const res = await api.get(`/reports/statutory/${type}-export`, {
    params: { year, month },
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const fallbackExt = type === 'pcb' ? 'txt' : 'csv';
  const mm = String(month).padStart(2, '0');
  const filename =
    match?.[1] ||
    (type === 'hrdf' ? `HRDF_eTRiS_${year}_${mm}.csv` : `${type}_export_${year}_${month}.${fallbackExt}`);
  triggerBlobDownload(res.data, filename);
};

export const getFormESummary = (year: number) =>
  api.get<FormESummary>('/reports/form-e', { params: { year } }).then(r => r.data);

export const downloadCp8dExport = async (year: number) => {
  const res = await api.get('/reports/statutory/cp8d-export', {
    params: { year },
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `CP8D_FormE_${year}.csv`;
  triggerBlobDownload(res.data, filename);
};

export const getEaEmployees = (year: number) =>
  api.get<EaEmployeeSummary[]>('/reports/ea-form/employees', { params: { year } }).then(r => r.data);

export const downloadEaForm = async (year: number, employeeId: string) => {
  const res = await api.get('/reports/ea-form', {
    params: { year, employee_id: employeeId },
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `EA_Form_${year}.pdf`;
  triggerBlobDownload(res.data, filename);
};

export const downloadBatchEaForms = async (year: number) => {
  const res = await api.get('/reports/ea-form/batch', {
    params: { year },
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `EA_Forms_${year}.zip`;
  triggerBlobDownload(res.data, filename, 'application/zip');
};

export const downloadCp22Form = async (employeeId: string) => {
  const res = await api.get(`/reports/cp22/${employeeId}`, {
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `CP22_${employeeId}.pdf`;
  triggerBlobDownload(res.data, filename);
};

export const downloadCp22aForm = async (employeeId: string, year?: number) => {
  const res = await api.get(`/reports/cp22a/${employeeId}`, {
    params: year ? { year } : undefined,
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `CP22A_${employeeId}.pdf`;
  triggerBlobDownload(res.data, filename);
};
