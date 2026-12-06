import api from './client';
import type {
  AdminCreateClaimRequest,
  AdminCreateLeaveRequest,
  AdminCreateOvertimeRequest,
  Claim,
  LeaveRequest,
  OvertimeApplication,
  OvertimeWithEmployee,
  PaginatedResponse,
  UpdateClaimRequest,
  UpdateLeaveRequest,
  UpdateOvertimeRequest,
} from '@/types';

/** Paging for the approval inboxes. Omitted values fall back to the API defaults. */
export interface ApprovalListParams {
  status?: string;
  scope?: 'team' | 'all';
  search?: string;
  department?: string;
  date_from?: string;
  date_to?: string;
  item_type?: string;
  page?: number;
  per_page?: number;
}

export interface BulkApprovalRequest {
  ids: string[];
  action: 'approve' | 'reject';
  notes?: string;
}

export interface BulkApprovalError {
  id: string;
  error: string;
}

export interface BulkApprovalResponse {
  succeeded: string[];
  failed: BulkApprovalError[];
}

export interface LeaveRequestWithEmployee extends LeaveRequest {
  employee_name: string | null;
  employee_number: string | null;
}

export interface ClaimWithEmployee extends Claim {
  employee_name: string | null;
  employee_number: string | null;
}

export type { OvertimeWithEmployee };

export interface OvertimeWithEmployeeResult {
  overtime: OvertimeWithEmployee;
}

export interface PendingApprovalCounts {
  pending_leave: number;
  pending_claims: number;
  pending_overtime: number;
  total: number;
}

export const getPendingApprovalCounts = () =>
  api.get<PendingApprovalCounts>('/approvals/pending-count').then(r => r.data);

export const getLeaveRequests = (params: ApprovalListParams = {}) =>
  api
    .get<PaginatedResponse<LeaveRequestWithEmployee>>('/approvals/leave', { params })
    .then(r => r.data);

export const createLeaveRequest = (req: AdminCreateLeaveRequest) =>
  api.post<LeaveRequest>('/approvals/leave', req).then(r => r.data);

export const updateLeaveRequest = (id: string, req: UpdateLeaveRequest) =>
  api.put<LeaveRequest>(`/approvals/leave/${id}`, req).then(r => r.data);

export const deleteLeaveRequest = (id: string) =>
  api.delete(`/approvals/leave/${id}`).then(r => r.data);

export const cancelLeaveRequest = (id: string) =>
  api.put(`/approvals/leave/${id}/cancel`).then(r => r.data);

export const approveLeave = (id: string, notes?: string) =>
  api.put(`/approvals/leave/${id}/approve`, { notes }).then(r => r.data);

export const rejectLeave = (id: string, notes?: string) =>
  api.put(`/approvals/leave/${id}/reject`, { notes }).then(r => r.data);

export const getClaims = (params: ApprovalListParams = {}) =>
  api.get<PaginatedResponse<ClaimWithEmployee>>('/approvals/claims', { params }).then(r => r.data);

export const createClaim = (req: AdminCreateClaimRequest) =>
  api.post<Claim>('/approvals/claims', req).then(r => r.data);

export const updateClaim = (id: string, req: UpdateClaimRequest) =>
  api.put<ClaimWithEmployee>(`/approvals/claims/${id}`, req).then(r => r.data);

export const deleteClaim = (id: string) =>
  api.delete(`/approvals/claims/${id}`).then(r => r.data);

export const cancelClaim = (id: string) =>
  api.put(`/approvals/claims/${id}/cancel`).then(r => r.data);

export const approveClaim = (id: string, notes?: string) =>
  api.put(`/approvals/claims/${id}/approve`, { notes }).then(r => r.data);

export const rejectClaim = (id: string, notes?: string) =>
  api.put(`/approvals/claims/${id}/reject`, { notes }).then(r => r.data);

// Overtime
export const getOvertimeRequests = (params: ApprovalListParams = {}) =>
  api
    .get<PaginatedResponse<OvertimeWithEmployee>>('/approvals/overtime', { params })
    .then(r => r.data);

export const createOvertimeRequest = (req: AdminCreateOvertimeRequest) =>
  api.post<OvertimeApplication>('/approvals/overtime', req).then(r => r.data);

export const updateOvertimeRequest = (id: string, req: UpdateOvertimeRequest) =>
  api.put<OvertimeWithEmployee>(`/approvals/overtime/${id}`, req).then(r => r.data);

export const deleteOvertimeRequest = (id: string) =>
  api.delete(`/approvals/overtime/${id}`).then(r => r.data);

export const cancelOvertimeRequest = (id: string) =>
  api.put(`/approvals/overtime/${id}/cancel`).then(r => r.data);

export const approveOvertime = (id: string, notes?: string) =>
  api.put(`/approvals/overtime/${id}/approve`, { notes }).then(r => r.data);

export const rejectOvertime = (id: string, notes?: string) =>
  api.put(`/approvals/overtime/${id}/reject`, { notes }).then(r => r.data);

