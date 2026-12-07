use std::time::Duration;

use axum::{Json, extract::State, http::HeaderMap, response::Response};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
use crate::core::error::{AppError, AppResult};
use crate::models::company::{
    Company, CompanyStats, ThemeConfigResponse, UpdateCompanyRequest, UpdateThemeConfigRequest,
};
use crate::services::{audit_service::AuditRequestMeta, company_service};

fn request_touches_theme_fields(req: &UpdateCompanyRequest) -> bool {
    req.festive_theme.is_some() || req.festive_motion_enabled.is_some()
}

fn request_touches_payroll_fields(req: &UpdateCompanyRequest) -> bool {
    req.tax_number.is_some()
        || req.epf_number.is_some()
        || req.socso_code.is_some()
        || req.eis_code.is_some()
        || req.hrdf_number.is_some()
        || req.hrdf_enabled.is_some()
        || req.unpaid_leave_divisor.is_some()
        || req.clear_unpaid_leave_divisor == Some(true)
        || req.bank_originator_code.is_some()
        || req.payslip_mask_sensitive.is_some()
        || req.payslip_pdf_password_mode.is_some()
}

fn redact_payroll_fields(company: &mut Company) {
    company.tax_number = None;
    company.epf_number = None;
    company.socso_code = None;
    company.eis_code = None;
    company.hrdf_number = None;
    company.hrdf_enabled = None;
    company.unpaid_leave_divisor = None;
    company.bank_originator_code = None;
    company.payslip_mask_sensitive = false;
    company.payslip_pdf_password_mode = "none".into();
}

pub async fn get(State(state): State<AppState>, auth: AuthUser) -> AppResult<Json<Company>> {
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut company = company_service::get_company(&state.pool, company_id).await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut company);
    }
    Ok(Json(company))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<UpdateCompanyRequest>,
) -> AppResult<Json<Company>> {
    auth.require_permission(Permission::ManageCompanySettings)?;
    if request_touches_theme_fields(&req) && !auth.has_any_role(&["super_admin", "admin"]) {
        return Err(AppError::Forbidden(
            "Only administrators can change the company theme".into(),
        ));
    }
    if request_touches_payroll_fields(&req) && !auth.is_payroll_privileged() {
        return Err(AppError::Forbidden(
            "Payroll settings not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let mut company = company_service::update_company(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        &access,
        Some(&audit_meta),
    )
    .await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut company);
    }
    state.cache.invalidate_company(company_id);

    Ok(Json(company))
}

pub async fn stats(State(state): State<AppState>, auth: AuthUser) -> AppResult<Json<CompanyStats>> {
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let stats = company_service::get_company_stats(&state.pool, company_id).await?;
    Ok(Json(stats))
}

pub async fn get_theme(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> AppResult<Response> {
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let key = format!("company_theme:{company_id}");
    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let theme = company_service::get_company_theme(&state.pool, company_id).await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "company_theme",
                &theme,
                Duration::from_secs(300),
            )?
        }
    };
    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
}

pub async fn update_theme(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<UpdateThemeConfigRequest>,
) -> AppResult<Json<ThemeConfigResponse>> {
    auth.require_permission(Permission::ManageCompanySettings)?;
    if !auth.has_any_role(&["super_admin", "admin"]) {
        return Err(AppError::Forbidden(
            "Only administrators can change the company theme".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let theme = company_service::update_company_theme(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state.cache.invalidate_company(company_id);
    Ok(Json(theme))
}
