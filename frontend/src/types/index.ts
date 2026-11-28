import type { PermissionKey } from '@/api/permissions';

export type AppRole = 'super_admin' | 'admin' | 'manager' | 'payroll_admin' | 'hr_manager' | 'finance' | 'exec' | 'employee';

export interface User {
  id: string;
  email: string;
  full_name: string;
  roles: AppRole[];
  company_id: string | null;
  employee_id: string | null;
  must_change_password?: boolean;
  two_factor_enabled?: boolean;
  /**
   * Effective permissions, derived server-side from `roles`. Gate UI on these
   * via `usePermissions()` rather than on role names — see
   * `backend/src/core/permission.rs`, which is the only definition of the two.
   *
   * Optional so a session restored from a `localStorage` mirror written by an
   * older build still parses; treat a missing value as "no permissions" and let
   * the next `/auth/refresh` fill it in.
   */
  permissions?: PermissionKey[];
}

export interface LoginResponse {
  requires_2fa?: false;
  token: string;
  refresh_token?: string;
  user: User;
}

// /auth/login and /auth/passkey/*/complete return this shape instead of
// LoginResponse when the account has TOTP 2FA enabled — the frontend must
// collect a code and call /auth/2fa/verify to get a real LoginResponse.
export interface MfaRequiredResponse {
  requires_2fa: true;
  mfa_token: string;
}


// Admin - Company Management
export interface CompanySummary {
  id: string;
  name: string;
}

export interface CreateCompanyRequest {
  name: string;
  registration_number?: string;
  tax_number?: string;
  email?: string;
  phone?: string;
}

// Admin - User Management
export interface UserWithCompanies {
  id: string;
  email: string;
  full_name: string;
  roles: AppRole[];
  company_id: string | null;
  employee_id: string | null;
  is_active: boolean | null;
  created_at: string;
  companies: CompanySummary[];
}

export interface StepUpCredentials {
  actor_password: string;
  actor_totp_code?: string;
}

export interface CreateUserRequest {
  email: string;
  password: string;
  full_name: string;
  roles: AppRole[];
  company_ids: string[];
  actor_password?: string;
  actor_totp_code?: string;
}

/** Every field is optional and only sent when it actually changed. In
 *  particular `company_ids` is omitted when the selection is unchanged: the
 *  backend revokes every live session whenever company access is rewritten. */
export interface UpdateUserRequest {
  full_name?: string;
  email?: string;
  roles?: AppRole[];
  is_active?: boolean;
  company_ids?: string[];
  actor_password?: string;
  actor_totp_code?: string;
}

export interface ListUsersParams {
  companyId?: string;
  role?: string;
  search?: string;
  page?: number;
  perPage?: number;
}

export interface Employee {
  id: string;
  company_id: string;
  employee_number: string;
  full_name: string;
  ic_number: string | null;
  passport_number: string | null;
  date_of_birth: string | null;
  gender: string | null;
  nationality: string | null;
  race: string | null;
  residency_status: string;
  marital_status: string | null;
  email: string | null;
  phone: string | null;
  address_line1: string | null;
  address_line2: string | null;
  city: string | null;
  state: string | null;
  postcode: string | null;
  department: string | null;
  designation: string | null;
  cost_centre: string | null;
  branch: string | null;
  employment_type: string;
  date_joined: string;
  probation_start: string | null;
  probation_end: string | null;
  confirmation_date: string | null;
  date_resigned: string | null;
  resignation_reason: string | null;
  basic_salary: number; // in sen
  hourly_rate: number | null;
  daily_rate: number | null;
  bank_name: string | null;
  bank_account_number: string | null;
  bank_account_type: string | null;
  tax_identification_number: string | null;
  epf_number: string | null;
  socso_number: string | null;
  eis_number: string | null;
  working_spouse: boolean | null;
  num_children: number | null;
  epf_category: string | null;
  lindung_24h_opted_out: boolean;
  is_muslim: boolean | null;
  zakat_eligible: boolean | null;
  zakat_monthly_amount: number | null;
  ptptn_monthly_amount: number | null;
  tabung_haji_amount: number | null;
  payroll_group_id: string | null;
  salary_group: string | null;
  is_active: boolean | null;
  created_at: string;
  updated_at: string;
}

