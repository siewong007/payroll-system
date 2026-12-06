export interface PaginatedResponse<T> {
  data: T[];
  total: number;
  page: number;
  per_page: number;
}

export interface YearMonthsOption {
  year: number;
  months: number[];
}

export interface ReportPeriodsResponse {
  default_year: number;
  default_month: number;
  payroll_years: number[];
  payroll_months: YearMonthsOption[];
  leave_years: number[];
  claims_years: number[];
  ea_form_years: number[];
}

export interface FieldError {
  field: string;
  message: string;
}

export interface ImportRowValidation {
  row_number: number;
  status: 'valid' | 'error' | 'duplicate';
  errors: FieldError[];
  data: Record<string, string | null>;
}

export interface ImportValidationResponse {
  session_id: string;
  total_rows: number;
  valid_rows: number;
  error_rows: number;
  duplicate_rows: number;
  rows: ImportRowValidation[];
}

export interface ImportConfirmRequest {
  session_id: string;
  skip_invalid: boolean;
}

export interface ImportConfirmResponse {
  imported_count: number;
  skipped_count: number;
  errors: ImportRowValidation[];
  portal_accounts_created: number;
  leave_balances_created: number;
  provisioning_warnings: string[];
  credentials_available?: boolean;
}

export interface AuditLog {
  id: string;
  company_id?: string | null;
  user_id: string | null;
  entity_type: string;
  entity_id: string | null;
  action: string;
  old_values: Record<string, unknown> | null;
  new_values: Record<string, unknown> | null;
  ip_address: string | null;
  user_agent?: string | null;
  description: string | null;
  created_at: string;
  user_email: string | null;
  user_full_name: string | null;
}

export interface ImportResult {
  new_company_id: string;
  new_company_name: string;
  is_overwrite: boolean;
  records_imported: Record<string, number>;
  warnings: string[];
}

export interface BackgroundJob {
  id: string;
  job_type: string;
  status: 'pending' | 'running' | 'succeeded' | 'failed';
  progress_done: number;
  progress_total: number;
  result: unknown;
  error: string | null;
  created_at: string;
  finished_at: string | null;
}

export interface DashboardDepartmentCount {
  department: string;
  count: number;
}

export interface DashboardNeedsAttention {
  window_days: number;
  late_count: number;
  absent_count: number;
  open_session_count: number;
  outside_geofence_count: number;
  manual_entry_count: number;
  pending_leave: number;
  pending_claims: number;
  pending_overtime: number;
  all_clear: boolean;
}

export interface DashboardSummary {
  total_employees: number;
  active_employees: number;
  last_payroll_period: string | null;
  last_payroll_total_net: number | null;
  last_payroll_total_gross: number | null;
  last_payroll_employee_count: number | null;
  ytd_total_gross: number;
  ytd_total_epf_employer: number;
  ytd_total_socso_employer: number;
  ytd_total_eis_employer: number;
  departments: DashboardDepartmentCount[];
  needs_attention: DashboardNeedsAttention;
}
