import api from './client';
import type { ThemeConfigResponse, UpdateThemeConfigRequest } from '@/types';

export interface TwoFactorPolicyResponse {
  enforce: boolean;
  grace_until: string | null;
  non_compliant: string[];
}

export interface TwoFactorPolicyRequest {
  enforce: boolean;
  grace_until: string | null;
  actor_password?: string;
  actor_totp_code?: string;
}

export interface AdminJobHealth {
  last_run_at: string | null;
  ok: boolean | null;
  stale: boolean;
  last_error: string | null;
  processed: number | null;
}

export interface AdminJobsStatus {
  retention_cleanup: AdminJobHealth;
  auto_absent: AdminJobHealth;
  email_outbox: AdminJobHealth;
  push_outbox: AdminJobHealth;
  orphan_upload_sweep: AdminJobHealth;
  compliance_alerts: AdminJobHealth;
  stale_checkin_closer?: AdminJobHealth;
}

export interface OperationalQueueCounts {
  email_outbox_pending: number;
  email_outbox_failed_24h: number;
  push_outbox_pending: number;
  push_outbox_failed_24h: number;
  background_jobs_failed_24h: number;
}

export interface PlatformHealthResponse {
  version: string;
  revision: string;
  latest_migration_version: number | null;
  migration_count: number;
  jobs: AdminJobsStatus;
  queues: OperationalQueueCounts;
}

export interface VerifiedRuleSetInfo {
  rule_code: string;
  rule_set_id: string;
  dataset_key: string;
  source_version: string | null;
  source_sha256: string | null;
  effective_from: string;
  effective_to: string | null;
}

export interface StatutoryRuleSetSummary {
  id: string;
  dataset_key: string;
  rule_code: string;
  effective_from: string;
  effective_to: string | null;
  status: 'prototype' | 'verified' | 'retired' | string;
  source_url: string | null;
  source_version: string | null;
  source_sha256: string | null;
  verification_notes: string | null;
  verified_at: string | null;
  created_at: string;
  updated_at: string;
  row_count: number;
  relief_count: number;
}

export interface StatutoryCoverageCheck {
  effective_date: string;
  required_domains: string[];
  missing_domains: string[];
  verified_rule_sets: VerifiedRuleSetInfo[];
  pcb_calculator_enabled: boolean;
  automatic_payroll_ready: boolean;
}

export interface StatutoryGovernanceOverview {
  pcb_calculator_status: string;
  coverage_today: StatutoryCoverageCheck;
  coverage_next_year: StatutoryCoverageCheck;
  rule_sets: StatutoryRuleSetSummary[];
}

export interface CloneStatutoryRuleSetRequest {
  source_rule_set_id: string;
  dataset_key: string;
  effective_from: string;
  effective_to: string;
  source_url?: string;
  source_version?: string;
  source_sha256?: string;
  verification_notes?: string;
  actor_password?: string;
  actor_totp_code?: string;
}

export interface VerifyStatutoryRuleSetRequest {
  effective_to: string;
  source_url: string;
  source_version: string;
  source_sha256: string;
  verification_notes: string;
  actor_password?: string;
  actor_totp_code?: string;
}

export interface RetireStatutoryRuleSetRequest {
  reason?: string;
  actor_password?: string;
  actor_totp_code?: string;
}

export interface SetPcbGateRequest {
  enabled: boolean;
  confirmation_note?: string;
  actor_password?: string;
  actor_totp_code?: string;
}

export async function getTwoFactorPolicy(): Promise<TwoFactorPolicyResponse> {
  const { data } = await api.get<TwoFactorPolicyResponse>('/admin/platform/2fa-policy');
  return data;
}

export async function setTwoFactorPolicy(
  req: TwoFactorPolicyRequest,
): Promise<TwoFactorPolicyResponse> {
  const { data } = await api.put<TwoFactorPolicyResponse>('/admin/platform/2fa-policy', req);
  return data;
}

export async function getPlatformHealth(): Promise<PlatformHealthResponse> {
  const { data } = await api.get<PlatformHealthResponse>('/admin/platform/health');
  return data;
}

export async function getStatutoryGovernance(date?: string): Promise<StatutoryGovernanceOverview> {
  const { data } = await api.get<StatutoryGovernanceOverview>('/admin/platform/statutory-rules', {
    params: date ? { date } : undefined,
  });
  return data;
}

export async function cloneStatutoryRuleSet(
  req: CloneStatutoryRuleSetRequest,
): Promise<StatutoryRuleSetSummary> {
  const { data } = await api.post<StatutoryRuleSetSummary>(
    '/admin/platform/statutory-rules/clone',
    req,
  );
  return data;
}

export async function verifyStatutoryRuleSet(
  id: string,
  req: VerifyStatutoryRuleSetRequest,
): Promise<StatutoryRuleSetSummary> {
  const { data } = await api.post<StatutoryRuleSetSummary>(
    `/admin/platform/statutory-rules/${id}/verify`,
    req,
  );
  return data;
}

export async function retireStatutoryRuleSet(
  id: string,
  req: RetireStatutoryRuleSetRequest,
): Promise<StatutoryRuleSetSummary> {
  const { data } = await api.post<StatutoryRuleSetSummary>(
    `/admin/platform/statutory-rules/${id}/retire`,
    req,
  );
  return data;
}

export async function setPcbCalculatorGate(
  req: SetPcbGateRequest,
): Promise<{ pcb_calculator_status: string }> {
  const { data } = await api.put<{ pcb_calculator_status: string }>(
    '/admin/platform/pcb-gate',
    req,
  );
  return data;
}

let primedPublicThemePromise: Promise<ThemeConfigResponse> | null = null;

export async function getPublicTheme(): Promise<ThemeConfigResponse> {
  const { data } = await api.get<ThemeConfigResponse>('/public/theme');
  return data;
}

/** Starts loading the platform default theme before React mounts to eliminate initial flash. */
export function primePublicTheme(): void {
  if (typeof window === 'undefined') return;
  if (!primedPublicThemePromise) {
    const p = getPublicTheme();
    p.catch(() => {});
    primedPublicThemePromise = p;
  }
}

export function consumePrimedPublicTheme(): Promise<ThemeConfigResponse> | null {
  const pending = primedPublicThemePromise;
  primedPublicThemePromise = null;
  return pending;
}

export function resetPrimedPublicThemeForTest(): void {
  primedPublicThemePromise = null;
}

export async function getPlatformTheme(): Promise<ThemeConfigResponse> {
  const { data } = await api.get<ThemeConfigResponse>('/admin/platform/theme');
  return data;
}

export async function updatePlatformTheme(
  req: UpdateThemeConfigRequest,
): Promise<ThemeConfigResponse> {
  const { data } = await api.put<ThemeConfigResponse>('/admin/platform/theme', req);
  return data;
}
