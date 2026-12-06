import api from './client';
import type {
  Document,
  PaginatedResponse,
  CreateDocumentRequest,
  UpdateDocumentRequest,
  DocumentCategory,
  UpdateDocumentCategoryRequest,
  DeleteDocumentCategoryResponse,
} from '@/types';

export async function getDocuments(params?: {
  employee_id?: string;
  company_wide?: boolean;
  category_id?: string;
  status?: string;
  search?: string;
  page?: number;
  per_page?: number;
}): Promise<PaginatedResponse<Document>> {
  const { data } = await api.get('/documents', { params });
  return data;
}

export async function createDocument(req: CreateDocumentRequest): Promise<Document> {
  const { data } = await api.post('/documents', req);
  return data;
}

export async function updateDocument(id: string, req: UpdateDocumentRequest): Promise<Document> {
  const { data } = await api.put(`/documents/${id}`, req);
  return data;
}

export async function deleteDocument(id: string): Promise<void> {
  await api.delete(`/documents/${id}`);
}

export async function getDocumentCategories(includeInactive = false): Promise<DocumentCategory[]> {
  const { data } = await api.get('/documents/categories', {
    params: includeInactive ? { include_inactive: true } : undefined,
  });
  return data;
}

export async function createDocumentCategory(req: {
  name: string;
  description?: string;
}): Promise<DocumentCategory> {
  const { data } = await api.post('/documents/categories', req);
  return data;
}

export async function updateDocumentCategory(
  id: string,
  req: UpdateDocumentCategoryRequest,
): Promise<DocumentCategory> {
  const { data } = await api.put(`/documents/categories/${id}`, req);
  return data;
}

export async function deleteDocumentCategory(
  id: string,
): Promise<DeleteDocumentCategoryResponse> {
  const { data } = await api.delete(`/documents/categories/${id}`);
  return data;
}

export async function getExpiringDocuments(days?: number): Promise<Document[]> {
  const { data } = await api.get('/documents/expiring', {
    params: days !== undefined ? { days } : undefined,
  });
  return data;
}
