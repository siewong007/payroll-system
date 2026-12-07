export type PayrollRunType =
  | 'regular'
  | 'bonus'
  | 'commission'
  | 'off_cycle'
  | 'final_settlement';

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
  run_type?: PayrollRunType;
  run_sequence?: number;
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
  calculation_mode?: 'engine' | 'external_verified' | string;
  effective_date?: string;
  pay_date?: string;
  tax_year?: number;
  contribution_year?: number;
  contribution_month?: number;
  external_source_system?: string | null;
  external_source_sha256?: string | null;
  external_review_notes?: string | null;
  statutory_rule_sets?: {
    rule_code: string;
    rule_set_id: string;
    dataset_key: string;
    source_version: string | null;
    source_sha256: string | null;
    effective_from: string;
    effective_to: string | null;
  }[];
  overtime_settings?: {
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
  pay_component_id?: string | null;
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
  run_type?: PayrollRunType;
  run_sequence?: number;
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
  run_type?: PayrollRunType;
  employee_ids?: string[];
  pay_date?: string;
  tax_year?: number;
  contribution_year?: number;
  contribution_month?: number;
  notes?: string;
}

export interface PayComponent {
  id: string;
  company_id: string;
  code: string;
  name: string;
  description: string | null;
  category: 'earning' | 'deduction';
  item_type: string;
  subject_to_epf: boolean;
  subject_to_socso: boolean;
  subject_to_eis: boolean;
  subject_to_pcb: boolean;
  subject_to_hrdf: boolean;
  tax_exempt_cap_sen: number | null;
  proration_mode: 'calendar_days' | 'none';
  ea_form_box: string | null;
  gl_account_code: string | null;
  sort_order: number;
  is_system: boolean;
  is_active: boolean;
  created_by: string | null;
  updated_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreatePayComponentRequest {
  code: string;
  name: string;
  description?: string;
  category: 'earning' | 'deduction';
  item_type: string;
  subject_to_epf?: boolean;
  subject_to_socso?: boolean;
  subject_to_eis?: boolean;
  subject_to_pcb?: boolean;
  subject_to_hrdf?: boolean;
  tax_exempt_cap_sen?: number;
  proration_mode?: 'calendar_days' | 'none';
  ea_form_box?: string;
  gl_account_code?: string;
  sort_order?: number;
}

export interface UpdatePayComponentRequest {
  code?: string;
  name?: string;
  description?: string;
  clear_description?: boolean;
  category?: 'earning' | 'deduction';
  item_type?: string;
  subject_to_epf?: boolean;
  subject_to_socso?: boolean;
  subject_to_eis?: boolean;
  subject_to_pcb?: boolean;
  subject_to_hrdf?: boolean;
  tax_exempt_cap_sen?: number;
  clear_tax_exempt_cap?: boolean;
  proration_mode?: 'calendar_days' | 'none';
  ea_form_box?: string;
  clear_ea_form_box?: boolean;
  gl_account_code?: string;
  clear_gl_account_code?: boolean;
  sort_order?: number;
  is_active?: boolean;
}

export interface DeletePayComponentOutcome {
  deleted: boolean;
  deactivated: boolean;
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
  pay_component_id?: string | null;
  created_at: string;
  updated_at: string;
}

export interface PayrollEntryWithEmployee extends PayrollEntry {
  pay_component_code?: string | null;
  pay_component_name?: string | null;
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
  pay_component_id?: string;
}

export type UpdatePayrollEntryRequest = Partial<CreatePayrollEntryRequest> & {
  clear_quantity?: boolean;
  clear_rate?: boolean;
  clear_pay_component?: boolean;
};

export interface UpdatePayrollPcbRequest {
  pcb_amount: number;
}

export interface MyPayslip {
  id: string;
  payroll_run_id: string;
  period_year: number;
  period_month: number;
  tax_year?: number;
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
  lindung_24h_employee?: number;
  pcb_amount: number;
  cp38_amount?: number;
  zakat_amount: number;
  ptptn_amount: number;
  tabung_haji_amount: number;
  total_loan_deductions: number;
  total_other_deductions: number;
  unpaid_leave_deduction: number;
  total_deductions: number;
  net_salary: number;
  employer_cost: number;
  bank_name?: string | null;
  bank_account_number?: string | null;
  ytd_gross: number;
  ytd_epf_employee: number;
  ytd_pcb: number;
  ytd_cp38?: number;
  ytd_socso_employee: number;
  ytd_eis_employee: number;
  ytd_lindung_24h_employee?: number;
  ytd_zakat: number;
  ytd_net: number;
}

export interface EaEmployeeSummary {
  employee_id: string;
  employee_name: string;
  employee_number: string;
  ic_number: string | null;
  ytd_gross: number;
  months_worked: number;
}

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

export interface OpeningTp3Input {
  previous_employer_name?: string;
  previous_income_ytd: number;
  previous_epf_ytd: number;
  previous_pcb_ytd: number;
  previous_socso_ytd: number;
  previous_zakat_ytd?: number;
}

export interface OpeningCp38Input {
  directive_reference: string;
  monthly_amount: number;
  start_month: number;
  end_month: number;
  notes?: string;
}

export interface OpeningLeaveBalanceInput {
  leave_type_code: string;
  entitled_days: string;
  taken_days: string;
  carried_forward?: string;
}

export interface ImportOpeningBalanceRowInput {
  employee_id?: string;
  employee_number?: string;
  months_worked: number;
  basic_ytd?: number;
  allowances_ytd?: number;
  bonus_ytd?: number;
  commission_ytd?: number;
  overtime_ytd?: number;
  unpaid_leave_ytd?: number;
  non_taxable_ytd?: number;
  gross_ytd: number;
  taxable_gross_ytd: number;
  epf_employee_ytd: number;
  epf_employer_ytd?: number;
  socso_employee_ytd: number;
  socso_employer_ytd?: number;
  eis_employee_ytd: number;
  eis_employer_ytd?: number;
  lindung_24h_employee_ytd?: number;
  pcb_ytd: number;
  cp38_ytd?: number;
  zakat_ytd?: number;
  net_ytd: number;
  tp1_relief_ytd?: number;
  source_reference?: string;
  raw_source_json?: unknown;
  tp3?: OpeningTp3Input;
  cp38_directives?: OpeningCp38Input[];
  leave_balances?: OpeningLeaveBalanceInput[];
}

export interface ImportOpeningBalanceBatchRequest {
  tax_year: number;
  as_of_month: number;
  source_system: string;
  source_filename?: string;
  source_sha256?: string;
  control_totals: OpeningControlTotals;
  notes?: string;
  rows: ImportOpeningBalanceRowInput[];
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

export type PaymentFileFormat =
  | 'csv'
  | 'maybank_m2e'
  | 'cimb_bizchannel'
  | 'public_bank'
  | 'rhb_reflex'
  | 'duitnow_bulk';

export type GlExportFormat = 'csv' | 'autocount' | 'sql_accounting' | 'xero';

export interface Tp1CatalogItem {
  code: string;
  label: string;
  annual_cap_sen: number | null;
}

export interface StatutoryPreflightIssue {
  severity: 'error' | 'warning' | string;
  agency: string;
  code: string;
  employee_id: string | null;
  employee_number: string | null;
  employee_name: string | null;
  message: string;
}

export interface StatutoryPreflightReport {
  year: number;
  month: number;
  employee_count: number;
  ready: boolean;
  error_count: number;
  warning_count: number;
  issues: StatutoryPreflightIssue[];
}

export interface Cp22QueueItem {
  form_type: 'CP22' | 'CP22A' | string;
  employee_id: string;
  employee_number: string;
  full_name: string;
  ic_number: string | null;
  tax_identification_number: string | null;
  department: string | null;
  event_date: string;
  filing_deadline: string;
  days_remaining: number;
  overdue: boolean;
}

export interface PayslipEmailDispatchResponse {
  queued: number;
  skipped_no_email: number;
  smtp_disabled: boolean;
}

export interface VarianceRunSummary {
  id: string;
  period_year: number;
  period_month: number;
  run_type: string;
  run_sequence: number;
  status: string;
  pay_date: string;
  employee_count: number;
  total_gross_sen: number;
  total_net_sen: number;
  total_employer_cost_sen: number;
  total_hrdf_sen: number;
}

export interface VarianceTotalsDelta {
  gross_delta_sen: number;
  net_delta_sen: number;
  employer_cost_delta_sen: number;
  hrdf_delta_sen: number;
  headcount_delta: number;
  gross_delta_bps: number | null;
  net_delta_bps: number | null;
  employer_cost_delta_bps: number | null;
}

export interface HeadcountBridge {
  retained_count: number;
  joiner_count: number;
  leaver_count: number;
  joiner_gross_impact_sen: number;
  leaver_gross_impact_sen: number;
  retained_gross_delta_sen: number;
  joiner_net_impact_sen: number;
  leaver_net_impact_sen: number;
  retained_net_delta_sen: number;
  reconciles_gross: boolean;
  reconciles_net: boolean;
}

export interface VarianceDriver {
  key: string;
  label: string;
  category: 'earning' | 'deduction' | 'statutory_er' | 'levy' | string;
  baseline_sen: number;
  current_sen: number;
  delta_sen: number;
  delta_bps: number | null;
}

export interface VarianceAnomaly {
  employee_id: string;
  employee_number: string;
  employee_name: string;
  department: string | null;
  kind:
    | 'net_pay_spike'
    | 'net_pay_drop'
    | 'pcb_jump'
    | 'negative_or_zero_net'
    | 'new_joiner'
    | 'leaver'
    | 'high_overtime'
    | 'unpaid_leave_impact'
    | string;
  severity: 'high' | 'medium' | 'info' | string;
  baseline_sen: number;
  current_sen: number;
  delta_sen: number;
  delta_bps: number | null;
}

export interface EmployeeVarianceRow {
  employee_id: string;
  employee_number: string;
  employee_name: string;
  department: string | null;
  status: 'retained' | 'joiner' | 'leaver' | string;
  baseline_gross_sen: number;
  current_gross_sen: number;
  gross_delta_sen: number;
  baseline_net_sen: number;
  current_net_sen: number;
  net_delta_sen: number;
  net_delta_bps: number | null;
  baseline_pcb_sen: number;
  current_pcb_sen: number;
  pcb_delta_sen: number;
  employer_cost_delta_sen: number;
}

export interface PayrollRunVarianceResponse {
  current_run: VarianceRunSummary;
  baseline_run: VarianceRunSummary | null;
  totals_delta: VarianceTotalsDelta;
  headcount_bridge: HeadcountBridge;
  drivers: VarianceDriver[];
  anomalies: VarianceAnomaly[];
  employee_variances: EmployeeVarianceRow[];
}

export interface CompensationSimulateRequest {
  mode: 'forward' | 'gross_up';
  amount_sen: number;
  employee_id?: string | null;
  monthly_taxable_allowances_sen?: number;
  monthly_non_taxable_allowances_sen?: number;
  bonus_sen?: number;
  commission_sen?: number;
  overtime_sen?: number;
  bik_monthly_sen?: number;
  vola_monthly_sen?: number;
  month?: number;
  tax_year?: number | null;
  age?: number | null;
  residency_status?: string | null;
  epf_category?: string | null;
  is_tax_resident?: boolean | null;
  marital_status?: string | null;
  working_spouse?: boolean | null;
  num_children?: number | null;
  num_children_18_plus_edu?: number | null;
  num_disabled_children?: number | null;
  is_disabled?: boolean | null;
  spouse_disabled?: boolean | null;
  zakat_monthly_sen?: number | null;
  hrdf_applicable?: boolean | null;
  lindung_24h_opted_out?: boolean | null;
  socso_prior_contributor?: boolean | null;
  eis_prior_contributor?: boolean | null;
}

export interface MarginalAnalysis {
  increment_gross_sen: number;
  delta_net_sen: number;
  delta_employer_cost_sen: number;
  marginal_keep_bps: number;
  marginal_employer_multiplier_bps: number;
  epf_bonus_proviso_triggered: boolean;
  nearest_cliff_note: string | null;
}

export interface CompensationSimulateResponse {
  mode: string;
  target_net_sen: number | null;
  solved_basic_salary_sen: number;
  gross_salary_sen: number;
  taxable_gross_sen: number;
  epf_wage_sen: number;
  socso_wage_sen: number;
  eis_wage_sen: number;
  epf_category: string;
  epf_employee_sen: number;
  epf_employer_sen: number;
  socso_employee_sen: number;
  socso_employer_sen: number;
  eis_employee_sen: number;
  eis_employer_sen: number;
  lindung_24h_employee_sen: number;
  pcb_sen: number;
  zakat_sen: number;
  total_employee_deductions_sen: number;
  net_salary_sen: number;
  net_variance_sen: number;
  hrdf_levy_sen: number;
  employer_statutory_sen: number;
  total_employer_cost_sen: number;
  effective_take_home_bps: number;
  effective_tax_bps: number;
  exact_net_achieved: boolean;
  discrete_cliff_detected: boolean;
  marginal: MarginalAnalysis;
}
