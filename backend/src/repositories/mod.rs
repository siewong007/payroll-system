//! Data-access layer: one module per table holding thin, single-statement query
//! functions, plus `reads/` for cross-table joins/aggregations.
//!
//! Conventions (see `docs/architecture.md`):
//! - One logical DB operation per function; no business logic, no cross-service calls.
//! - Functions are generic over `impl sqlx::Executor<'_, Database = Postgres>` so a
//!   service can pass `&pool` or compose several calls in one `&mut tx`.
//! - Reads return `Option`/`Vec`; mutations return rows-affected or the `RETURNING`
//!   row. Mapping absence to `NotFound`/`Conflict` is the service's job.
//! - All SQL lives here; handlers and services never embed `sqlx::query*` directly.

pub mod approval_delegations;
pub mod approval_rules;
pub mod attendance_anomaly_dismissals;
pub mod attendance_breaks;
pub mod attendance_device_challenges;
pub mod attendance_job_runs;
pub mod attendance_kiosk_credentials;
pub mod attendance_network_observations;
pub mod attendance_personal_qr_tokens;
pub mod attendance_qr_token_claims;
pub mod attendance_qr_tokens;
pub mod attendance_records;
pub mod audit_logs;
pub mod background_jobs;
pub mod backup;
pub mod bulk_import_sessions;
pub mod claims;
pub mod clock;
pub mod code_items;
pub mod companies;
pub mod company_locations;
pub mod company_networks;
pub mod company_settings;
pub mod company_work_schedules;
pub mod documents;
pub mod eis_rates;
pub mod email_logs;
pub mod email_templates;
pub mod employee_allowances;
pub mod employee_attendance_devices;
pub mod employee_change_requests;
pub mod employee_work_schedules;
pub mod employees;
pub mod epf_rates;
pub mod holidays;
pub mod leave_balances;
pub mod leave_requests;
pub mod leave_types;
pub mod lindung_24h_rates;
pub mod merit_entries;
pub mod merit_items;
pub mod mfa_challenges;
pub mod notification_preferences;
pub mod notifications;
pub mod oauth2_accounts;
pub mod oauth2_states;
pub mod opening_balances;
pub mod overtime_applications;
pub mod passkey_challenges;
pub mod passkey_credentials;
pub mod password_reset_requests;
pub mod pay_components;
pub mod payroll_entries;
pub mod payroll_groups;
pub mod payroll_item_details;
pub mod payroll_items;
pub mod payroll_runs;
pub mod pcb_brackets;
pub mod pcb_reliefs;
pub mod platform_settings;
pub mod push_outbox;
pub mod push_subscriptions;
pub mod refresh_tokens;
pub mod salary_history;
pub mod shift_off_days;
pub mod shift_swaps;
pub mod shift_templates;
pub mod socso_rates;
pub mod statutory_rule_sets;
pub mod team_members;
pub mod teams;
pub mod tp3_records;
pub mod uploaded_files;
pub mod user_companies;
pub mod user_groups;
pub mod user_sessions;
pub mod user_totp;
pub mod user_totp_backup_codes;
pub mod users;
pub mod working_day_config;

pub mod reads;

/// Escape SQL `LIKE` / `ILIKE` metacharacters (`\`, `%`, `_`) so user-supplied
/// search strings match literally when paired with `ESCAPE '\'`.
pub fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            c => out.push(c),
        }
    }
    out
}
pub mod roster_name_aliases;