export interface CreateEmployeeRequest {
  employee_number: string;
  full_name: string;
  ic_number?: string;
  passport_number?: string;
  date_of_birth?: string;
  gender?: string;
  nationality?: string;
  race?: string;
  residency_status?: string;
  marital_status?: string;
  email?: string;
  phone?: string;
  address_line1?: string;
  address_line2?: string;
  city?: string;
  state?: string;
  postcode?: string;
  department?: string;
  designation?: string;
  cost_centre?: string;
  branch?: string;
  employment_type?: string;
  date_joined: string;
  probation_start?: string;
  probation_end?: string;
  basic_salary: number;
  hourly_rate?: number;
  daily_rate?: number;
  bank_name?: string;
  bank_account_number?: string;
  bank_account_type?: string;
  tax_identification_number?: string;
  epf_number?: string;
  socso_number?: string;
  eis_number?: string;
  working_spouse?: boolean;
  num_children?: number;
  epf_category?: string;
  lindung_24h_opted_out?: boolean;
  is_muslim?: boolean;
  zakat_eligible?: boolean;
  zakat_monthly_amount?: number;
  ptptn_monthly_amount?: number;
  tabung_haji_amount?: number;
  payroll_group_id?: string;
  salary_group?: string;
  is_active?: boolean;
}

/**
 * Employment lifecycle fields exist only on the update path — a new hire is not
 * resigned, so the backend `CreateEmployeeRequest` has no place for them and
 * `Partial<CreateEmployeeRequest>` structurally cannot express them.
 */
export interface UpdateEmployeeRequest extends Partial<CreateEmployeeRequest> {
  confirmation_date?: string;
  date_resigned?: string;
  resignation_reason?: string;
  salary_change_type?: string;
  salary_change_notes?: string;
  hrdf_contribution?: boolean;
  /** Explicit clear (un-terminate). Omitting `date_resigned` means "keep existing". */
  clear_date_resigned?: boolean;
  /** Explicit clear `epf_category` so EPF reverts to age/residency derivation. */
  clear_epf_category?: boolean;
  clear_payroll_group_id?: boolean;
  clear_department?: boolean;
  clear_designation?: boolean;
  clear_cost_centre?: boolean;
  clear_branch?: boolean;
  clear_phone?: boolean;
  clear_email?: boolean;
  clear_bank_name?: boolean;
  clear_bank_account_number?: boolean;
  clear_probation_end?: boolean;
  clear_confirmation_date?: boolean;
  clear_salary_group?: boolean;
}

export interface PaginatedResponse<T> {
  data: T[];
  total: number;
  page: number;
  per_page: number;
}

export interface PayrollGroup {
  id: string;
  company_id: string;
  name: string;
  description: string | null;
  cutoff_day: number;
  payment_day: number;
  is_active: boolean;
}

export interface PayrollRun {
  id: string;
  company_id: string;
  payroll_group_id: string;
  period_year: number;
  period_month: number;
  tax_year: number;
  contribution_year: number;
  contribution_month: number;
  period_start: string;
  period_end: string;
  pay_date: string;
  status: 'draft' | 'processing' | 'processed' | 'pending_approval' | 'approved' | 'paid' | 'cancelled';
  total_gross: number;
  total_net: number;
  total_employer_cost: number;
  total_epf_employee: number;
  total_epf_employer: number;
  total_socso_employee: number;
  total_socso_employer: number;
  total_eis_employee: number;
  total_eis_employer: number;
  total_lindung_24h_employee: number;
  total_pcb: number;
  total_cp38: number;
  total_zakat: number;
  employee_count: number;
  version: number;
  calculation_mode: 'engine' | 'external_verified' | string;
  external_source_system: string | null;
  external_source_sha256: string | null;
  external_review_notes: string | null;
  processed_by: string | null;
  processed_at: string | null;
  submitted_by?: string | null;
  approved_by: string | null;
  approved_at: string | null;
  locked_by: string | null;
  locked_at: string | null;
  cancelled_by: string | null;
  cancelled_at: string | null;
  cancel_reason: string | null;
  notes: string | null;
  updated_by?: string | null;
}

