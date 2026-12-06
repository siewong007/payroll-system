import { triggerBlobDownload } from '@/lib/download';
import {
  assertPdfWasmSupported,
  type EaFormRenderPayload,
  type PayslipRenderPayload,
  type PdfRenderCallOptions,
  renderEaFormPdfInWorker,
  renderPayslipPdfInWorker,
  sanitizePdfFilenameSegment,
} from '@/wasm/pdfClient';
import { runWithFallback } from '@/wasm/workerClient';
import type { CreateEmployeeChangeRequest, EmployeeChangeRequest } from './approvals';
import api from './client';
import type { Document, Employee, LeaveType, LeaveBalance, LeaveRequest, MyPayslip, Holiday, TeamLeaveEntry, Team, OvertimeApplication, CreateOvertimeRequest } from '@/types';

// Profile
export async function getMyProfile(): Promise<Employee> {
  const { data } = await api.get('/portal/profile');
  return data;
}

// Portal Documents (non-confidential company-wide + personal documents)
export async function getMyDocuments(): Promise<Document[]> {
  const { data } = await api.get<Document[]>('/portal/documents');
  return data;
}

// Payslips
export async function getMyPayslips(): Promise<MyPayslip[]> {
  const { data } = await api.get('/portal/payslips');
  return data;
}

// Leave
export async function getLeaveTypes(): Promise<LeaveType[]> {
  const { data } = await api.get('/portal/leave/types');
  return data;
}

export async function getLeaveBalances(year?: number): Promise<LeaveBalance[]> {
  const { data } = await api.get('/portal/leave/balances', { params: { year } });
  return data;
}

export async function getLeaveRequests(): Promise<LeaveRequest[]> {
  const { data } = await api.get('/portal/leave/requests');
  return data;
}

export async function createLeaveRequest(req: {
  leave_type_id: string;
  start_date: string;
  end_date: string;
  days: number;
  reason?: string;
  attachment_url?: string;
  attachment_name?: string;
  half_day_session?: 'am' | 'pm';
}): Promise<LeaveRequest> {
  const { data } = await api.post('/portal/leave/requests', req);
  return data;
}

export async function cancelLeaveRequest(id: string): Promise<void> {
  await api.put(`/portal/leave/requests/${id}/cancel`);
}

export async function deleteLeaveRequest(id: string): Promise<void> {
  await api.delete(`/portal/leave/requests/${id}`);
}

// File Upload
export async function uploadFile(file: File): Promise<{ url: string; file_name: string; size: number }> {
  const formData = new FormData();
  formData.append('file', file);
  const { data } = await api.post('/uploads', formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  });
  return data;
}

// Overtime
export async function getOvertimeApplications(): Promise<OvertimeApplication[]> {
  const { data } = await api.get('/portal/overtime');
  return data;
}

export async function createOvertimeApplication(req: CreateOvertimeRequest): Promise<OvertimeApplication> {
  const { data } = await api.post('/portal/overtime', req);
  return data;
}

export async function cancelOvertimeApplication(id: string): Promise<void> {
  await api.put(`/portal/overtime/${id}/cancel`);
}

export async function deleteOvertimeApplication(id: string): Promise<void> {
  await api.delete(`/portal/overtime/${id}`);
}

// My Teams
export async function getMyTeams(): Promise<Team[]> {
  const { data } = await api.get('/portal/teams');
  return data;
}

// Team Calendar
export async function getTeamCalendar(year?: number, month?: number): Promise<TeamLeaveEntry[]> {
  const { data } = await api.get('/portal/team-calendar', { params: { year, month } });
  return data;
}

// Portal Holidays
export async function getPortalHolidays(year?: number): Promise<Holiday[]> {
  const { data } = await api.get('/portal/holidays', { params: { year } });
  return data;
}

export async function getPortalWorkingDays(
  startDate: string,
  endDate: string,
  leaveTypeId?: string,
): Promise<{ working_days: number }> {
  const { data } = await api.get<{ working_days: number }>('/portal/working-days', {
    params: {
      start_date: startDate,
      end_date: endDate,
      ...(leaveTypeId ? { leave_type_id: leaveTypeId } : {}),
    },
  });
  return data;
}

export async function getPortalWorkingDayConfig(): Promise<
  { day_of_week: number; is_working_day: boolean }[]
> {
  const { data } = await api.get<{ day_of_week: number; is_working_day: boolean }[]>(
    '/portal/working-days',
  );
  return data;
}

// Payslip PDF Download
export async function downloadPayslipPdf(
  payslipId: string,
  opts?: PdfRenderCallOptions,
): Promise<void> {
  await runWithFallback(
    async () => {
      assertPdfWasmSupported();
      const { data } = await api.get<PayslipRenderPayload>(
        `/portal/payslips/${payslipId}/render-data`,
        opts?.signal ? { signal: opts.signal } : undefined,
      );
      const bytes = await renderPayslipPdfInWorker(data, opts);
      triggerBlobDownload(bytes, `payslip_${payslipId}.pdf`, 'application/pdf');
    },
    async () => {
      const res = await api.get(`/portal/payslips/${payslipId}/pdf`, {
        responseType: 'blob',
        ...(opts?.signal ? { signal: opts.signal } : {}),
      });
      triggerBlobDownload(res.data, `payslip_${payslipId}.pdf`, 'application/pdf');
    },
    { domain: 'pdf', op: 'portalPayslipPdf', signal: opts?.signal },
  );
}

// Self-Service EA Form
export async function getMyEaYears(): Promise<number[]> {
  const { data } = await api.get<number[]>('/portal/ea-forms');
  return data;
}

