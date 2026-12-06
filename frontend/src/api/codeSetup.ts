import api from './client';
import type {
  CodeGroup,
  CodeItem,
  CreateCodeItemRequest,
  DeleteCodeItemOutcome,
  UpdateCodeItemRequest,
} from '@/types';

export async function getCodeGroups(): Promise<CodeGroup[]> {
  const { data } = await api.get<CodeGroup[]>('/codes/groups');
  return data;
}

export async function getCodeItems(params?: {
  groups?: string[];
  includeInactive?: boolean;
}): Promise<CodeItem[]> {
  const query: Record<string, string | boolean> = {};
  if (params?.groups && params.groups.length > 0) {
    query.groups = params.groups.join(',');
  }
  if (params?.includeInactive) {
    query.include_inactive = true;
  }
  const { data } = await api.get<CodeItem[]>('/codes', {
    params: Object.keys(query).length > 0 ? query : undefined,
  });
  return data;
}

export async function createCodeItem(req: CreateCodeItemRequest): Promise<CodeItem> {
  const { data } = await api.post<CodeItem>('/codes', req);
  return data;
}

export async function updateCodeItem(
  id: string,
  req: UpdateCodeItemRequest,
): Promise<CodeItem> {
  const { data } = await api.put<CodeItem>(`/codes/${id}`, req);
  return data;
}

export async function deleteCodeItem(id: string): Promise<DeleteCodeItemOutcome> {
  const { data } = await api.delete<DeleteCodeItemOutcome>(`/codes/${id}`);
  return data;
}
