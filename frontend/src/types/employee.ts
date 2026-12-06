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
  socso_prior_contributor: boolean;
  eis_prior_contributor: boolean;
  is_tax_resident: boolean;
  is_disabled: boolean;
  spouse_disabled: boolean;
  num_disabled_children: number;
  num_children_18_plus_edu: number;
  bik_monthly_sen: number;
  vola_monthly_sen: number;
  is_muslim: boolean | null;
  zakat_eligible: boolean | null;
  zakat_monthly_amount: number | null;
  ptptn_monthly_amount: number | null;
  tabung_haji_amount: number | null;
  payroll_group_id: string | null;
  manager_id?: string | null;
  salary_group: string | null;
  is_active: boolean | null;
  archived_at: string | null;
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
  socso_prior_contributor?: boolean;
  eis_prior_contributor?: boolean;
  is_tax_resident?: boolean;
  is_disabled?: boolean;
  spouse_disabled?: boolean;
  num_disabled_children?: number;
  num_children_18_plus_edu?: number;
  bik_monthly_sen?: number;
  vola_monthly_sen?: number;
  is_muslim?: boolean;
  zakat_eligible?: boolean;
  zakat_monthly_amount?: number;
  ptptn_monthly_amount?: number;
  tabung_haji_amount?: number;
  payroll_group_id?: string;
  manager_id?: string;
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
  salary_effective_date?: string;
  salary_change_reason?: string;
  salary_change_notes?: string;
  hrdf_contribution?: boolean;
  /** Explicit clear (un-terminate). Omitting `date_resigned` means "keep existing". */
  clear_date_resigned?: boolean;
  /** Explicit clear `epf_category` so EPF reverts to age/residency derivation. */
  clear_epf_category?: boolean;
  clear_payroll_group_id?: boolean;
  clear_manager_id?: boolean;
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

export interface SalaryHistory {
  id: string;
  employee_id: string;
  old_salary: number;
  new_salary: number;
  effective_date: string;
  reason: string | null;
  change_type: string;
  notes: string | null;
  approval_status?: 'approved' | 'pending' | 'rejected' | string;
  approved_by: string | null;
  approved_at: string | null;
  rejected_by?: string | null;
  rejected_at?: string | null;
  review_notes?: string | null;
  created_by: string | null;
  created_at: string;
}

export interface Tp3Record {
  id: string;
  employee_id: string;
  tax_year: number;
  previous_employer_name: string | null;
  previous_income_ytd: number;
  previous_epf_ytd: number;
  previous_pcb_ytd: number;
  previous_socso_ytd: number;
  previous_zakat_ytd: number;
  created_at: string;
  created_by: string | null;
  tp3_id?: never;
}

export interface EmployeeAllowance {
  id: string;
  employee_id: string;
  company_id: string;
  pay_component_id: string | null;
  name: string;
  allowance_type: string;
  amount: number;
  is_taxable: boolean | null;
  is_recurring: boolean | null;
  effective_from: string;
  effective_to: string | null;
  description: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateEmployeeAllowanceRequest {
  pay_component_id?: string;
  name?: string;
  allowance_type?: string;
  amount: number;
  is_taxable?: boolean;
  is_recurring?: boolean;
  effective_from: string;
  effective_to?: string;
  description?: string;
}

export interface UpdateEmployeeAllowanceRequest {
  pay_component_id?: string;
  clear_pay_component_id?: boolean;
  name?: string;
  allowance_type?: string;
  amount?: number;
  is_taxable?: boolean;
  is_recurring?: boolean;
  effective_from?: string;
  effective_to?: string;
  clear_effective_to?: boolean;
  description?: string;
}

export interface CreateTp3Request {
  tax_year: number;
  previous_employer_name?: string;
  previous_income_ytd: number;
  previous_epf_ytd: number;
  previous_pcb_ytd: number;
  previous_socso_ytd: number;
  previous_zakat_ytd?: number;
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

export interface UpdateDocumentRequest {
  title?: string;
  description?: string;
  clear_description?: boolean;
  category_id?: string;
  clear_category_id?: boolean;
  status?: 'active' | 'expired' | 'archived';
  issue_date?: string;
  clear_issue_date?: boolean;
  expiry_date?: string;
  clear_expiry_date?: boolean;
  is_confidential?: boolean;
  tags?: string;
  clear_tags?: boolean;
  file_name?: string;
  file_url?: string;
  file_size?: number;
  mime_type?: string;
}

export interface UpdateDocumentCategoryRequest {
  name?: string;
  description?: string;
  clear_description?: boolean;
  is_active?: boolean;
}

export interface DeleteDocumentCategoryResponse {
  deleted: boolean;
  deactivated: boolean;
}
