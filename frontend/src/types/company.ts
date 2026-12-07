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
  bank_originator_code: string | null;
  payslip_mask_sensitive: boolean;
  payslip_pdf_password_mode: 'none' | 'ic_last6' | string;
  festive_theme: string;
  festive_motion_enabled: boolean;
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
  bank_originator_code?: string;
  payslip_mask_sensitive?: boolean;
  payslip_pdf_password_mode?: 'none' | 'ic_last6';
  festive_theme?: string;
  festive_motion_enabled?: boolean;
}

export interface ThemeConfigResponse {
  festive_theme: string;
  festive_motion_enabled: boolean;
  effective_festive_theme?: string;
  effective_festive_motion_enabled?: boolean;
  inherits_platform?: boolean;
}

export interface UpdateThemeConfigRequest {
  festive_theme?: string;
  festive_motion_enabled?: boolean;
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
  scope?: 'all' | 'this_year';
  occurrence_year?: number;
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

export interface CalendarLeaveOverlay {
  id: string;
  employee_id: string;
  employee_name: string;
  employee_number: string;
  department: string | null;
  leave_type_name: string;
  start_date: string;
  end_date: string;
  days: number;
  half_day_session: string | null;
}

export interface MonthCalendar {
  year: number;
  month: number;
  working_days: number;
  holidays: Holiday[];
  working_day_config: WorkingDayConfig[];
  leaves?: CalendarLeaveOverlay[];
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
