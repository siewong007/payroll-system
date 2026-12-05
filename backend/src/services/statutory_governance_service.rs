//! Governance workflow for effective-dated statutory rule sets (EPF, SOCSO,
//! EIS, LINDUNG 24h, PCB) and the automatic PCB calculator gate.

use chrono::{Datelike, NaiveDate, Utc};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditRequestMeta;
use crate::models::statutory::{
    CloneStatutoryRuleSetRequest, RetireStatutoryRuleSetRequest, SetPcbGateRequest,
    StatutoryCoverageCheck, StatutoryGovernanceOverview, StatutoryRuleSetSummary,
    VerifyStatutoryRuleSetRequest,
};
use crate::repositories::{platform_settings, statutory_rule_sets};
use crate::services::audit_service;
use crate::services::statutory_rules::{
    self, LINDUNG_24H_EFFECTIVE_FROM, PCB_CALCULATOR_STATUS_KEY,
};

fn validate_dataset_key(raw: &str) -> AppResult<String> {
    let key = raw.trim().to_ascii_lowercase();
    if !(3..=80).contains(&key.len()) {
        return Err(AppError::Validation(
            "Dataset key must be 3 to 80 lowercase alphanumeric characters (plus '.', '_', or '-')."
                .into(),
        ));
    }
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return Err(AppError::Validation(
            "Dataset key must start with a lowercase letter or digit.".into(),
        ));
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(AppError::Validation(
            "Dataset key must start with a lowercase letter or digit.".into(),
        ));
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::Validation(
            "Dataset key may only contain lowercase letters, digits, '.', '_', or '-'.".into(),
        ));
    }
    if key.starts_with("legacy-prototype-") {
        return Err(AppError::Validation(
            "Dataset keys starting with 'legacy-prototype-' cannot be created or verified.".into(),
        ));
    }
    Ok(key)
}

fn validate_https_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("https://") || trimmed.len() <= "https://".len() {
        return Err(AppError::Validation(
            "Source URL must be a valid https:// URL.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_sha256(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.len() != 64 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::Validation(
            "Source SHA-256 must be exactly 64 hexadecimal characters.".into(),
        ));
    }
    Ok(normalized)
}

