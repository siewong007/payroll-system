use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult, multipart_error, payload_too_large};
use crate::core::extract::ValidatedJson;
use crate::models::audit::AuditRequestMeta;
use crate::models::background_job::BackgroundJob;
use crate::models::backup::{CompanyBackup, ExportBackupRequest, ImportResult};
use crate::services::{backup_service, job_service};

/// Largest backup document this endpoint will accept. A backup carries every
/// payroll row a tenant has ever produced, so the export can genuinely reach
/// tens of megabytes — the point of stating it here is that
/// [`BACKUP_REQUEST_MAX_BYTES`] is derived from it and cannot drift.
pub const BACKUP_FILE_MAX_BYTES: usize = 100 * 1024 * 1024;

/// The request ceiling attached to `/admin/backup/import` in `routes/mod.rs`:
/// the file plus a megabyte of slack for the multipart envelope and the
/// `create_new` / `company_id` text fields. Without this the route inherited
/// axum's 2 MiB default and rejected any real backup before the handler ran.
pub const BACKUP_REQUEST_MAX_BYTES: usize = BACKUP_FILE_MAX_BYTES + 1024 * 1024;

/// A company backup carries payroll_runs/items/entries, salary_history and raw
/// employee rows (bank account, IC, TIN), and import overwrites those tables.
/// `Permission::ManageBackups` is granted to `super_admin` alone.
///
/// This previously required `ViewPayroll` *and* membership of
/// `super_admin`/`admin`. Since `admin` is deliberately excluded from
/// `ViewPayroll`, the `admin` branch was unreachable, and `payroll_admin` /
/// `finance` cleared the first check only to fail the second — so the effective
/// roster was already `super_admin` alone. That is now stated directly instead
/// of emerging from two checks that contradict each other.
fn require_backup_admin(auth: &AuthUser) -> AppResult<(Option<Uuid>, Uuid)> {
    auth.require_permission(Permission::ManageBackups)?;
    if !auth.is_super_admin() {
        return Err(AppError::Forbidden("Super admin access required".into()));
    }
    Ok((auth.0.company_id, auth.0.sub))
}

pub async fn export_company(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<ExportBackupRequest>,
) -> Result<impl IntoResponse, AppError> {
    let (user_company_id, user_id) = require_backup_admin(&auth)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        Some(&req.actor_password),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;

    let company_id = if auth.has_any_role(&["super_admin"]) {
        req.company_id.ok_or_else(|| {
            AppError::BadRequest("company_id is required for super_admin backup export".into())
        })?
    } else {
        user_company_id.ok_or_else(|| {
            AppError::Forbidden("No company assigned for company backup export".into())
        })?
    };

    let backup = backup_service::export_company(&state.pool, company_id).await?;

    let json = serde_json::to_vec(&backup)
        .map_err(|e| AppError::Internal(format!("Serialization failed: {}", e)))?;

    let employee_count = backup.employees.len();
    let payroll_run_count = backup.payroll_runs.len();
    let filename = format!(
        "backup_{}_{}.json",
        backup
            .metadata
            .source_company_name
            .replace(' ', "_")
            .replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', ""),
        crate::core::datetime::format_backup_stamp(OffsetDateTime::now_utc())
    );
    drop(backup);

    // Best-effort (the dump itself already succeeded), but never silent: a
    // full tenant dump — bank accounts, ICs, TINs — must show up in the
    // target company's audit trail even when everything else about the
    // request went right.
    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(user_id),
        "export",
        "company_backup",
        Some(company_id),
        None::<serde_json::Value>,
        Some(serde_json::json!({
            "bytes": json.len(),
            "employees": employee_count,
            "payroll_runs": payroll_run_count,
            "filename": filename,
        })),
        Some("Company backup exported"),
        Some(&audit_meta),
    )
    .await;

    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename),
            ),
        ],
        json,
    ))
}

struct ParsedBackupImport {
    admin_company_id: Option<Uuid>,
    user_id: Uuid,
    backup: CompanyBackup,
    target_company_id: Option<Uuid>,
}

