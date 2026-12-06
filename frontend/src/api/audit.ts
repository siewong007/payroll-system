import { triggerBlobDownload } from '@/lib/download';
import api from './client';
import type { AuditLog, PaginatedResponse } from '@/types';

export type AuditScope = 'company' | 'platform' | 'all';

export interface AuditLogQuery {
  scope?: AuditScope;
  search?: string;
  entity_type?: string;
  /** Scope to one record's history — "who changed this, and why". */
  entity_id?: string;
  action?: string;
  user_id?: string;
  start_date?: string;
  end_date?: string;
  date_from?: string;
  date_to?: string;
  page?: number;
  per_page?: number;
  cursor_created_at?: string;
  cursor_id?: string;
}

export interface AuditLogsResponse extends PaginatedResponse<AuditLog> {
  next_cursor_created_at?: string | null;
  next_cursor_id?: string | null;
}

export const getAuditLogs = (params: AuditLogQuery) =>
  api.get<AuditLogsResponse>('/audit-logs', { params }).then(r => r.data);

export async function exportAuditLogs(
  params: Omit<AuditLogQuery, 'page' | 'per_page'>,
  format: 'csv' | 'json' = 'csv',
): Promise<void> {
  const res = await api.get('/audit-logs/export', {
    params: { ...params, format },
    responseType: 'blob',
  });
  const disposition = res.headers['content-disposition'] || '';
  const match = disposition.match(/filename="?([^"]+)"?/);
  const filename = match?.[1] || `audit-logs.${format}`;
  triggerBlobDownload(
    res.data,
    filename,
    format === 'json' ? 'application/json;charset=utf-8' : 'text/csv;charset=utf-8',
  );
}

export interface AuditFilterOption {
  value: string;
  label: string;
}

export interface AuditFilterOptions {
  entity_types: AuditFilterOption[];
  actions: AuditFilterOption[];
}

export const getAuditFilterOptions = (scope?: AuditScope) =>
  api
    .get<AuditFilterOptions>('/audit-logs/filters', {
      params: scope && scope !== 'company' ? { scope } : undefined,
    })
    .then((r) => r.data);