export const bulkActionApprovals = (
  tab: 'leave' | 'claims' | 'overtime',
  req: BulkApprovalRequest,
) => {
  const path =
    tab === 'leave'
      ? '/approvals/leave/bulk-action'
      : tab === 'claims'
        ? '/approvals/claims/bulk-action'
        : '/approvals/overtime/bulk-action';
  return api.post<BulkApprovalResponse>(path, req).then(r => r.data);
};

// ─── Multi-Level Approval Rules ───

export interface ApprovalRule {
  id: string;
  company_id: string;
  entity_type: 'leave' | 'claim' | 'overtime' | string;
  min_amount_sen: number;
  min_days: string;
  required_levels: number;
  escalate_role: string | null;
  is_active: boolean;
  created_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateApprovalRuleRequest {
  entity_type: 'leave' | 'claim' | 'overtime';
  min_amount_sen?: number;
  min_days?: number;
  required_levels: number;
  escalate_role?: string | null;
  is_active?: boolean;
}

export interface UpdateApprovalRuleRequest {
  min_amount_sen?: number;
  min_days?: number;
  required_levels?: number;
  escalate_role?: string | null;
  is_active?: boolean;
}

export const listApprovalRules = () =>
  api.get<ApprovalRule[]>('/approvals/rules').then(r => r.data);

export const createApprovalRule = (req: CreateApprovalRuleRequest) =>
  api.post<ApprovalRule>('/approvals/rules', req).then(r => r.data);

export const updateApprovalRule = (id: string, req: UpdateApprovalRuleRequest) =>
  api.put<ApprovalRule>(`/approvals/rules/${id}`, req).then(r => r.data);

export const deleteApprovalRule = (id: string) =>
  api.delete(`/approvals/rules/${id}`).then(r => r.data);

// ─── Out-of-Office Approval Delegations ───

export interface ApprovalDelegation {
  id: string;
  company_id: string;
  delegator_user_id: string;
  delegate_user_id: string;
  scope: 'all' | 'leave' | 'claim' | 'overtime' | string;
  starts_at: string;
  ends_at: string;
  reason: string | null;
  is_active: boolean;
  created_by: string | null;
  created_at: string;
  updated_at: string;
  delegator_name: string | null;
  delegate_name: string | null;
}

export interface CreateApprovalDelegationRequest {
  delegator_user_id?: string;
  delegate_user_id: string;
  scope?: 'all' | 'leave' | 'claim' | 'overtime';
  starts_at: string;
  ends_at: string;
  reason?: string;
}

export const listApprovalDelegations = () =>
  api.get<ApprovalDelegation[]>('/approvals/delegations').then(r => r.data);

export const createApprovalDelegation = (req: CreateApprovalDelegationRequest) =>
  api.post<ApprovalDelegation>('/approvals/delegations', req).then(r => r.data);

export const deleteApprovalDelegation = (id: string) =>
  api.delete(`/approvals/delegations/${id}`).then(r => r.data);

// ─── Four-Eyes Pending Salary Changes ───

export interface PendingSalaryChange {
  id: string;
  employee_id: string;
  employee_name: string;
  employee_number: string;
  department: string | null;
  old_salary: number;
  new_salary: number;
  effective_date: string;
  change_type: string;
  reason: string | null;
  notes: string | null;
  approval_status: string;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
}

export const listPendingSalaryChanges = () =>
  api.get<PendingSalaryChange[]>('/approvals/salary-changes').then(r => r.data);

export const approveSalaryChange = (id: string, notes?: string) =>
  api.post(`/approvals/salary-changes/${id}/approve`, notes ? { notes } : {}).then(r => r.data);

export const rejectSalaryChange = (id: string, notes?: string) =>
  api.post(`/approvals/salary-changes/${id}/reject`, notes ? { notes } : {}).then(r => r.data);

// ─── ESS Profile / Bank / Tax-Relief Change Requests ───

export type EmployeeChangeRequestType = 'bank_account' | 'contact_details' | 'tax_relief';

export interface EmployeeChangeRequest {
  id: string;
  company_id: string;
  employee_id: string;
  requested_by: string;
  request_type: EmployeeChangeRequestType | string;
  payload: Record<string, unknown>;
  reason: string | null;
  status: 'pending' | 'approved' | 'rejected' | 'cancelled' | string;
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_notes: string | null;
  created_at: string;
  updated_at: string;
  employee_name: string | null;
  employee_number: string | null;
}

export interface CreateEmployeeChangeRequest {
  request_type: EmployeeChangeRequestType;
  payload: Record<string, unknown>;
  reason?: string;
}

export const listProfileChangeRequests = (status?: string) =>
  api
    .get<EmployeeChangeRequest[]>('/approvals/profile-changes', {
      params: status ? { status } : undefined,
    })
    .then(r => r.data);

export const approveProfileChangeRequest = (id: string, notes?: string) =>
  api
    .post<EmployeeChangeRequest>(`/approvals/profile-changes/${id}/approve`, notes ? { notes } : {})
    .then(r => r.data);

export const rejectProfileChangeRequest = (id: string, notes?: string) =>
  api
    .post<EmployeeChangeRequest>(`/approvals/profile-changes/${id}/reject`, notes ? { notes } : {})
    .then(r => r.data);