export interface PayrollItemSummary {
  employee_id: string;
  employee_name: string;
  employee_number: string;
  basic_salary: number;
  total_allowances: number;
  total_overtime: number;
  total_claims: number;
  gross_salary: number;
  total_deductions: number;
  net_salary: number;
  epf_employee: number;
  socso_employee: number;
  eis_employee: number;
  lindung_24h_employee: number;
  pcb_amount: number;
  cp38_amount: number;
}

/// Provenance recorded when a run was processed. Absent on runs processed
/// before the backend began recording it.
export interface PayrollCalculationSnapshot {
  effective_date: string;
  statutory_rule_sets: {
    rule_code: string;
    rule_set_id: string;
    dataset_key: string;
    source_version: string | null;
    source_sha256: string | null;
    effective_from: string;
    effective_to: string | null;
  }[];
  overtime_settings: {
    effective_hours_per_day: string;
    working_days_per_month: string;
    multiplier_normal: string;
    multiplier_rest_day: string;
    multiplier_public_holiday: string;
  };
}

export interface PayrollSummary {
  payroll_run: PayrollRun;
  items: PayrollItemSummary[];
  calculation_snapshot: PayrollCalculationSnapshot | null;
}

export interface PayrollItemDetail {
  id: string;
  payroll_item_id: string;
  category: 'earning' | 'deduction';
  item_type: string;
  description: string;
  amount: number;
  is_taxable: boolean | null;
  is_statutory: boolean | null;
}

export interface PayslipBreakdown {
  employee_id: string;
  employee_name: string;
  employee_number: string;
  item: Record<string, unknown> & {
    gross_salary: number;
    total_deductions: number;
    total_claims?: number;
    net_salary: number;
  };
  lines: PayrollItemDetail[];
}

export interface PayrollDiagnostic {
  code: string;
  message: string;
  params?: Record<string, string>;
  employee_id: string | null;
  employee_number: string | null;
  employee_name: string | null;
}

export interface PayrollPreviewEmployee {
  employee_id: string;
  employee_name: string;
  employee_number: string;
  basic_salary: number;
  total_allowances: number;
  total_overtime: number;
  total_claims: number;
  gross_salary: number;
  epf_employee: number;
  socso_employee: number;
  eis_employee: number;
  lindung_24h_employee: number;
  pcb_amount: number;
  cp38_amount: number;
  total_deductions: number;
  net_salary: number;
  employer_cost: number;
  working_days: number;
  days_worked: number;
  is_prorated: boolean;
  error: string | null;
}

export interface PayrollPreview {
  payroll_group_id: string;
  period_year: number;
  period_month: number;
  tax_year: number;
  contribution_year: number;
  contribution_month: number;
  period_start: string;
  period_end: string;
  pay_date: string;
  employee_count: number;
  payable_count: number;
  total_gross: number;
  total_net: number;
  total_employer_cost: number;
  total_epf_employee: number;
  total_epf_employer: number;
  total_socso_employee: number;
  total_socso_employer: number;
  total_eis_employee: number;
  total_eis_employer: number;
  total_lindung_24h_employee: number;
  total_pcb: number;
  total_cp38: number;
  total_zakat: number;
  can_process: boolean;
  blocking: PayrollDiagnostic[];
  warnings: PayrollDiagnostic[];
  employees: PayrollPreviewEmployee[];
}

export interface ProcessPayrollRequest {
  payroll_group_id: string;
  period_year: number;
  period_month: number;
  pay_date?: string;
  tax_year?: number;
  contribution_year?: number;
  contribution_month?: number;
  notes?: string;
}

export interface PayrollEntry {
  id: string;
  employee_id: string;
  company_id: string;
  period_year: number;
  period_month: number;
  category: 'earning' | 'deduction';
  item_type: string;
  description: string;
  amount: number;
  quantity: string | null;
  rate: number | null;
  is_taxable: boolean | null;
  is_processed: boolean | null;
  payroll_run_id: string | null;
  overtime_application_id?: string | null;
  leave_request_id?: string | null;
  created_at: string;
  updated_at: string;
}

export interface PayrollEntryWithEmployee extends PayrollEntry {
  employee_name: string | null;
  employee_number: string | null;
}

export interface CreatePayrollEntryRequest {
  employee_id: string;
  period_year: number;
  period_month: number;
  category: 'earning' | 'deduction';
  item_type: string;
  description: string;
  amount: number;
  quantity?: number;
  rate?: number;
  is_taxable?: boolean;
}