async fn parse_backup_import_request(
    state: &AppState,
    auth: &AuthUser,
    audit_meta: &AuditRequestMeta,
    mut multipart: Multipart,
) -> AppResult<ParsedBackupImport> {
    let (admin_company_id, user_id) = require_backup_admin(auth)?;

    let mut file_data: Option<Bytes> = None;
    let mut requested_company_id: Option<Uuid> = None;
    let mut create_new = false;
    let mut actor_password: Option<String> = None;
    let mut actor_totp_code: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e, "the upload", BACKUP_REQUEST_MAX_BYTES))?
    {
        if field.name() == Some("create_new") {
            let value = field
                .text()
                .await
                .map_err(|e| multipart_error(&e, "create_new", BACKUP_REQUEST_MAX_BYTES))?;
            create_new = value.trim().eq_ignore_ascii_case("true");
        } else if field.name() == Some("company_id") {
            let value = field
                .text()
                .await
                .map_err(|e| multipart_error(&e, "company_id", BACKUP_REQUEST_MAX_BYTES))?;
            requested_company_id = Some(
                Uuid::parse_str(value.trim())
                    .map_err(|_| AppError::BadRequest("company_id must be a valid UUID".into()))?,
            );
        } else if field.name() == Some("actor_password") {
            actor_password =
                Some(field.text().await.map_err(|e| {
                    multipart_error(&e, "actor_password", BACKUP_REQUEST_MAX_BYTES)
                })?);
        } else if field.name() == Some("actor_totp_code") {
            actor_totp_code =
                Some(field.text().await.map_err(|e| {
                    multipart_error(&e, "actor_totp_code", BACKUP_REQUEST_MAX_BYTES)
                })?);
        } else if field.name() == Some("file") {
            let file_name = field.file_name().unwrap_or("upload").to_string();
            if !file_name.ends_with(".json") {
                return Err(AppError::BadRequest(
                    "Please upload a .json backup file.".into(),
                ));
            }

            let data = field
                .bytes()
                .await
                .map_err(|e| multipart_error(&e, "the file data", BACKUP_REQUEST_MAX_BYTES))?;

            if data.len() > BACKUP_FILE_MAX_BYTES {
                return Err(payload_too_large("The backup file", BACKUP_FILE_MAX_BYTES));
            }

            file_data = Some(data);
        }
    }

    crate::handlers::auth::require_step_up(
        state,
        auth,
        actor_password.as_deref(),
        actor_totp_code.as_deref(),
        Some(audit_meta),
    )
    .await?;

    let data = file_data
        .ok_or_else(|| AppError::BadRequest("No file uploaded. Include a 'file' field.".into()))?;

    let backup: CompanyBackup = serde_json::from_slice(&data)
        .map_err(|e| AppError::BadRequest(format!("Invalid backup file: {}", e)))?;
    drop(data);

    let target_company_id = if auth.has_any_role(&["super_admin"]) {
        if create_new {
            if requested_company_id.is_some() {
                return Err(AppError::BadRequest(
                    "Choose either an existing target company or create a new company, not both."
                        .into(),
                ));
            }
            None
        } else {
            Some(requested_company_id.ok_or_else(|| {
                AppError::BadRequest(
                    "Select an existing target company or explicitly choose to create a new one."
                        .into(),
                )
            })?)
        }
    } else {
        if create_new {
            return Err(AppError::Forbidden(
                "Only super admins can create a company from a backup.".into(),
            ));
        }
        Some(admin_company_id.ok_or_else(|| {
            AppError::Forbidden("No company assigned for a company-scoped import".into())
        })?)
    };

    Ok(ParsedBackupImport {
        admin_company_id,
        user_id,
        backup,
        target_company_id,
    })
}

pub async fn import_company(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    multipart: Multipart,
) -> AppResult<Json<ImportResult>> {
    let parsed = parse_backup_import_request(&state, &auth, &audit_meta, multipart).await?;
    let result = backup_service::import_company(
        &state.pool,
        parsed.backup,
        parsed.target_company_id,
        parsed.user_id,
        Some(&audit_meta),
    )
    .await?;
    state.cache.invalidate_company(result.new_company_id);

    Ok(Json(result))
}

pub async fn import_company_async(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    multipart: Multipart,
) -> AppResult<(StatusCode, Json<BackgroundJob>)> {
    let parsed = parse_backup_import_request(&state, &auth, &audit_meta, multipart).await?;
    let job_company_id = parsed
        .admin_company_id
        .or(parsed.target_company_id)
        .ok_or_else(|| AppError::Forbidden("No active company context for job polling".into()))?;
    let job = job_service::submit_backup_import(
        &state.pool,
        state.cache.clone(),
        job_company_id,
        parsed.user_id,
        parsed.backup,
        parsed.target_company_id,
        audit_meta,
    )
    .await?;

    Ok((StatusCode::ACCEPTED, Json(job)))
}
