use std::collections::HashSet;

use sqlx::PgPool;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::repositories::audit_logs;
use crate::repositories::reads::audit as audit_reads;
use crate::services::csv_helpers;

pub use crate::models::audit::{
    AuditExportQuery, AuditFilterOptionsQuery, AuditLogQuery, AuditLogWithUser, AuditRequestMeta,
};
pub use crate::models::audit_filter::{AuditFilterOptions, FilterOption};

pub const AUDIT_EXPORT_MAX_ROWS: i64 = 10_000;

pub async fn list_audit_logs(
    pool: &PgPool,
    company_id: Uuid,
    query: &AuditLogQuery,
) -> AppResult<(Vec<AuditLogWithUser>, i64)> {
    list_audit_logs_scoped(pool, company_id, query, false).await
}

pub async fn list_audit_logs_scoped(
    pool: &PgPool,
    company_id: Uuid,
    query: &AuditLogQuery,
    hide_privileged: bool,
) -> AppResult<(Vec<AuditLogWithUser>, i64)> {
    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(25).clamp(1, 100);
    let offset = (page - 1).saturating_mul(per_page);

    let count = audit_logs::count_filtered_scoped(
        pool,
        company_id,
        query.entity_type.as_deref(),
        query.entity_id,
        query.action.as_deref(),
        query.user_id,
        start_date_or_none(query),
        query.end_date,
        hide_privileged,
    )
    .await?;

    let logs = audit_reads::list_filtered_scoped(
        pool,
        company_id,
        query.entity_type.as_deref(),
        query.entity_id,
        query.action.as_deref(),
        query.user_id,
        start_date_or_none(query),
        query.end_date,
        hide_privileged,
        per_page,
        offset,
    )
    .await?;

    Ok((logs, count))
}

fn start_date_or_none(query: &AuditLogQuery) -> Option<time::Date> {
    query.date_from.or(query.start_date)
}

pub fn validate_scope(raw: Option<&str>, is_super_admin: bool) -> AppResult<&'static str> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("company") => Ok("company"),
        Some("platform") => {
            if !is_super_admin {
                return Err(AppError::Forbidden(
                    "Only super admins can inspect platform audit logs.".into(),
                ));
            }
            Ok("platform")
        }
        Some("all") => {
            if !is_super_admin {
                return Err(AppError::Forbidden(
                    "Only super admins can inspect cross-tenant audit logs.".into(),
                ));
            }
            Ok("all")
        }
        Some(_) => Err(AppError::BadRequest(
            "Invalid audit scope; expected company, platform, or all".into(),
        )),
    }
}

fn escape_like_pattern(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let escaped = trimmed
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    Some(format!("%{escaped}%"))
}

async fn resolve_date_bounds(
    pool: &PgPool,
    company_id: Uuid,
    scope: &str,
    from_date: Option<Date>,
    to_date: Option<Date>,
) -> (Option<OffsetDateTime>, Option<OffsetDateTime>) {
    if from_date.is_none() && to_date.is_none() {
        return (None, None);
    }
    let to_exclusive = to_date.and_then(|d| d.next_day());
    if scope == "company" {
        let tz = crate::services::attendance_service::get_company_timezone(pool, company_id).await;
        let zone = timezone::parse(&tz).unwrap_or_else(timezone::default_zone);
        (
            from_date.map(|d| timezone::local_midnight_utc(d, &zone)),
            to_exclusive.map(|d| timezone::local_midnight_utc(d, &zone)),
        )
    } else {
        (
            from_date.map(|d| d.with_time(Time::MIDNIGHT).assume_utc()),
            to_exclusive.map(|d| d.with_time(Time::MIDNIGHT).assume_utc()),
        )
    }
}