export type UpdatePayrollEntryRequest = Partial<CreatePayrollEntryRequest> & {
  clear_quantity?: boolean;
  clear_rate?: boolean;
};

export interface UpdatePayrollPcbRequest {
  pcb_amount: number;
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

export interface SalaryHistory {
  id: string;
  employee_id: string;
  old_salary: number;
  new_salary: number;
  effective_date: string;
  reason: string | null;
  change_type: string;
  notes: string | null;
  approved_by: string | null;
  approved_at: string | null;
  created_by: string | null;
  created_at: string;
}

// Documents
export interface DocumentCategory {
  id: string;
  company_id: string;
  name: string;
  description: string | null;
  is_active: boolean;
  created_at: string;
}

export interface Document {
  id: string;
  company_id: string;
  employee_id: string | null;
  category_id: string | null;
  title: string;
  description: string | null;
  file_name: string;
  file_url: string;
  file_size: number | null;
  mime_type: string | null;
  status: 'active' | 'expired' | 'archived';
  issue_date: string | null;
  expiry_date: string | null;
  is_confidential: boolean;
  tags: string | null;
  created_at: string;
  updated_at: string;
  employee_name: string | null;
  employee_number: string | null;
}

export interface CreateDocumentRequest {
  employee_id?: string;
  category_id?: string;
  title: string;
  description?: string;
  file_name: string;
  file_url: string;
  file_size?: number;
  mime_type?: string;
  issue_date?: string;
  expiry_date?: string;
  is_confidential?: boolean;
  tags?: string;
}

// Company
export interface Company {
  id: string;
  name: string;
  registration_number: string | null;
  tax_number: string | null;
  epf_number: string | null;
  socso_code: string | null;
  eis_code: string | null;
  hrdf_number: string | null;
  address_line1: string | null;
  address_line2: string | null;
  city: string | null;
  state: string | null;
  postcode: string | null;
  country: string | null;
  phone: string | null;
  email: string | null;
  logo_url: string | null;
  hrdf_enabled: boolean | null;
  unpaid_leave_divisor: number | null;
  is_active: boolean | null;
  created_at: string;
  updated_at: string;
}

export interface UpdateCompanyRequest {
  name?: string;
  registration_number?: string;
  tax_number?: string;
  epf_number?: string;
  socso_code?: string;
  eis_code?: string;
  hrdf_number?: string;
  address_line1?: string;
  address_line2?: string;
  city?: string;
  state?: string;
  postcode?: string;
  country?: string;
  phone?: string;
  email?: string;
  logo_url?: string;
  hrdf_enabled?: boolean;
  unpaid_leave_divisor?: number;
  clear_unpaid_leave_divisor?: boolean;
}

export interface CompanyStats {
  total_employees: number;
  total_departments: number;
  total_payroll_groups: number;
  total_documents: number;
}

// Settings
export interface CompanySetting {
  id: string;
  company_id: string;
  category: string;
  key: string;
  value: unknown;
  label: string | null;
  description: string | null;
  updated_at: string;
  updated_by: string | null;
}

export interface SettingUpdate {
  category: string;
  key: string;
  value: unknown;
}

// Portal (Employee Self-Service)
export interface LeaveType {
  id: string;
  company_id: string;
  name: string;
  description: string | null;
  default_days: string;
  is_paid: boolean;
  is_active: boolean;
  max_carry_forward: string;
  carry_forward_expiry_months: number;
  is_system: boolean;
}

export interface LeaveBalance {
  id: string;
  leave_type_id: string;
  leave_type_name: string;
  is_paid: boolean;
  year: number;
  entitled_days: string;
  taken_days: string;
  pending_days: string;
  carried_forward: string;
}

export interface LeaveRequest {
  id: string;
  employee_id: string;
  company_id: string;
  leave_type_id: string;
  start_date: string;
  end_date: string;
  days: string;
  reason: string | null;
  status: 'pending' | 'approved' | 'rejected' | 'cancelled';
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_notes: string | null;
  attachment_url: string | null;
  attachment_name: string | null;
  created_at: string;
  leave_type_name: string | null;
}

export interface CreateLeaveRequest {
  leave_type_id: string;
  start_date: string;
  end_date: string;
  days: number;
  reason?: string;
  attachment_url?: string;
  attachment_name?: string;
}

export interface UpdateLeaveRequest {
  employee_id?: string;
  leave_type_id?: string;
  start_date?: string;
  end_date?: string;
  days?: number;
  reason?: string;
  attachment_url?: string;
  attachment_name?: string;
}

export interface AdminCreateLeaveRequest extends CreateLeaveRequest {
  employee_id: string;
}

export interface Claim {
  id: string;
  employee_id: string;
  company_id: string;
  title: string;
  description: string | null;
  amount: number;
  category: string | null;
  receipt_url: string | null;
  receipt_file_name: string | null;
  expense_date: string;
  status: 'draft' | 'pending' | 'approved' | 'rejected' | 'processed' | 'cancelled';
  submitted_at: string | null;
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_notes: string | null;
  created_at: string;
  /**
   * The payroll run that reimbursed this claim. `null` until a run pays it —
   * `claims` is the single authority for claim payment, and a claim is
   * outstanding while this is null regardless of how long ago it was approved.
   */
  payroll_run_id: string | null;
}

export interface CreateClaimRequest {
  title: string;
  description?: string;
  amount: number;
  category?: string;
  receipt_url?: string;
  receipt_file_name?: string;
  expense_date: string;
}

export interface UpdateClaimRequest {
  employee_id?: string;
  title?: string;
  description?: string;
  amount?: number;
  category?: string;
  receipt_url?: string;
  receipt_file_name?: string;
  expense_date?: string;
}

export interface AdminCreateClaimRequest extends CreateClaimRequest {
  employee_id: string;
}

export interface MyPayslip {
  id: string;
  payroll_run_id: string;
  period_year: number;
  period_month: number;
  period_start: string;
  period_end: string;
  pay_date: string;
  basic_salary: number;
  gross_salary: number;
  total_allowances: number;
  total_overtime: number;
  total_bonus: number;
  total_commission: number;
  total_claims: number;
  epf_employee: number;
  epf_employer: number;
  socso_employee: number;
  socso_employer: number;
  eis_employee: number;
  eis_employer: number;
  pcb_amount: number;
  zakat_amount: number;
  ptptn_amount: number;
  tabung_haji_amount: number;
  total_loan_deductions: number;
  total_other_deductions: number;
  unpaid_leave_deduction: number;
  total_deductions: number;
  net_salary: number;
  employer_cost: number;
  ytd_gross: number;
  ytd_epf_employee: number;
  ytd_pcb: number;
  ytd_socso_employee: number;
  ytd_eis_employee: number;
  ytd_zakat: number;
  ytd_net: number;
}

// Calendar
export interface Holiday {
  id: string;
  company_id: string;
  name: string;
  date: string;
  holiday_type: 'public_holiday' | 'company_holiday' | 'replacement_leave' | 'state_holiday';
  description: string | null;
  is_recurring: boolean;
  state: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateHolidayRequest {
  name: string;
  date: string;
  holiday_type?: string;
  description?: string;
  is_recurring?: boolean;
  state?: string;
}

export interface UpdateHolidayRequest {
  name?: string;
  date?: string;
  holiday_type?: string;
  description?: string;
  is_recurring?: boolean;
  state?: string;
}

export interface WorkingDayConfig {
  id: string;
  company_id: string;
  day_of_week: number;
  is_working_day: boolean;
  created_at: string;
  updated_at: string;
}

export interface UpdateWorkingDaysRequest {
  days: { day_of_week: number; is_working_day: boolean }[];
}

export interface MonthCalendar {
  year: number;
  month: number;
  working_days: number;
  holidays: Holiday[];
  working_day_config: WorkingDayConfig[];
}

// Teams
export interface Team {
  id: string;
  company_id: string;
  name: string;
  description: string | null;
  tag: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
  created_by: string | null;
  updated_by: string | null;
}

export interface TeamWithCount extends Omit<Team, 'created_by' | 'updated_by'> {
  member_count: number | null;
}

export interface TeamMember {
  id: string;
  team_id: string;
  employee_id: string;
  role: string;
  joined_at: string;
  employee_name: string | null;
  employee_number: string | null;
  department: string | null;
  designation: string | null;
}

export interface CreateTeamRequest {
  name: string;
  description?: string;
  tag?: string;
}

export interface UpdateTeamRequest {
  name?: string;
  description?: string;
  tag?: string;
  is_active?: boolean;
}

export interface AddTeamMemberRequest {
  employee_id: string;
  role?: string;
}

// Overtime
export interface OvertimeApplication {
  id: string;
  employee_id: string;
  company_id: string;
  ot_date: string;
  start_time: string;
  end_time: string;
  hours: string;
  ot_type: 'normal' | 'rest_day' | 'public_holiday';
  reason: string | null;
  status: string;
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_notes: string | null;
  created_at: string;
  updated_at: string;
  payroll_run_id?: string | null;
}

export interface OvertimeWithEmployee extends OvertimeApplication {
  employee_name: string | null;
  employee_number: string | null;
}

export interface CreateOvertimeRequest {
  ot_date: string;
  start_time: string;
  end_time: string;
  hours: number;
  ot_type?: 'normal' | 'rest_day' | 'public_holiday';
  reason?: string;
}

export interface UpdateOvertimeRequest {
  employee_id?: string;
  ot_date?: string;
  start_time?: string;
  end_time?: string;
  hours?: number;
  ot_type?: 'normal' | 'rest_day' | 'public_holiday';
  reason?: string;
}

export interface AdminCreateOvertimeRequest extends CreateOvertimeRequest {
  employee_id: string;
}

export interface TeamLeaveEntry {
  id: string;
  employee_id: string;
  employee_name: string;
  department: string | null;
  leave_type_name: string;
  start_date: string;
  end_date: string;
  days: string;
  status: string;
}

// Email / Letters
export type LetterType = 'welcome' | 'offer' | 'appointment' | 'warning' | 'termination' | 'promotion' | 'general';

export interface EmailTemplate {
  id: string;
  company_id: string;
  name: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
  is_active: boolean | null;
  created_at: string;
  updated_at: string;
}

export interface CreateEmailTemplateRequest {
  name: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
}

export interface UpdateEmailTemplateRequest {
  name?: string;
  subject?: string;
  body_html?: string;
  is_active?: boolean;
}

// Mirrors the backend `EmailLogSummary`. `body_html` is deliberately absent:
// the welcome letter's body contains the account's initial password, and
// nothing in the app renders a stored body.
export interface EmailLog {
  id: string;
  company_id: string;
  employee_id: string | null;
  template_id: string | null;
  letter_type: string;
  recipient_email: string;
  recipient_name: string | null;
  subject: string;
  status: 'pending' | 'sent' | 'failed';
  error_message: string | null;
  sent_at: string | null;
  created_at: string;
  created_by: string | null;
}

export interface SendLetterRequest {
  employee_id?: string;
  recipient_email?: string;
  recipient_name?: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
  template_id?: string;
}

export interface PreviewLetterRequest {
  employee_id?: string;
  recipient_email?: string;
  recipient_name?: string;
  subject: string;
  body_html: string;
}

export interface PreviewLetterResponse {
  subject: string;
  body_html: string;
  recipient_email: string;
  recipient_name: string;
}

// ─── Employee Import ───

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
}

// ─── Audit Trail ───

export interface AuditLog {
  id: string;
  company_id?: string;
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

// ─── EA Form ───

export interface EaEmployeeSummary {
  employee_id: string;
  employee_name: string;
  employee_number: string;
  ic_number: string | null;
  ytd_gross: number;
  months_worked: number;
}

// ─── Backup / Data Migration ───

export interface ImportResult {
  new_company_id: string;
  new_company_name: string;
  is_overwrite: boolean;
  records_imported: Record<string, number>;
  warnings: string[];
}

// ─── Payroll overview (GET /payroll/overview) ───

export interface PayrollStatusCount {
  status: string;
  count: number;
}

export interface ActionEmployeeRef {
  employee_id: string;
  employee_number: string;
  employee_name: string;
}

export interface PayrollActionItem {
  code: string;
  severity: 'blocking' | 'warning' | 'info' | string;
  count: number;
  message: string;
  detail?: string;
  link: string | null;
  employees: ActionEmployeeRef[];
}

export interface PayrollPeriodTotals {
  period_year: number;
  period_month: number;
  run_count: number;
  employee_count: number;
  total_gross: number;
  total_net: number;
  total_employer_cost: number;
  total_epf_employee: number;
  total_epf_employer: number;
  total_socso_employee: number;
  total_socso_employer: number;
  total_eis_employee: number;
  total_eis_employer: number;
  total_pcb: number;
  total_zakat: number;
  total_overtime: number;
  total_deductions: number;
}

export interface PayrollPeriodVariance {
  period_year: number;
  period_month: number;
  previous_period_year: number;
  previous_period_month: number;
  gross_delta: number;
  /// Decimal serializes as a string (serde-with-str); null when the base is 0.
  gross_change_pct: string | null;
  net_delta: number;
  net_change_pct: string | null;
  employer_cost_delta: number;
  headcount_delta: number;
}

export interface DepartmentPayrollRow {
  department: string | null;
  employee_count: number;
  total_gross: number;
  total_net: number;
  total_employer_cost: number;
}

export interface PayrollOverview {
  generated_at: string;
  current_period: PayrollPeriodTotals | null;
  variance: PayrollPeriodVariance | null;
  pipeline: PayrollStatusCount[];
  trend: PayrollPeriodTotals[];
  departments: DepartmentPayrollRow[];
  recent_runs: PayrollRun[];
  action_queue: PayrollActionItem[];
}

// ─── Journal preview (GET /payroll/runs/:id/journal-preview) ───

export interface JournalLine {
  side: 'debit' | 'credit' | string;
  account_code: string;
  account_name: string;
  department: string | null;
  amount: number;
  memo: string | null;
}

export interface JournalPreview {
  payroll_run_id: string;
  period_year: number;
  period_month: number;
  lines: JournalLine[];
  total_debits: number;
  total_credits: number;
  balanced: boolean;
  notes: string[];
}

// ─── Background jobs (POST /payroll/run, /employees/import/confirm → 202) ───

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

// ─── Workspace Dashboard (GET /dashboard/summary) ───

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

// ─── December 2026 Launch: Opening Balances, TP1, CP38, External Import, Form E ───

export interface OpeningControlTotals {
  gross: number;
  taxable_gross: number;
  pcb: number;
  epf_employee: number;
  epf_employer?: number;
  socso_employee: number;
  socso_employer?: number;
  eis_employee: number;
  eis_employer?: number;
  lindung_24h_employee?: number;
  cp38?: number;
  zakat?: number;
}

export interface OpeningBalanceBatch {
  id: string;
  company_id: string;
  tax_year: number;
  as_of_month: number;
  source_system: string;
  source_filename: string | null;
  source_sha256: string;
  status: 'draft' | 'reconciled' | 'superseded' | string;
  employee_count: number;
  control_total_gross: number;
  control_total_taxable_gross: number;
  control_total_pcb: number;
  control_total_epf_employee: number;
  control_total_epf_employer: number;
  control_total_socso_employee: number;
  control_total_socso_employer: number;
  control_total_eis_employee: number;
  control_total_eis_employer: number;
  control_total_lindung_24h_employee: number;
  control_total_cp38: number;
  control_total_zakat: number;
  notes: string | null;
  imported_by: string;
  imported_at: string;
  reconciled_by: string | null;
  reconciled_at: string | null;
  reconciliation_notes: string | null;
  created_at: string;
  updated_at: string;
}

export interface EmployeeOpeningBalanceView {
  id: string;
  batch_id: string;
  company_id: string;
  employee_id: string;
  employee_number: string;
  employee_name: string;
  tax_year: number;
  as_of_month: number;
  months_worked: number;
  basic_ytd: number;
  allowances_ytd: number;
  bonus_ytd: number;
  commission_ytd: number;
  overtime_ytd: number;
  unpaid_leave_ytd: number;
  non_taxable_ytd: number;
  gross_ytd: number;
  taxable_gross_ytd: number;
  epf_employee_ytd: number;
  epf_employer_ytd: number;
  socso_employee_ytd: number;
  socso_employer_ytd: number;
  eis_employee_ytd: number;
  eis_employer_ytd: number;
  lindung_24h_employee_ytd: number;
  pcb_ytd: number;
  cp38_ytd: number;
  zakat_ytd: number;
  net_ytd: number;
  tp1_relief_ytd: number;
  source_reference: string | null;
  raw_source_json: unknown;
  created_at: string;
}

export interface OpeningBalanceBatchDetail {
  batch: OpeningBalanceBatch;
  rows: EmployeeOpeningBalanceView[];
}

export interface ImportOpeningBalanceBatchRequest {
  tax_year: number;
  as_of_month: number;
  source_system: string;
  source_filename?: string;
  source_sha256?: string;
  control_totals: OpeningControlTotals;
  notes?: string;
  rows: Record<string, unknown>[];
}

export interface Tp1ClaimRecord {
  id: string;
  company_id: string;
  employee_id: string;
  tax_year: number;
  claim_month: number;
  relief_code: string;
  amount_sen: number;
  description: string | null;
  source_reference: string | null;
  created_by: string | null;
  created_at: string;
}

export interface CreateTp1ClaimRequest {
  tax_year: number;
  claim_month: number;
  relief_code: string;
  amount_sen: number;
  description?: string;
  source_reference?: string;
}

export interface Cp38DirectiveRecord {
  id: string;
  company_id: string;
  employee_id: string;
  tax_year: number;
  directive_reference: string;
  monthly_amount: number;
  start_month: number;
  end_month: number;
  is_active: boolean;
  notes: string | null;
  created_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateCp38DirectiveRequest {
  tax_year: number;
  directive_reference: string;
  monthly_amount: number;
  start_month: number;
  end_month: number;
  notes?: string;
}

export interface ExternalPayrollItemInput {
  employee_id: string;
  basic_salary: number;
  gross_salary: number;
  taxable_gross?: number;
  total_allowances?: number;
  total_overtime?: number;
  total_bonus?: number;
  total_commission?: number;
  total_claims?: number;
  epf_employee: number;
  epf_employer: number;
  socso_employee: number;
  socso_employer: number;
  eis_employee: number;
  eis_employer: number;
  lindung_24h_employee?: number;
  pcb_amount: number;
  cp38_amount?: number;
  zakat_amount?: number;
  ptptn_amount?: number;
  tabung_haji_amount?: number;
  total_other_deductions?: number;
  total_deductions: number;
  net_salary: number;
  employer_cost?: number;
}

export interface ImportExternalPayrollRequest {
  payroll_group_id: string;
  period_year: number;
  period_month: number;
  pay_date?: string;
  tax_year?: number;
  contribution_year?: number;
  contribution_month?: number;
  external_source_system: string;
  external_source_sha256?: string;
  external_review_notes?: string;
  notes?: string;
  items: ExternalPayrollItemInput[];
}

export interface ParallelValidateEmployeeDiff {
  employee_id: string;
  employee_number: string;
  employee_name: string;
  stored_gross: number;
  preview_gross: number;
  stored_epf_employee: number;
  preview_epf_employee: number;
  stored_socso_employee: number;
  preview_socso_employee: number;
  stored_eis_employee: number;
  preview_eis_employee: number;
  stored_lindung_24h_employee: number;
  preview_lindung_24h_employee: number;
  stored_pcb: number;
  preview_pcb: number;
  stored_cp38: number;
  preview_cp38: number;
  stored_net: number;
  preview_net: number;
  max_abs_diff_sen: number;
  note: string | null;
}

export interface ParallelValidatePayrollResponse {
  payroll_run_id: string;
  period_year: number;
  period_month: number;
  tax_year: number;
  calculation_mode: string;
  can_compare: boolean;
  blocking: PayrollDiagnostic[];
  warnings: PayrollDiagnostic[];
  matched_employees: number;
  mismatched_employees: number;
  total_net_diff_sen: number;
  total_pcb_diff_sen: number;
  diffs: ParallelValidateEmployeeDiff[];
}

export interface FormERow {
  employee_id: string;
  employee_number: string;
  employee_name: string;
  ic_number: string | null;
  passport_number: string | null;
  tax_identification_number: string | null;
  gross_remuneration: number;
  epf_employee: number;
  pcb_amount: number;
  cp38_amount: number;
  zakat_amount: number;
  months_worked: number;
}

export interface FormESummary {
  tax_year: number;
  employer_name: string;
  employer_tax_number: string | null;
  employer_registration_number: string | null;
  total_employees: number;
  total_gross_remuneration: number;
  total_epf_employee: number;
  total_pcb: number;
  total_cp38: number;
  total_zakat: number;
  rows: FormERow[];
}
