export interface LeaveTenureTier {
  min_years: number;
  days: string | number;
}

export type LeaveCountMode = 'working_days' | 'calendar_days';
export type HalfDaySession = 'am' | 'pm';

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
  count_mode?: LeaveCountMode;
  prorate_mid_year?: boolean;
  requires_attachment?: boolean;
  tenure_tiers?: LeaveTenureTier[] | null;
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
  available_carried_forward?: string;
  carry_forward_expires_at?: string | null;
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
  half_day_session?: HalfDaySession | null;
  year_allocations?: { year: number; days: string }[] | null;
  current_approval_level?: number;
  required_approval_levels?: number;
  level1_reviewed_by?: string | null;
  level1_reviewed_at?: string | null;
  level1_review_notes?: string | null;
}

export interface CreateLeaveRequest {
  leave_type_id: string;
  start_date: string;
  end_date: string;
  days: number;
  reason?: string;
  attachment_url?: string;
  attachment_name?: string;
  half_day_session?: HalfDaySession;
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
  half_day_session?: HalfDaySession;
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
  current_approval_level?: number;
  required_approval_levels?: number;
  level1_reviewed_by?: string | null;
  level1_reviewed_at?: string | null;
  level1_review_notes?: string | null;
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
  current_approval_level?: number;
  required_approval_levels?: number;
  level1_reviewed_by?: string | null;
  level1_reviewed_at?: string | null;
  level1_review_notes?: string | null;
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
