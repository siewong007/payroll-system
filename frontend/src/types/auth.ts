import type { PermissionKey } from '@/api/permissions';
import type { CompanySummary } from './company';

export type AppRole = 'super_admin' | 'admin' | 'manager' | 'payroll_admin' | 'hr_manager' | 'finance' | 'exec' | 'employee';

export interface User {
  id: string;
  email: string;
  full_name: string;
  roles: AppRole[];
  company_id: string | null;
  employee_id: string | null;
  must_change_password?: boolean;
  two_factor_enabled?: boolean;
  /**
   * Effective permissions, derived server-side from `roles`. Gate UI on these
   * via `usePermissions()` rather than on role names — see
   * `backend/src/core/permission.rs`, which is the only definition of the two.
   *
   * Optional so a session restored from a `localStorage` mirror written by an
   * older build still parses; treat a missing value as "no permissions" and let
   * the next `/auth/refresh` fill it in.
   */
  permissions?: PermissionKey[];
}

export interface LoginResponse {
  requires_2fa?: false;
  token: string;
  refresh_token?: string;
  user: User;
}

// /auth/login and /auth/passkey/*/complete return this shape instead of
// LoginResponse when the account has TOTP 2FA enabled — the frontend must
// collect a code and call /auth/2fa/verify to get a real LoginResponse.
export interface MfaRequiredResponse {
  requires_2fa: true;
  mfa_token: string;
}

// Admin - User Management
export interface UserWithCompanies {
  id: string;
  email: string;
  full_name: string;
  roles: AppRole[];
  company_id: string | null;
  employee_id: string | null;
  is_active: boolean | null;
  two_factor_enabled?: boolean;
  created_at: string;
  companies: CompanySummary[];
}

export interface StepUpCredentials {
  actor_password: string;
  actor_totp_code?: string;
}

export interface CreateUserRequest {
  email: string;
  password: string;
  full_name: string;
  roles: AppRole[];
  company_ids: string[];
  actor_password?: string;
  actor_totp_code?: string;
}

/** Every field is optional and only sent when it actually changed. In
 *  particular `company_ids` is omitted when the selection is unchanged: the
 *  backend revokes every live session whenever company access is rewritten. */
export interface UpdateUserRequest {
  full_name?: string;
  email?: string;
  roles?: AppRole[];
  is_active?: boolean;
  company_ids?: string[];
  actor_password?: string;
  actor_totp_code?: string;
}

export interface ListUsersParams {
  companyId?: string;
  role?: string;
  search?: string;
  page?: number;
  perPage?: number;
}