export async function downloadMyEaForm(
  year: number,
  opts?: PdfRenderCallOptions,
): Promise<void> {
  await runWithFallback(
    async () => {
      assertPdfWasmSupported();
      const { data } = await api.get<EaFormRenderPayload>('/portal/ea-form/render-data', {
        params: { year },
        ...(opts?.signal ? { signal: opts.signal } : {}),
      });
      const bytes = await renderEaFormPdfInWorker(data, opts);
      const seg = sanitizePdfFilenameSegment(data.employee_no);
      const filename = seg ? `EA_${year}_${seg}.pdf` : `EA_Form_${year}.pdf`;
      triggerBlobDownload(bytes, filename, 'application/pdf');
    },
    async () => {
      const res = await api.get('/portal/ea-form', {
        params: { year },
        responseType: 'blob',
        ...(opts?.signal ? { signal: opts.signal } : {}),
      });
      const contentDisposition = res.headers['content-disposition'] || '';
      const match = contentDisposition.match(/filename="?([^"]+)"?/);
      const filename = match?.[1] || `EA_Form_${year}.pdf`;
      triggerBlobDownload(res.data, filename, 'application/pdf');
    },
    { domain: 'pdf', op: 'portalEaFormPdf', signal: opts?.signal },
  );
}

// Leave ICS Export
export async function exportLeaveIcs(): Promise<void> {
  const res = await api.get('/portal/leave/export-ics', { responseType: 'blob' });
  triggerBlobDownload(res.data, 'leave_calendar.ics', 'text/calendar;charset=utf-8');
}

// Portal Upcoming Shifts & Shift Calendar (.ics)
export interface PortalShiftDay {
  date: string;
  day_of_week: number;
  mode: 'default' | 'work' | 'off' | 'open';
  start_time: string | null;
  end_time: string | null;
  grace_minutes: number | null;
  unpaid_break_minutes: number | null;
  template_name: string | null;
  off_once: boolean;
  has_date_override: boolean;
  is_holiday: boolean;
  holiday_name: string | null;
  on_leave: boolean;
  leave_type_name: string | null;
  leave_status: string | null;
}

export interface PortalShiftsResponse {
  start_date: string;
  end_date: string;
  timezone: string;
  company_default: {
    start_time: string;
    end_time: string;
    grace_minutes: number;
  } | null;
  days: PortalShiftDay[];
}

export async function getMyShifts(params?: {
  start_date?: string;
  days?: number;
}): Promise<PortalShiftsResponse> {
  const { data } = await api.get<PortalShiftsResponse>('/portal/shifts', { params });
  return data;
}

export async function exportMyShiftsIcs(params?: {
  start_date?: string;
  days?: number;
}): Promise<void> {
  const res = await api.get('/portal/shifts/ics', { params, responseType: 'blob' });
  triggerBlobDownload(res.data, 'my_shifts.ics', 'text/calendar;charset=utf-8');
}

// ─── ESS Profile Change Requests ───

export async function listMyProfileChangeRequests(): Promise<EmployeeChangeRequest[]> {
  const { data } = await api.get<EmployeeChangeRequest[]>('/portal/profile/change-requests');
  return data;
}

export async function createMyProfileChangeRequest(
  req: CreateEmployeeChangeRequest,
): Promise<EmployeeChangeRequest> {
  const { data } = await api.post<EmployeeChangeRequest>('/portal/profile/change-requests', req);
  return data;
}

export async function cancelMyProfileChangeRequest(id: string): Promise<void> {
  await api.delete(`/portal/profile/change-requests/${id}`);
}

// ─── Portal Colleagues & Shift Swaps ───

export interface PortalColleague {
  id: string;
  employee_number: string;
  full_name: string;
  department: string | null;
}

export async function getPortalColleagues(): Promise<PortalColleague[]> {
  const { data } = await api.get<PortalColleague[]>('/portal/colleagues');
  return data;
}

export interface ShiftSwap {
  id: string;
  company_id: string;
  requester_employee_id: string;
  target_employee_id: string;
  requester_work_date: string;
  target_work_date: string;
  reason: string | null;
  status: 'pending_peer' | 'pending_manager' | 'approved' | 'rejected' | 'cancelled' | string;
  peer_responded_by: string | null;
  peer_responded_at: string | null;
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_notes: string | null;
  created_by: string | null;
  created_at: string;
  updated_at: string;
  requester_name: string | null;
  requester_number: string | null;
  target_name: string | null;
  target_number: string | null;
}

export interface CreateShiftSwapRequest {
  target_employee_id: string;
  requester_work_date: string;
  target_work_date: string;
  reason?: string;
}

export interface PeerRespondShiftSwapRequest {
  accept: boolean;
  notes?: string;
}

export async function listMyShiftSwaps(): Promise<ShiftSwap[]> {
  const { data } = await api.get<ShiftSwap[]>('/portal/shift-swaps');
  return data;
}

export async function createShiftSwap(req: CreateShiftSwapRequest): Promise<ShiftSwap> {
  const { data } = await api.post<ShiftSwap>('/portal/shift-swaps', req);
  return data;
}

export async function peerRespondShiftSwap(
  id: string,
  req: PeerRespondShiftSwapRequest,
): Promise<ShiftSwap> {
  const { data } = await api.post<ShiftSwap>(`/portal/shift-swaps/${id}/peer-respond`, req);
  return data;
}

export async function cancelShiftSwap(id: string): Promise<void> {
  await api.post(`/portal/shift-swaps/${id}/cancel`);
}
