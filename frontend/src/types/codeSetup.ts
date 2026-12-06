export interface CodeGroup {
  code: string;
  name: string;
  labels_i18n: Record<string, string>;
  scope: 'system' | 'company' | 'hybrid';
  is_user_editable: boolean;
  description: string | null;
  sort_order: number;
  created_at: string;
}

export interface CodeItem {
  id: string;
  company_id: string | null;
  group_code: string;
  code: string;
  label: string;
  labels_i18n: Record<string, string>;
  metadata: Record<string, unknown>;
  sort_order: number;
  is_system: boolean;
  is_active: boolean;
  effective_from: string | null;
  effective_to: string | null;
  created_by: string | null;
  updated_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateCodeItemRequest {
  group_code: string;
  code: string;
  label: string;
  labels_i18n?: Record<string, string>;
  metadata?: Record<string, unknown>;
  sort_order?: number;
  effective_from?: string;
  effective_to?: string;
}

export interface UpdateCodeItemRequest {
  code?: string;
  label?: string;
  labels_i18n?: Record<string, string>;
  metadata?: Record<string, unknown>;
  sort_order?: number;
  is_active?: boolean;
  effective_from?: string;
  effective_to?: string;
  clear_effective_from?: boolean;
  clear_effective_to?: boolean;
}

export interface DeleteCodeItemOutcome {
  deleted: boolean;
  deactivated: boolean;
}