pub async fn list_audit_logs_with_scope(
    pool: &PgPool,
    company_id: Uuid,
    query: &AuditLogQuery,
    scope: &str,
    hide_privileged: bool,
) -> AppResult<(Vec<AuditLogWithUser>, i64)> {
    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(25).clamp(1, 100);
    let has_cursor = query.cursor_created_at.is_some() && query.cursor_id.is_some();
    let offset = if has_cursor {
        0
    } else {
        (page - 1).saturating_mul(per_page)
    };
    let search_pattern = escape_like_pattern(query.search.as_deref());
    let from_date = query.date_from.or(query.start_date);
    let to_date = query.date_to.or(query.end_date);
    let (from_utc, to_utc) = resolve_date_bounds(pool, company_id, scope, from_date, to_date).await;

    let count = audit_logs::count_filtered_with_scope(
        pool,
        company_id,
        scope,
        search_pattern.as_deref(),
        query.entity_type.as_deref(),
        query.entity_id,
        query.action.as_deref(),
        query.user_id,
        from_utc,
        to_utc,
        hide_privileged,
    )
    .await?;

    let logs = audit_reads::list_filtered_with_scope(
        pool,
        company_id,
        scope,
        search_pattern.as_deref(),
        query.entity_type.as_deref(),
        query.entity_id,
        query.action.as_deref(),
        query.user_id,
        from_utc,
        to_utc,
        hide_privileged,
        per_page,
        offset,
        query.cursor_created_at,
        query.cursor_id,
    )
    .await?;

    Ok((logs, count))
}

pub async fn list_audit_logs_for_export_with_scope(
    pool: &PgPool,
    company_id: Uuid,
    query: &AuditExportQuery,
    scope: &str,
    hide_privileged: bool,
) -> AppResult<Vec<AuditLogWithUser>> {
    let search_pattern = escape_like_pattern(query.search.as_deref());
    let from_date = query.date_from.or(query.start_date);
    let to_date = query.date_to.or(query.end_date);
    let (from_utc, to_utc) = resolve_date_bounds(pool, company_id, scope, from_date, to_date).await;

    audit_reads::list_for_export_with_scope(
        pool,
        company_id,
        scope,
        search_pattern.as_deref(),
        query.entity_type.as_deref(),
        query.entity_id,
        query.action.as_deref(),
        query.user_id,
        from_utc,
        to_utc,
        hide_privileged,
        AUDIT_EXPORT_MAX_ROWS,
    )
    .await
}

pub fn render_audit_logs_csv(logs: &[AuditLogWithUser]) -> AppResult<Vec<u8>> {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Timestamp",
        "Scope",
        "Company ID",
        "Actor Name",
        "Actor Email",
        "Action",
        "Entity Type",
        "Entity ID",
        "Description",
        "IP Address",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    for row in logs {
        let timestamp = row
            .created_at
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| row.created_at.to_string());
        let scope_label = if row.company_id.is_some() {
            "company"
        } else {
            "platform"
        };
        let company_str = row.company_id.map(|id| id.to_string()).unwrap_or_default();
        let entity_id_str = row.entity_id.map(|id| id.to_string()).unwrap_or_default();
        wtr.write_record([
            csv_helpers::neutralize_formula(&timestamp).as_str(),
            scope_label,
            company_str.as_str(),
            csv_helpers::neutralize_formula(row.user_full_name.as_deref().unwrap_or("")).as_str(),
            csv_helpers::neutralize_formula(row.user_email.as_deref().unwrap_or("")).as_str(),
            csv_helpers::neutralize_formula(&row.action).as_str(),
            csv_helpers::neutralize_formula(&row.entity_type).as_str(),
            entity_id_str.as_str(),
            csv_helpers::neutralize_formula(row.description.as_deref().unwrap_or("")).as_str(),
            csv_helpers::neutralize_formula(row.ip_address.as_deref().unwrap_or("")).as_str(),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))
}

