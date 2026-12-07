use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::company::{
    Company, CompanyStats, CreateCompanyRequest, ThemeConfigResponse, UpdateCompanyRequest,
    UpdateThemeConfigRequest,
};
use crate::repositories::{companies, documents, employees, payroll_groups, platform_settings};
use crate::services::audit_service::{self, AuditRequestMeta};

pub const VALID_FESTIVE_THEMES: &[&str] = &[
    "none",
    "auto",
    "christmas",
    "new_year",
    "chinese_new_year",
    "hari_raya",
    "deepavali",
];

pub const VALID_COMPANY_FESTIVE_THEMES: &[&str] = &[
    "inherit",
    "none",
    "auto",
    "christmas",
    "new_year",
    "chinese_new_year",
    "hari_raya",
    "deepavali",
];

pub const PLATFORM_FESTIVE_THEME_KEY: &str = "festive_theme";
pub const PLATFORM_FESTIVE_MOTION_KEY: &str = "festive_motion_enabled";

pub fn validate_festive_theme(theme: &str) -> AppResult<()> {
    if VALID_FESTIVE_THEMES.contains(&theme) {
        Ok(())
    } else {
        Err(AppError::Validation(
            "Festive theme must be one of: none, auto, christmas, new_year, chinese_new_year, hari_raya, deepavali"
                .into(),
        ))
    }
}

pub fn validate_company_festive_theme(theme: &str) -> AppResult<()> {
    if VALID_COMPANY_FESTIVE_THEMES.contains(&theme) {
        Ok(())
    } else {
        Err(AppError::Validation(
            "Festive theme must be one of: inherit, none, auto, christmas, new_year, chinese_new_year, hari_raya, deepavali"
                .into(),
        ))
    }
}

pub async fn get_company(pool: &PgPool, company_id: Uuid) -> AppResult<Company> {
    companies::get(pool, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))
}

pub async fn create_company(
    pool: &PgPool,
    req: CreateCompanyRequest,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Company> {
    if req.name.trim().is_empty() {
        return Err(AppError::BadRequest("Company name is required".into()));
    }
    let mut tx = pool.begin().await?;
    let company = companies::insert(&mut *tx, &req, created_by).await?;
    companies::provision_defaults(&mut *tx, company.id, Some(created_by)).await?;
    crate::repositories::user_companies::insert(&mut *tx, created_by, company.id).await?;
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company.id),
        Some(created_by),
        "create_company",
        "company",
        Some(company.id),
        None,
        Some(serde_json::to_value(&company).unwrap_or_default()),
        Some(&format!("Created company '{}'", company.name)),
        audit_meta,
    )
    .await?;
    tx.commit().await?;
    Ok(company)
}

pub async fn list_companies(pool: &PgPool) -> AppResult<Vec<Company>> {
    companies::list(pool).await
}

pub async fn update_company(
    pool: &PgPool,
    company_id: Uuid,
    req: UpdateCompanyRequest,
    updated_by: Uuid,
    access: &crate::models::upload::UploadAccess,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Company> {
    if req.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(AppError::BadRequest("Company name cannot be empty".into()));
    }
    if req
        .unpaid_leave_divisor
        .is_some_and(|divisor| !(1..=31).contains(&divisor))
    {
        return Err(AppError::BadRequest(
            "Unpaid leave divisor must be between 1 and 31".into(),
        ));
    }
    if req
        .bank_originator_code
        .as_deref()
        .is_some_and(|c| c.trim().chars().count() > 50)
    {
        return Err(AppError::Validation(
            "Bank originator code must be at most 50 characters".into(),
        ));
    }
    if req
        .payslip_pdf_password_mode
        .as_deref()
        .is_some_and(|m| !matches!(m, "none" | "ic_last6"))
    {
        return Err(AppError::Validation(
            "Payslip PDF password mode must be 'none' or 'ic_last6'".into(),
        ));
    }
    if let Some(theme) = req.festive_theme.as_deref() {
        validate_company_festive_theme(theme)?;
    }

    let logo_url = req.logo_url.as_deref().filter(|s| !s.trim().is_empty());
    crate::core::upload_path::validate_optional_file_url(logo_url)?;
    crate::services::upload_service::ensure_upload_attach_authorized(pool, access, logo_url, false)
        .await?;

    // The company profile carries the EPF/SOCSO/EIS employer numbers and the
    // unpaid-leave divisor that every payroll run reads, so a change here moves
    // money. Capture the prior state for the before/after pair.
    let existing = companies::get(pool, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let company = companies::update(pool, company_id, &req, updated_by)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update",
        "company",
        Some(company_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&company).unwrap_or_default()),
        Some("Company profile updated"),
        audit_meta,
    )
    .await;

    Ok(company)
}

