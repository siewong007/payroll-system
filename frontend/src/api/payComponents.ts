import api from './client';
import type {
  CreatePayComponentRequest,
  DeletePayComponentOutcome,
  PayComponent,
  UpdatePayComponentRequest,
} from '@/types';

export async function getPayComponents(params?: {
  category?: 'earning' | 'deduction';
  includeInactive?: boolean;
}): Promise<PayComponent[]> {
  const query: Record<string, string | boolean> = {};
  if (params?.category) {
    query.category = params.category;
  }
  if (params?.includeInactive) {
    query.include_inactive = true;
  }
  const { data } = await api.get<PayComponent[]>('/pay-components', {
    params: Object.keys(query).length > 0 ? query : undefined,
  });
  return data;
}

export async function createPayComponent(
  req: CreatePayComponentRequest,
): Promise<PayComponent> {
  const { data } = await api.post<PayComponent>('/pay-components', req);
  return data;
}

export async function updatePayComponent(
  id: string,
  req: UpdatePayComponentRequest,
): Promise<PayComponent> {
  const { data } = await api.put<PayComponent>(`/pay-components/${id}`, req);
  return data;
}

export async function deletePayComponent(
  id: string,
): Promise<DeletePayComponentOutcome> {
  const { data } = await api.delete<DeletePayComponentOutcome>(`/pay-components/${id}`);
  return data;
}
