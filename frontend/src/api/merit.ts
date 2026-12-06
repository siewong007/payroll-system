import api from './client';
import { triggerBlobDownload } from '@/lib/download';

export interface MeritItem {
  id: string;
  company_id: string;
  department: string;
  polarity: 'merit' | 'demerit';
  name: string;
  score_mode: 'fixed' | 'per_minute';
  points: number;
  guidance: string | null;
  template_key: string | null;
  sort_order: number;
  is_active: boolean;
}

export interface MeritEntry {
  id: string;
  employee_id: string;
  item_id: string;
  occurred_on: string;
  quantity: number;
  points_applied: number;
  note: string | null;
  item_name: string;
  polarity: 'merit' | 'demerit';
  score_mode: 'fixed' | 'per_minute';
  department: string;
  employee_name: string;
  employee_number: string;
}

export interface MeritScore {
  employee_id: string;
  employee_number: string;
  full_name: string;
  department: string | null;
  merit_points: number;
  demerit_points: number;
  score: number;
  band: 'excellent' | 'very_good' | 'good' | 'satisfactory' | 'needs_improvement';
}

export interface MeritMonth {
  month: string;
  base_score: number;
  rows: MeritScore[];
}

export interface MeritItemInput {
  department: string;
  polarity: 'merit' | 'demerit';
  name: string;
  score_mode: 'fixed' | 'per_minute';
  points: number;
  guidance?: string | null;
  is_active?: boolean;
}

export async function getMeritItems(activeOnly = false): Promise<MeritItem[]> {
  const { data } = await api.get<MeritItem[]>('/merit/items', {
    params: { active_only: activeOnly },
  });
  return data;
}

export async function createMeritItem(body: MeritItemInput): Promise<MeritItem> {
  const { data } = await api.post<MeritItem>('/merit/items', body);
  return data;
}

export async function updateMeritItem(id: string, body: MeritItemInput & { is_active: boolean }): Promise<MeritItem> {
  const { data } = await api.put<MeritItem>(`/merit/items/${id}`, body);
  return data;
}

export async function removeMeritItem(id: string): Promise<{ deleted: boolean; deactivated: boolean }> {
  const { data } = await api.delete(`/merit/items/${id}`);
  return data;
}

export async function applyMeritTemplate(): Promise<{ items: number }> {
  const { data } = await api.post('/merit/template');
  return data;
}

export async function getMeritSummary(month: string, department?: string): Promise<MeritMonth> {
  const { data } = await api.get<MeritMonth>('/merit/summary', {
    params: { month, department: department || undefined },
  });
  return data;
}

export async function getMeritEntries(month: string, employeeId: string): Promise<MeritEntry[]> {
  const { data } = await api.get<MeritEntry[]>('/merit/entries', {
    params: { month, employee_id: employeeId },
  });
  return data;
}

export async function recordMeritEntry(body: {
  employee_id: string;
  item_id: string;
  occurred_on: string;
  quantity?: number;
  note?: string;
}): Promise<MeritEntry> {
  const { data } = await api.post<MeritEntry>('/merit/entries', body);
  return data;
}

export interface BulkRecordMeritEntriesResponse {
  created: MeritEntry[];
  skipped_duplicates: number;
}

export async function bulkRecordMeritEntries(
  entries: Array<{
    employee_id: string;
    item_id: string;
    occurred_on: string;
    quantity?: number;
    note?: string;
  }>,
): Promise<BulkRecordMeritEntriesResponse> {
  const { data } = await api.post<BulkRecordMeritEntriesResponse>('/merit/entries/bulk', {
    entries,
  });
  return data;
}

export async function deleteMeritEntry(id: string): Promise<void> {
  await api.delete(`/merit/entries/${id}`);
}

export interface MeritLateSuggestion {
  employee_id: string;
  employee_number: string;
  full_name: string;
  department: string | null;
  occurred_on: string;
  check_in_at: string;
  late_minutes: number;
  already_recorded: boolean;
  suggested_item_id: string | null;
  suggested_points: number | null;
}

export async function exportMeritCsv(month: string, department?: string): Promise<void> {
  const res = await api.get('/merit/export', {
    params: { month, department: department || undefined },
    responseType: 'blob',
  });
  const contentDisposition = res.headers['content-disposition'] || '';
  const match = contentDisposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `Merit_Summary_${month}.csv`;
  triggerBlobDownload(res.data, filename);
}

export async function getMeritLateSuggestions(month: string): Promise<MeritLateSuggestion[]> {
  const { data } = await api.get<MeritLateSuggestion[]>('/merit/late-suggestions', {
    params: { month },
  });
  return data;
}