/// Write one audit row.
///
/// Generic over the executor so a caller can pass `&pool` (best-effort, the
/// common case) *or* `&mut *tx` to put the audit row in the same transaction as
/// the change it describes. The second form matters wherever the trail is
/// evidence: a row written on a separate connection survives a rollback of the
/// change, and is lost if the change commits and the audit write then fails.
#[allow(clippy::too_many_arguments)]
pub async fn log_action_with_metadata(
    executor: impl sqlx::Executor<'_, Database = sqlx::Postgres>,
    company_id: Option<Uuid>,
    user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    old_values: Option<serde_json::Value>,
    new_values: Option<serde_json::Value>,
    description: Option<&str>,
    metadata: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let ip_address = metadata.and_then(|meta| meta.ip_address.as_deref());
    let user_agent = metadata.and_then(|meta| meta.user_agent.as_deref());

    let result = audit_logs::insert(
        executor,
        company_id,
        user_id,
        action,
        entity_type,
        entity_id,
        old_values,
        new_values,
        description,
        ip_address,
        user_agent,
    )
    .await;

    // Call sites intentionally discard the Result (audit logging must never
    // fail the caller), so surface the error here — otherwise insert failures
    // in production (FK violations, column-length overflow, etc.) are invisible.
    if let Err(e) = &result {
        tracing::warn!(
            error = %e,
            action = action,
            entity_type = entity_type,
            company_id = ?company_id,
            user_id = ?user_id,
            "Failed to write audit_logs row"
        );
    }

    result?;
    Ok(())
}

/// The filter vocabulary for one company's audit trail.
///
/// Both facets are read from the company's own rows, so the dropdowns offer
/// exactly what exists — no option that matches nothing, and nothing written
/// that the UI cannot reach. The two walks are independent and could run
/// concurrently, but they are sub-millisecond against the 1008 indexes and
/// sharing one `&PgPool` connection sequentially keeps the pool pressure of an
/// admin screen at one connection.
pub async fn list_filter_options_with_scope(
    pool: &PgPool,
    company_id: Uuid,
    scope: &str,
    hide_privileged: bool,
) -> AppResult<AuditFilterOptions> {
    if scope == "company" {
        return list_filter_options(pool, company_id, hide_privileged).await;
    }
    let entity_types = audit_reads::distinct_entity_types_platform_or_all(pool, scope).await?;
    let actions = audit_reads::distinct_actions_platform_or_all(pool, scope).await?;

    Ok(AuditFilterOptions {
        entity_types: entity_types.into_iter().map(FilterOption::new).collect(),
        actions: actions.into_iter().map(FilterOption::new).collect(),
    })
}

pub async fn list_filter_options(
    pool: &PgPool,
    company_id: Uuid,
    hide_privileged: bool,
) -> AppResult<AuditFilterOptions> {
    let entity_types =
        audit_reads::distinct_entity_types(pool, company_id, hide_privileged).await?;
    let actions = audit_reads::distinct_actions(pool, company_id, hide_privileged).await?;

    Ok(AuditFilterOptions {
        entity_types: entity_types.into_iter().map(FilterOption::new).collect(),
        actions: actions.into_iter().map(FilterOption::new).collect(),
    })
}

fn is_payroll_audit_entity(entity_type: &str) -> bool {
    matches!(
        entity_type,
        "payroll_entry"
            | "payroll_run"
            | "payroll_item"
            | "salary_history"
            | "employee_allowance"
            | "opening_balance_batch"
            | "employee_opening_balance"
            | "employee_tp1_claim"
            | "employee_cp38_directive"
            | "employee_tp3_record"
            | "tp3_record"
    )
}

fn is_payroll_structural_key(lower_key: &str) -> bool {
    matches!(
        lower_key,
        "id" | "company_id"
            | "employee_id"
            | "payroll_run_id"
            | "payroll_group_id"
            | "batch_id"
            | "tax_year"
            | "period_year"
            | "period_month"
            | "as_of_month"
            | "status"
            | "calculation_mode"
            | "created_at"
            | "updated_at"
            | "created_by"
            | "updated_by"
            | "submitted_by"
            | "approved_by"
            | "paid_by"
            | "imported_by"
            | "reconciled_by"
            | "editor_ids"
    )
}

