import api from './client';

/** `default` = company default schedule, `work` = own shift, `off` = rest day. */
export type ShiftDayMode = 'default' | 'work' | 'off' | 'open';

/** A cell on the roster: a named shift, flexi attendance, a rest day, or the company schedule. */
export type CellChoice =
  { mode: 'open' | 'off' | 'default' } | { mode: 'template'; template: ShiftTemplate };

export interface ShiftTemplate {
  is_open: boolean;
  id: string;
  company_id: string;
  name: string;
  start_time: string; // "HH:MM:SS"
  end_time: string;
  grace_minutes: number;
  created_at: string;
  updated_at: string;
}

export interface ShiftTemplateInput {
  is_open?: boolean;
  name: string;
  start_time: string; // "HH:MM"
  end_time: string;
  grace_minutes?: number;
}

export interface ShiftDay {
  day_of_week: number; // 0 = Sunday
  mode: ShiftDayMode;
  start_time: string | null;
  end_time: string | null;
  grace_minutes: number | null;
  shift_template_id: string | null;
  template_name: string | null;
}

export interface ScheduleVersion {
  effective_from: string; // YYYY-MM-DD
  days: ShiftDay[];
  saved_at: string;
}

export interface CompanyDefaultTiming {
  start_time: string;
  end_time: string;
  grace_minutes: number;
}

export interface EmployeeShiftDetail {
  employee_id: string;
  full_name: string;
  employee_number: string;
  today: string;
  company_default: CompanyDefaultTiming | null;
  current_effective_from: string | null;
  versions: ScheduleVersion[];
}

export interface ShiftDayInput {
  day_of_week: number;
  mode: ShiftDayMode;
  start_time?: string;
  end_time?: string;
  grace_minutes?: number;
  shift_template_id?: string | null;
}

export interface EmployeeShiftOverview {
  employee_id: string;
  full_name: string;
  employee_number: string;
  department: string | null;
  mode: ShiftDayMode;
  start_time: string | null;
  end_time: string | null;
  grace_minutes: number | null;
  template_name: string | null;
  has_own_schedule: boolean;
  current_effective_from: string | null;
  next_effective_from: string | null;
  /** This date only. Later weeks keep the usual weekday. */
  off_once: boolean;
}

export interface ShiftOverviewResponse {
  date: string;
  company_default: CompanyDefaultTiming | null;
  employees: EmployeeShiftOverview[];
}

export function listShiftTemplates(): Promise<ShiftTemplate[]> {
  return api.get('/shift-templates').then((r) => r.data);
}

export function createShiftTemplate(data: ShiftTemplateInput): Promise<ShiftTemplate> {
  return api.post('/shift-templates', data).then((r) => r.data);
}

export function updateShiftTemplate(id: string, data: ShiftTemplateInput): Promise<ShiftTemplate> {
  return api.put(`/shift-templates/${id}`, data).then((r) => r.data);
}

export function deleteShiftTemplate(id: string): Promise<{ deleted: boolean }> {
  return api.delete(`/shift-templates/${id}`).then((r) => r.data);
}

export function getShiftOverview(date?: string): Promise<ShiftOverviewResponse> {
  return api.get('/employee-shifts', { params: date ? { date } : undefined }).then((r) => r.data);
}

export function getEmployeeShifts(employeeId: string): Promise<EmployeeShiftDetail> {
  return api.get(`/employee-shifts/${employeeId}`).then((r) => r.data);
}

export function setShiftOffDays(data: {
  date: string;
  employee_ids: string[];
  off: boolean;
}): Promise<{ date: string; updated: number }> {
  return api.put('/employee-shifts/off-days', data).then((r) => r.data);
}

export function saveEmployeeShifts(
  employeeId: string,
  data: { effective_from: string; days: ShiftDayInput[] },
): Promise<EmployeeShiftDetail> {
  return api.put(`/employee-shifts/${employeeId}`, data).then((r) => r.data);
}

export function deleteEmployeeShiftVersion(
  employeeId: string,
  effectiveFrom: string,
): Promise<EmployeeShiftDetail> {
  return api.delete(`/employee-shifts/${employeeId}/versions/${effectiveFrom}`).then((r) => r.data);
}

/** "HH:MM:SS" → "HH:MM". */
export function hhmm(t: string | null | undefined): string {
  return t ? t.slice(0, 5) : '';
}

/** A shift whose end is not after its start finishes the next day. */
export function isOvernight(
  start: string | null | undefined,
  end: string | null | undefined,
): boolean {
  if (!start || !end) return false;
  return hhmm(end) <= hhmm(start);
}

export interface BulkShiftRequest {
  employee_ids: string[];
  template_id: string;
  effective_from: string;
  weekdays: number[];
}

export interface BulkShiftPreview {
  token: string;
  company_default: CompanyDefaultTiming | null;
  employees: {
    employee_id: string;
    replaces_existing: boolean;
    next_effective_from: string | null;
    changes: { before: ShiftDay; after: ShiftDay }[];
  }[];
}

export async function previewBulkShift(batch: BulkShiftRequest): Promise<BulkShiftPreview> {
  const response = await api.post<BulkShiftPreview>('/employee-shifts/bulk/preview', batch);
  return response.data;
}

export async function publishBulkShift(request: {
  batch: BulkShiftRequest;
  token: string;
  replace_ids: string[];
  exclude_ids: string[];
}): Promise<{ published: number }> {
  const response = await api.post<{ published: number }>('/employee-shifts/bulk/publish', request);
  return response.data;
}

export type RosterImportScope = 'week_only' | 'repeat_weekly';

export interface RosterImportPreview {
  setting_changes: {
    name: string;
    mode: 'work' | 'open';
    start_time: string | null;
    end_time: string | null;
    grace_minutes: number | null;
    created: boolean;
  }[];
  batch: {
    scope: RosterImportScope;
    settings: {
      row: number;
      template_id: string | null;
      name: string;
      mode: string;
      start_time: string | null;
      end_time: string | null;
      grace_minutes: number | null;
    }[];
    effective_from: string;
    rows: { row: number; employee_number: string; weekdays: string[] }[];
  };
  preview: BulkShiftPreview;
  staff: Pick<EmployeeShiftOverview, 'employee_id' | 'employee_number' | 'full_name'>[];
}

export async function downloadRosterTemplate(weekOf: string): Promise<Blob> {
  const { data } = await api.get<Blob>('/employee-shifts/import/template', {
    params: { week_of: weekOf },
    responseType: 'blob',
  });
  return data;
}

export async function previewRosterImport(
  file: File,
  date: string,
  scope: RosterImportScope,
): Promise<RosterImportPreview> {
  const { data } = await api.post<RosterImportPreview>('/employee-shifts/import/preview', file, {
    params: { effective_from: date, scope },
    headers: {
      'Content-Type': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    },
  });
  return data;
}

export async function publishRosterImport(request: {
  batch: RosterImportPreview['batch'];
  token: string;
  replace_ids: string[];
  exclude_ids: string[];
}): Promise<{ published: number }> {
  const { data } = await api.post<{ published: number }>(
    '/employee-shifts/import/publish',
    request,
  );
  return data;
}