pub async fn get_company_stats(pool: &PgPool, company_id: Uuid) -> AppResult<CompanyStats> {
    let (total_employees, total_departments) =
        employees::count_active_and_departments(pool, company_id).await?;
    Ok(CompanyStats {
        total_employees,
        total_departments,
        total_payroll_groups: payroll_groups::count_active(pool, company_id).await?,
        total_documents: documents::count_active(pool, company_id).await?,
    })
}

/// Hard-delete a company and all of its data, in dependency order, inside one
/// transaction. The multi-table cascade lives in `companies::delete_cascade`.
pub async fn delete_company(
    pool: &PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let existing = companies::get(&mut *tx, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let (deleted, stored_files) =
        companies::delete_cascade_for_actor(&mut tx, company_id, Some(actor_id)).await?;
    if deleted == 0 {
        return Err(AppError::NotFound("Company not found".into()));
    }

    tx.commit().await?;

    // Record a platform-scoped audit entry (`company_id = None`) AFTER the cascade
    // commits so the deletion event survives the tenant wipe.
    let _ = audit_service::log_action_with_metadata(
        pool,
        None,
        Some(actor_id),
        "delete_company",
        "company",
        Some(company_id),
        Some(serde_json::json!({
            "id": existing.id,
            "name": existing.name,
            "registration_number": existing.registration_number,
        })),
        None,
        Some(&format!(
            "Deleted company '{}' ({})",
            existing.name, company_id
        )),
        audit_meta,
    )
    .await;

    for stored_name in stored_files {
        if let Ok(path) = crate::core::upload_path::stored_path(&stored_name)
            && let Ok(confined) = crate::core::upload_path::confine_existing_file(&path)
        {
            let _ = tokio::fs::remove_file(&confined).await;
        }
    }

    Ok(())
}

async fn resolve_company_theme_response(
    pool: &PgPool,
    configured_theme: String,
    configured_motion: bool,
) -> AppResult<ThemeConfigResponse> {
    if configured_theme == "inherit" {
        let platform = get_platform_theme(pool).await?;
        Ok(ThemeConfigResponse {
            festive_theme: "inherit".into(),
            festive_motion_enabled: platform.festive_motion_enabled,
            effective_festive_theme: platform.effective_festive_theme,
            effective_festive_motion_enabled: platform.effective_festive_motion_enabled,
            inherits_platform: true,
        })
    } else {
        Ok(ThemeConfigResponse {
            effective_festive_theme: configured_theme.clone(),
            effective_festive_motion_enabled: configured_motion,
            festive_theme: configured_theme,
            festive_motion_enabled: configured_motion,
            inherits_platform: false,
        })
    }
}

pub async fn get_company_theme(pool: &PgPool, company_id: Uuid) -> AppResult<ThemeConfigResponse> {
    let (festive_theme, festive_motion_enabled) = companies::get_theme(pool, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;
    resolve_company_theme_response(pool, festive_theme, festive_motion_enabled).await
}

pub async fn update_company_theme(
    pool: &PgPool,
    company_id: Uuid,
    req: UpdateThemeConfigRequest,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ThemeConfigResponse> {
    let theme = req.festive_theme.as_deref().map(str::trim);
    if let Some(value) = theme {
        validate_company_festive_theme(value)?;
    }

    let before = companies::get_theme(pool, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let (festive_theme, festive_motion_enabled) = companies::set_theme(
        pool,
        company_id,
        theme,
        req.festive_motion_enabled,
        updated_by,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let after = resolve_company_theme_response(pool, festive_theme, festive_motion_enabled).await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update_theme",
        "company",
        Some(company_id),
        Some(serde_json::json!({
            "festive_theme": before.0,
            "festive_motion_enabled": before.1,
        })),
        Some(serde_json::to_value(&after).unwrap_or_default()),
        Some(&format!(
            "Updated company seasonal theme to '{}' (motion: {})",
            after.festive_theme, after.festive_motion_enabled
        )),
        audit_meta,
    )
    .await;

    Ok(after)
}

fn parse_platform_theme_rows(rows: Vec<(String, String)>) -> ThemeConfigResponse {
    let mut festive_theme = "none".to_string();
    let mut festive_motion_enabled = true;
    for (k, v) in rows {
        match k.as_str() {
            PLATFORM_FESTIVE_THEME_KEY => {
                let trimmed = v.trim();
                if VALID_FESTIVE_THEMES.contains(&trimmed) {
                    festive_theme = trimmed.to_string();
                }
            }
            PLATFORM_FESTIVE_MOTION_KEY => {
                festive_motion_enabled =
                    !matches!(v.trim().to_ascii_lowercase().as_str(), "false" | "0" | "no");
            }
            _ => {}
        }
    }
    ThemeConfigResponse {
        effective_festive_theme: festive_theme.clone(),
        effective_festive_motion_enabled: festive_motion_enabled,
        festive_theme,
        festive_motion_enabled,
        inherits_platform: false,
    }
}

pub async fn get_platform_theme(pool: &PgPool) -> AppResult<ThemeConfigResponse> {
    let rows = platform_settings::get_values_for_keys(
        pool,
        &[PLATFORM_FESTIVE_THEME_KEY, PLATFORM_FESTIVE_MOTION_KEY],
    )
    .await?;
    Ok(parse_platform_theme_rows(rows))
}

pub async fn update_platform_theme(
    pool: &PgPool,
    req: UpdateThemeConfigRequest,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ThemeConfigResponse> {
    let theme = req.festive_theme.as_deref().map(str::trim);
    if let Some(value) = theme {
        validate_festive_theme(value)?;
    }

    let mut tx = pool.begin().await?;
    let existing_rows = platform_settings::get_values_for_keys(
        &mut *tx,
        &[PLATFORM_FESTIVE_THEME_KEY, PLATFORM_FESTIVE_MOTION_KEY],
    )
    .await?;
    let before = parse_platform_theme_rows(existing_rows);

    let next_theme = theme.unwrap_or(&before.festive_theme).to_string();
    let next_motion = req
        .festive_motion_enabled
        .unwrap_or(before.festive_motion_enabled);

    platform_settings::set_value(
        &mut *tx,
        PLATFORM_FESTIVE_THEME_KEY,
        &next_theme,
        Some(updated_by),
    )
    .await?;
    platform_settings::set_value(
        &mut *tx,
        PLATFORM_FESTIVE_MOTION_KEY,
        if next_motion { "true" } else { "false" },
        Some(updated_by),
    )
    .await?;

    let after = ThemeConfigResponse {
        effective_festive_theme: next_theme.clone(),
        effective_festive_motion_enabled: next_motion,
        festive_theme: next_theme,
        festive_motion_enabled: next_motion,
        inherits_platform: false,
    };

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(updated_by),
        "update_platform_theme",
        "platform_setting",
        None,
        Some(serde_json::to_value(&before).unwrap_or_default()),
        Some(serde_json::to_value(&after).unwrap_or_default()),
        Some(&format!(
            "Updated platform default theme to '{}' (motion: {})",
            after.festive_theme, after.festive_motion_enabled
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(after)
}