fn is_payroll_audit_key(key: &str, entity_type: &str) -> bool {
    let k = key.to_ascii_lowercase();
    if is_payroll_audit_entity(entity_type) && !is_payroll_structural_key(&k) {
        return true;
    }
    matches!(
        k.as_str(),
        "basic_salary"
            | "base_salary"
            | "old_salary"
            | "new_salary"
            | "previous_salary"
            | "salary"
            | "gross_salary"
            | "taxable_gross"
            | "employer_cost"
            | "net_salary"
            | "hourly_rate"
            | "daily_rate"
            | "overtime_pay"
            | "pcb_amount"
            | "pcb"
            | "amount_sen"
            | "monthly_amount"
            | "relief_code"
            | "directive_reference"
            | "tax_number"
            | "tax_identification_number"
            | "bank_name"
            | "bank_account_number"
            | "bank_account_type"
            | "allowances"
            | "deductions"
            | "bonus"
            | "commission"
            | "salary_group"
            | "payroll_group_id"
            | "unpaid_leave_divisor"
            | "working_spouse"
            | "num_children"
            | "is_muslim"
            | "bik_monthly_sen"
            | "vola_monthly_sen"
            | "is_disabled"
            | "spouse_disabled"
            | "num_disabled_children"
            | "num_children_18_plus_edu"
            | "is_tax_resident"
            | "net_ytd"
            | "gross_ytd"
            | "taxable_gross_ytd"
            | "pcb_ytd"
            | "tp1_relief_ytd"
    ) || k.starts_with("bank_")
        || k.starts_with("epf_")
        || k.starts_with("socso_")
        || k.starts_with("eis_")
        || k.starts_with("hrdf_")
        || k.starts_with("zakat")
        || k.starts_with("ptptn")
        || k.starts_with("tabung_haji")
        || k.starts_with("total_")
        || k.starts_with("control_total_")
        || k.starts_with("cp38")
        || k.starts_with("lindung_24h")
        || k.starts_with("ytd_")
        || k.starts_with("previous_")
        || k.ends_with("_ytd")
}

fn is_personal_audit_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "ic_number"
            | "passport_number"
            | "date_of_birth"
            | "phone"
            | "emergency_contact_phone"
            | "address"
            | "address_line1"
            | "address_line2"
            | "city"
            | "state"
            | "postcode"
            | "bank_name"
            | "bank_account_number"
            | "bank_account_type"
            | "working_spouse"
            | "is_muslim"
    )
}

fn is_privileged_actor_ref(k: &str, v: &serde_json::Value, priv_ids: &HashSet<Uuid>) -> bool {
    let lower = k.to_ascii_lowercase();
    let is_actor_key = lower == "user_id" || lower == "reviewed_by" || lower.ends_with("_by");
    if !is_actor_key {
        return false;
    }
    v.as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .is_some_and(|id| priv_ids.contains(&id))
}

fn is_email_log_audit_key(k: &str, entity_type: &str) -> bool {
    matches!(
        entity_type,
        "letter" | "email" | "email_log" | "email_outbox"
    ) && matches!(
        k.to_ascii_lowercase().as_str(),
        "recipient_email" | "subject" | "body_html"
    )
}

