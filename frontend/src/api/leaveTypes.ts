import api from './client';
import type { LeaveType } from '@/types';

export interface CreateLeaveTypeRequest {
  name: string;
  description?: string;
  default_days: string;
  is_paid: boolean;
  max_carry_forward?: string;
  carry_forward_expiry_months?: number;
}

export interface UpdateLeaveTypeRequest {
  name?: string;
  description?: string;
  clear_description?: boolean;
  default_days?: string;
  is_paid?: boolean;
  is_active?: boolean;
  max_carry_forward?: string;
  carry_forward_expiry_months?: number;
}

export interface DeleteLeaveTypeOutcome {
  deleted: boolean;
  deactivated: boolean;
}

export async function getLeaveTypes(includeInactive = false): Promise<LeaveType[]> {
  const { data } = await api.get<LeaveType[]>('/leave-types', {
    params: includeInactive ? { include_inactive: true } : undefined,
  });
  return data;
}

export async function createLeaveType(req: CreateLeaveTypeRequest): Promise<LeaveType> {
  const { data } = await api.post<LeaveType>('/leave-types', req);
  return data;
}

export async function updateLeaveType(
  id: string,
  req: UpdateLeaveTypeRequest,
): Promise<LeaveType> {
  const { data } = await api.put<LeaveType>(`/leave-types/${id}`, req);
  return data;
}

export async function deleteLeaveType(id: string): Promise<DeleteLeaveTypeOutcome> {
  const { data } = await api.delete<DeleteLeaveTypeOutcome>(`/leave-types/${id}`);
  return data;
}