fn trim_non_empty(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn map_constraint_conflict(err: AppError) -> AppError {
    if let AppError::Database(ref db_err) = err
        && let Some(pg) = db_err.as_database_error()
    {
        match pg.code().as_deref() {
            Some("23505") => {
                return AppError::Conflict(
                    "A statutory rule set with this dataset key already exists.".into(),
                );
            }
            Some("23P01") => {
                return AppError::Conflict(
                    "Another verified statutory rule set already covers part of this effective date range.".into(),
                );
            }
            _ => {}
        }
    }
    err
}

async fn build_coverage_check(
    pool: &PgPool,
    effective_date: NaiveDate,
    pcb_calculator_enabled: bool,
) -> AppResult<StatutoryCoverageCheck> {
    let mut required_domains = vec![
        statutory_rules::EPF.to_string(),
        statutory_rules::SOCSO.to_string(),
        statutory_rules::EIS.to_string(),
        statutory_rules::PCB.to_string(),
    ];
    if effective_date >= LINDUNG_24H_EFFECTIVE_FROM {
        required_domains.push(statutory_rules::LINDUNG_24H.to_string());
    }

    let missing_domains =
        statutory_rule_sets::missing_required_for_date(pool, effective_date).await?;
    let verified_rule_sets = statutory_rule_sets::verified_for_date(pool, effective_date).await?;
    let automatic_payroll_ready = missing_domains.is_empty() && pcb_calculator_enabled;

    Ok(StatutoryCoverageCheck {
        effective_date,
        required_domains,
        missing_domains,
        verified_rule_sets,
        pcb_calculator_enabled,
        automatic_payroll_ready,
    })
}

/// Overview of statutory rule-set coverage (for today or a requested date, plus
/// Jan 1 of the following tax year) alongside all staged/verified/retired sets.
pub async fn get_overview(
    pool: &PgPool,
    check_date: Option<NaiveDate>,
) -> AppResult<StatutoryGovernanceOverview> {
    let target_date = check_date.unwrap_or_else(|| Utc::now().date_naive());
    let next_year_date =
        NaiveDate::from_ymd_opt(target_date.year() + 1, 1, 1).ok_or_else(|| {
            AppError::Validation("Target date year is out of supported range.".into())
        })?;

    let pcb_calculator_status = platform_settings::get_value(pool, PCB_CALCULATOR_STATUS_KEY)
        .await?
        .unwrap_or_else(|| "disabled".to_string());
    let pcb_calculator_enabled = pcb_calculator_status == "enabled";

    let (coverage_today, coverage_next_year, rule_sets) = tokio::try_join!(
        build_coverage_check(pool, target_date, pcb_calculator_enabled),
        build_coverage_check(pool, next_year_date, pcb_calculator_enabled),
        statutory_rule_sets::list_all_with_counts(pool),
    )?;

    Ok(StatutoryGovernanceOverview {
        pcb_calculator_status,
        coverage_today,
        coverage_next_year,
        rule_sets,
    })
}

/// Clone an existing statutory rule set (and all of its domain rows/reliefs)
/// into a new `prototype` rule set covering a new effective date range.
pub async fn clone_prototype(
    pool: &PgPool,
    req: CloneStatutoryRuleSetRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<StatutoryRuleSetSummary> {
    let dataset_key = validate_dataset_key(&req.dataset_key)?;
    if req.effective_to < req.effective_from {
        return Err(AppError::Validation(
            "Effective end date must be on or after the effective start date.".into(),
        ));
    }

    let source_url = match trim_non_empty(req.source_url.as_deref()) {
        Some(url) => Some(validate_https_url(&url)?),
        None => None,
    };
    let source_version = trim_non_empty(req.source_version.as_deref());
    let source_sha256 = match trim_non_empty(req.source_sha256.as_deref()) {
        Some(hash) => Some(validate_sha256(&hash)?),
        None => None,
    };
    let verification_notes = trim_non_empty(req.verification_notes.as_deref());

    let mut tx = pool.begin().await?;
    let source = statutory_rule_sets::find_by_id_with_counts(&mut *tx, req.source_rule_set_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Source statutory rule set not found.".into()))?;

    let target_id = statutory_rule_sets::insert_prototype(
        &mut *tx,
        &dataset_key,
        &source.rule_code,
        req.effective_from,
        Some(req.effective_to),
        source_url.as_deref(),
        source_version.as_deref(),
        source_sha256.as_deref(),
        verification_notes.as_deref(),
    )
    .await
    .map_err(map_constraint_conflict)?;

    let (copied_rows, copied_reliefs) = statutory_rule_sets::clone_domain_rows(
        &mut *tx,
        &source.rule_code,
        source.id,
        target_id,
        req.effective_from,
        req.effective_to,
    )
    .await?;

    if copied_rows == 0 {
        return Err(AppError::Validation(
            "Source statutory rule set has no rate rows to copy.".into(),
        ));
    }
    if source.rule_code == statutory_rules::PCB && copied_reliefs == 0 {
        return Err(AppError::Validation(
            "Source PCB statutory rule set has no tax reliefs to copy.".into(),
        ));
    }

    let created = statutory_rule_sets::find_by_id_with_counts(&mut *tx, target_id)
        .await?
        .ok_or_else(|| AppError::Internal("Created statutory rule set disappeared".into()))?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(actor_id),
        "statutory_rule_set_staged",
        "statutory_rule_set",
        Some(created.id),
        None,
        Some(serde_json::json!({
            "source_rule_set_id": source.id,
            "source_dataset_key": source.dataset_key,
            "dataset_key": created.dataset_key,
            "rule_code": created.rule_code,
            "effective_from": created.effective_from,
            "effective_to": created.effective_to,
            "row_count": created.row_count,
            "relief_count": created.relief_count,
        })),
        Some("Cloned statutory rule set into staged prototype"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

/// Promote a staged `prototype` rule set to `verified` after validating source
/// URL, version, SHA-256 digest, verification notes, and finite end date.
pub async fn verify_rule_set(
    pool: &PgPool,
    id: Uuid,
    req: VerifyStatutoryRuleSetRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<StatutoryRuleSetSummary> {
    let source_url = validate_https_url(&req.source_url)?;
    let source_version = trim_non_empty(Some(&req.source_version)).ok_or_else(|| {
        AppError::Validation("Source version is required for verification.".into())
    })?;
    let source_sha256 = validate_sha256(&req.source_sha256)?;
    let verification_notes = trim_non_empty(Some(&req.verification_notes)).ok_or_else(|| {
        AppError::Validation("Verification notes are required for verification.".into())
    })?;

    let mut tx = pool.begin().await?;
    let existing = statutory_rule_sets::find_by_id_with_counts(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Statutory rule set not found.".into()))?;

    if existing.status != "prototype" {
        return Err(AppError::Validation(format!(
            "Only prototype statutory rule sets can be verified (current status: '{}').",
            existing.status
        )));
    }
    if existing.dataset_key.starts_with("legacy-prototype-") {
        return Err(AppError::Validation(
            "Dataset keys starting with 'legacy-prototype-' cannot be created or verified.".into(),
        ));
    }
    if existing.row_count == 0 {
        return Err(AppError::Validation(
            "Cannot verify a statutory rule set that has zero rate rows.".into(),
        ));
    }
    if existing.rule_code == statutory_rules::PCB && existing.relief_count == 0 {
        return Err(AppError::Validation(
            "Cannot verify a PCB statutory rule set that has zero tax reliefs.".into(),
        ));
    }
    if req.effective_to < existing.effective_from {
        return Err(AppError::Validation(
            "Effective end date must be on or after the effective start date.".into(),
        ));
    }

    statutory_rule_sets::mark_verified(
        &mut *tx,
        id,
        req.effective_to,
        &source_url,
        &source_version,
        &source_sha256,
        &verification_notes,
    )
    .await
    .map_err(map_constraint_conflict)?;

    let updated = statutory_rule_sets::find_by_id_with_counts(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::Internal("Verified statutory rule set disappeared".into()))?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(actor_id),
        "statutory_rule_set_verified",
        "statutory_rule_set",
        Some(updated.id),
        Some(serde_json::json!({
            "status": existing.status,
            "effective_to": existing.effective_to,
        })),
        Some(serde_json::json!({
            "dataset_key": updated.dataset_key,
            "rule_code": updated.rule_code,
            "status": updated.status,
            "effective_from": updated.effective_from,
            "effective_to": updated.effective_to,
            "source_url": updated.source_url,
            "source_version": updated.source_version,
            "source_sha256": updated.source_sha256,
        })),
        Some("Verified statutory rule set for automatic payroll use"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

/// Retire an active or prototype statutory rule set.
pub async fn retire_rule_set(
    pool: &PgPool,
    id: Uuid,
    req: RetireStatutoryRuleSetRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<StatutoryRuleSetSummary> {
    let reason = trim_non_empty(req.reason.as_deref());

    let mut tx = pool.begin().await?;
    let existing = statutory_rule_sets::find_by_id_with_counts(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Statutory rule set not found.".into()))?;

    if existing.status == "retired" {
        return Err(AppError::Validation(
            "This statutory rule set is already retired.".into(),
        ));
    }

    let merged_notes = match (&existing.verification_notes, &reason) {
        (Some(prev), Some(r)) if !prev.trim().is_empty() => Some(format!("{prev}\nRetired: {r}")),
        (_, Some(r)) => Some(format!("Retired: {r}")),
        (prev, None) => prev.clone(),
    };

    statutory_rule_sets::mark_retired(&mut *tx, id, merged_notes.as_deref()).await?;

    let updated = statutory_rule_sets::find_by_id_with_counts(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::Internal("Retired statutory rule set disappeared".into()))?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(actor_id),
        "statutory_rule_set_retired",
        "statutory_rule_set",
        Some(updated.id),
        Some(serde_json::json!({ "status": existing.status })),
        Some(serde_json::json!({
            "dataset_key": updated.dataset_key,
            "rule_code": updated.rule_code,
            "status": updated.status,
            "reason": reason,
        })),
        Some("Retired statutory rule set"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

/// Inner transactional implementation for `set_pcb_calculator_gate`, exposed as
/// `pub(crate)` so tests can exercise gate-closing and precondition paths inside
/// a rolled-back transaction without mutating global test DB state.
pub(crate) async fn set_pcb_calculator_gate_tx(
    tx: &mut Transaction<'_, Postgres>,
    req: &SetPcbGateRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<String> {
    let note = trim_non_empty(req.confirmation_note.as_deref());
    if req.enabled {
        let valid_note = note.as_deref().is_some_and(|n| n.chars().count() >= 10);
        if !valid_note {
            return Err(AppError::Validation(
                "Enabling automatic PCB requires a confirmation note of at least 10 characters referencing LHDN MTD verification.".into(),
            ));
        }
        if !statutory_rule_sets::has_any_verified_for_domain(&mut **tx, statutory_rules::PCB)
            .await?
        {
            return Err(AppError::Validation(
                "Cannot enable automatic PCB before at least one PCB statutory rule set is verified.".into(),
            ));
        }
    }

    let previous = platform_settings::get_value(&mut **tx, PCB_CALCULATOR_STATUS_KEY)
        .await?
        .unwrap_or_else(|| "disabled".to_string());
    let next_value = if req.enabled { "enabled" } else { "disabled" };

    platform_settings::set_value(
        &mut **tx,
        PCB_CALCULATOR_STATUS_KEY,
        next_value,
        Some(actor_id),
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut **tx,
        None,
        Some(actor_id),
        "pcb_calculator_gate_updated",
        "platform_setting",
        None,
        Some(serde_json::json!({ "pcb_calculator_status": previous })),
        Some(serde_json::json!({
            "pcb_calculator_status": next_value,
            "confirmation_note": note,
        })),
        Some("Updated automatic PCB calculator gate status"),
        audit_meta,
    )
    .await?;

    Ok(next_value.to_string())
}

/// Toggle `platform_settings.pcb_calculator_status` between `'enabled'` and `'disabled'`.
pub async fn set_pcb_calculator_gate(
    pool: &PgPool,
    req: SetPcbGateRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<String> {
    let mut tx = pool.begin().await?;
    let next_value = set_pcb_calculator_gate_tx(&mut tx, &req, actor_id, audit_meta).await?;
    tx.commit().await?;
    Ok(next_value)
}