fn redact_audit_json(
    value: &mut serde_json::Value,
    entity_type: &str,
    hide_payroll: bool,
    hide_personal: bool,
    hide_email_logs: bool,
    privileged_actor_ids: Option<&HashSet<Uuid>>,
) {
    match value {
        serde_json::Value::Object(map) => {
            let is_sensitive_setting = hide_payroll
                && entity_type == "company_setting"
                && map
                    .get("category")
                    .and_then(|v| v.as_str())
                    .is_some_and(|c| c == "payroll" || c == "statutory");
            for (k, v) in map.iter_mut() {
                if k == "editor_ids"
                    && let Some(priv_ids) = privileged_actor_ids
                    && let Some(arr) = v.as_array_mut()
                {
                    for elem in arr.iter_mut() {
                        if elem
                            .as_str()
                            .and_then(|s| Uuid::parse_str(s).ok())
                            .is_some_and(|id| priv_ids.contains(&id))
                        {
                            *elem = serde_json::Value::String("[REDACTED]".to_string());
                        }
                    }
                    continue;
                }
                let should_redact = (is_sensitive_setting && k == "value")
                    || (hide_payroll && is_payroll_audit_key(k, entity_type))
                    || (hide_personal && is_personal_audit_key(k))
                    || (hide_email_logs && is_email_log_audit_key(k, entity_type))
                    || privileged_actor_ids
                        .is_some_and(|priv_ids| is_privileged_actor_ref(k, v, priv_ids));
                if should_redact {
                    *v = serde_json::Value::String("[REDACTED]".to_string());
                } else {
                    redact_audit_json(
                        v,
                        entity_type,
                        hide_payroll,
                        hide_personal,
                        hide_email_logs,
                        privileged_actor_ids,
                    );
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_audit_json(
                    item,
                    entity_type,
                    hide_payroll,
                    hide_personal,
                    hide_email_logs,
                    privileged_actor_ids,
                );
            }
        }
        _ => {}
    }
}

/// Redacts sensitive payroll, personal-identity, email-log, and privileged-actor
/// fields on returned audit rows according to the caller's privileges.
pub fn redact_audit_logs(
    logs: &mut [AuditLogWithUser],
    hide_payroll: bool,
    hide_personal: bool,
    hide_email_logs: bool,
    privileged_actor_ids: Option<&HashSet<Uuid>>,
) {
    if !hide_payroll && !hide_personal && !hide_email_logs && privileged_actor_ids.is_none() {
        return;
    }
    for row in logs {
        let entity_type = row.entity_type.clone();
        if let Some(priv_ids) = privileged_actor_ids
            && row.user_id.is_some_and(|uid| priv_ids.contains(&uid))
        {
            row.user_id = None;
            row.user_email = None;
            row.user_full_name = None;
        }
        if hide_payroll
            && is_payroll_audit_entity(entity_type.as_str())
            && row.description.is_some()
        {
            row.description = Some("[REDACTED]".to_string());
        }
        if let Some(ref mut old_val) = row.old_values {
            redact_audit_json(
                old_val,
                &entity_type,
                hide_payroll,
                hide_personal,
                hide_email_logs,
                privileged_actor_ids,
            );
        }
        if let Some(ref mut new_val) = row.new_values {
            redact_audit_json(
                new_val,
                &entity_type,
                hide_payroll,
                hide_personal,
                hide_email_logs,
                privileged_actor_ids,
            );
        }
    }
}

fn redact_foreign_company_ids_in_value(
    value: &mut serde_json::Value,
    allowed_company_ids: &HashSet<Uuid>,
) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if k == "company_ids"
                    && let Some(arr) = v.as_array_mut()
                {
                    for elem in arr.iter_mut() {
                        if let Some(s) = elem.as_str()
                            && let Ok(id) = Uuid::parse_str(s)
                            && !allowed_company_ids.contains(&id)
                        {
                            *elem = serde_json::Value::String("[REDACTED]".to_string());
                        }
                    }
                    continue;
                }
                if k == "company_id"
                    && let Some(s) = v.as_str()
                    && let Ok(id) = Uuid::parse_str(s)
                    && !allowed_company_ids.contains(&id)
                {
                    *v = serde_json::Value::String("[REDACTED]".to_string());
                    continue;
                }
                redact_foreign_company_ids_in_value(v, allowed_company_ids);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_foreign_company_ids_in_value(item, allowed_company_ids);
            }
        }
        _ => {}
    }
}

/// Masks UUIDs in `company_ids` / `company_id` JSON fields that belong to
/// tenants the caller is not a member of.
pub fn redact_foreign_company_ids(
    logs: &mut [AuditLogWithUser],
    allowed_company_ids: &HashSet<Uuid>,
) {
    for row in logs {
        if let Some(ref mut old_val) = row.old_values {
            redact_foreign_company_ids_in_value(old_val, allowed_company_ids);
        }
        if let Some(ref mut new_val) = row.new_values {
            redact_foreign_company_ids_in_value(new_val, allowed_company_ids);
        }
    }
}
