use axum::{
    Json,
    extract::{Path, Query, State},
};
use time::OffsetDateTime;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::report::{
    DateRangeQuery, EaFormQuery, ExportFormatQuery, YearFormatQuery, YearMaxItemsQuery,
    YearMonthQuery, YearQuery,
};
use crate::services::cp22_service;
use crate::services::report_service::{self, *};

fn current_year_month() -> (i32, i32) {
    let now = OffsetDateTime::now_utc().date();
    (now.year(), now.month() as i32)
}

fn current_year() -> i32 {
    current_year_month().0
}

#[allow(clippy::too_many_arguments)]
async fn audit_report_download(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    actor_id: uuid::Uuid,
    action: &str,
    entity_type: &str,
    entity_id: Option<uuid::Uuid>,
    metadata: serde_json::Value,
    summary: &str,
    audit_meta: &crate::services::audit_service::AuditRequestMeta,
) {
    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        action,
        entity_type,
        entity_id,
        None,
        Some(metadata),
        Some(summary),
        Some(audit_meta),
    )
    .await;
}

pub async fn report_periods(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ReportPeriodsResponse>> {
    let company_id = auth.authorize(Permission::ViewReports)?;
    let include_payroll = auth.can(Permission::ViewPayroll);
    let include_ea = auth.can(Permission::ViewStatutoryExports);
    let periods =
        report_service::report_periods_scoped(&state.pool, company_id, include_payroll, include_ea)
            .await?;
    Ok(Json(periods))
}

pub async fn payroll_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<Vec<PayrollSummaryRow>>> {
    let company_id = auth.authorize(Permission::ViewPayroll)?;
    let year = q.year.unwrap_or_else(current_year);
    let rows = report_service::payroll_summary(&state.pool, company_id, year).await?;
    Ok(Json(rows))
}

pub async fn payroll_by_department(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> AppResult<Json<Vec<DepartmentPayrollRow>>> {
    let company_id = auth.authorize(Permission::ViewPayroll)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let rows = report_service::payroll_by_department(&state.pool, company_id, year, month).await?;
    Ok(Json(rows))
}

pub async fn leave_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<Vec<LeaveReportRow>>> {
    let company_id = auth.authorize(Permission::ViewReports)?;
    let year = q.year.unwrap_or_else(current_year);
    let rows = report_service::leave_report(&state.pool, company_id, year).await?;
    Ok(Json(rows))
}

pub async fn claims_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<DateRangeQuery>,
) -> AppResult<Json<Vec<ClaimsReportRow>>> {
    let company_id = auth.authorize(Permission::ViewReports)?;
    let current_year = current_year();
    let start = q.start_date.unwrap_or(
        crate::core::datetime::ymd(current_year, 1, 1)
            .ok_or_else(|| crate::core::error::AppError::BadRequest("Invalid year".into()))?,
    );
    let end = q.end_date.unwrap_or(
        crate::core::datetime::ymd(current_year, 12, 31)
            .ok_or_else(|| crate::core::error::AppError::BadRequest("Invalid year".into()))?,
    );
    if start > end {
        return Err(crate::core::error::AppError::BadRequest(
            "start_date must be on or before end_date".into(),
        ));
    }
    if (end - start).whole_days() > 366 {
        return Err(crate::core::error::AppError::BadRequest(
            "Claims report date range cannot exceed 366 days".into(),
        ));
    }
    let rows = report_service::claims_report(&state.pool, company_id, start, end).await?;
    Ok(Json(rows))
}

pub async fn statutory_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> AppResult<Json<Vec<StatutoryReportRow>>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let rows = report_service::statutory_report(&state.pool, company_id, year, month).await?;
    Ok(Json(rows))
}

// ─── Statutory File Exports ───

use crate::services::ea_form_service;
use crate::services::statutory_export_service;

pub async fn export_epf(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<ExportFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let file = statutory_export_service::export_epf_with_format(
        &state.pool,
        company_id,
        year,
        month,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "epf", "format": file.format, "year": year, "month": month, "bytes": file.bytes.len() }),
        &format!("Exported EPF ({}) file for {year}-{month:02}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_socso(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<ExportFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let file = statutory_export_service::export_socso_with_format(
        &state.pool,
        company_id,
        year,
        month,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "socso", "format": file.format, "year": year, "month": month, "bytes": file.bytes.len() }),
        &format!("Exported SOCSO ({}) file for {year}-{month:02}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_eis(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<ExportFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let file = statutory_export_service::export_eis_with_format(
        &state.pool,
        company_id,
        year,
        month,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "eis", "format": file.format, "year": year, "month": month, "bytes": file.bytes.len() }),
        &format!("Exported EIS ({}) file for {year}-{month:02}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_pcb(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<ExportFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let file = statutory_export_service::export_pcb_with_format(
        &state.pool,
        company_id,
        year,
        month,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "pcb_cp39", "format": file.format, "year": year, "month": month, "bytes": file.bytes.len() }),
        &format!("Exported PCB ({}) file for {year}-{month:02}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_lindung_24h(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes =
        statutory_export_service::export_lindung_24h(&state.pool, company_id, year, month).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "lindung_24h", "year": year, "month": month, "bytes": bytes.len() }),
        &format!("Exported LINDUNG 24/7 file for {year}-{month:02}"),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"LINDUNG_24H_Export_{}_{:02}.csv\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn form_e_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<crate::models::statutory::FormESummary>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    Ok(Json(
        statutory_export_service::get_form_e_summary(&state.pool, company_id, year).await?,
    ))
}

pub async fn hrdf_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> AppResult<Json<crate::models::statutory::HrdfSummaryReport>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    Ok(Json(
        statutory_export_service::get_hrdf_summary(&state.pool, company_id, year, month).await?,
    ))
}

pub async fn export_hrdf(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<ExportFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let file = statutory_export_service::export_hrdf_with_format(
        &state.pool,
        company_id,
        year,
        month,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "hrdf", "format": file.format, "year": year, "month": month, "bytes": file.bytes.len() }),
        &format!("Exported HRD Corp levy ({}) file for {year}-{month:02}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_cp8d(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearFormatQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let file = statutory_export_service::export_cp8d_with_format(
        &state.pool,
        company_id,
        year,
        q.format.as_deref(),
    )
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "export",
        "statutory_export",
        None,
        serde_json::json!({ "export": "cp8d", "format": file.format, "year": year, "bytes": file.bytes.len() }),
        &format!("Exported CP8D Form E ({}) file for {year}", file.format),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.filename),
        )
        .body(Body::from(file.bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn statutory_preflight(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> AppResult<Json<crate::models::statutory::StatutoryPreflightReport>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    Ok(Json(
        statutory_export_service::statutory_preflight(&state.pool, company_id, year, month).await?,
    ))
}

// ─── EA Form ───

pub async fn list_ea_employees(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<Vec<ea_form_service::EaEmployeeSummary>>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let rows = ea_form_service::list_employees_for_ea(&state.pool, company_id, year).await?;
    Ok(Json(rows))
}

pub async fn get_ea_form(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<EaFormQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let employee_id = q.employee_id.ok_or_else(|| {
        crate::core::error::AppError::BadRequest("employee_id is required".into())
    })?;

    let data =
        ea_form_service::get_ea_form_data(&state.pool, company_id, employee_id, year).await?;
    let filename = ea_form_service::safe_ea_filename(year, &data.employee_number);
    let bytes = crate::services::payslip_pdf_service::run_pdf_render(move || {
        ea_form_service::generate_ea_form_pdf(&data)
    })
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "ea_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "year": year, "bytes": bytes.len() }),
        &format!("Downloaded EA Form PDF for {year}"),
        &audit_meta,
    )
    .await;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_ea_form_batch(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let bytes = ea_form_service::generate_batch_ea_zip(&state.pool, company_id, year).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "ea_form_batch",
        None,
        serde_json::json!({ "year": year, "bytes": bytes.len() }),
        &format!("Downloaded batch EA Forms ZIP for {year}"),
        &audit_meta,
    )
    .await;
    let filename = format!("EA_Forms_{}.zip", year);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_cp22_form(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(employee_id): Path<uuid::Uuid>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let data =
        cp22_service::get_cp22_data(&state.pool, company_id, employee_id, hide_archived).await?;
    let filename = cp22_service::safe_cp22_filename("CP22", &data.employee_number, None);
    let bytes = crate::services::payslip_pdf_service::run_pdf_render(move || {
        cp22_service::generate_cp22_pdf(&data)
    })
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "cp22_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "bytes": bytes.len() }),
        "Downloaded Form CP22 PDF",
        &audit_meta,
    )
    .await;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_cp22a_form(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(employee_id): Path<uuid::Uuid>,
    Query(q): Query<YearQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let data =
        cp22_service::get_cp22a_data(&state.pool, company_id, employee_id, q.year, hide_archived)
            .await?;
    let tax_year = data.tax_year;
    let filename =
        cp22_service::safe_cp22_filename("CP22A", &data.base.employee_number, Some(tax_year));
    let bytes = crate::services::payslip_pdf_service::run_pdf_render(move || {
        cp22_service::generate_cp22a_pdf(&data)
    })
    .await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "cp22a_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "year": tax_year, "bytes": bytes.len() }),
        &format!("Downloaded Form CP22A PDF for {tax_year}"),
        &audit_meta,
    )
    .await;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_form_e_pdf(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let (bytes, filename) =
        ea_form_service::generate_form_e_pdf(&state.pool, company_id, year).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "form_e_pdf",
        None,
        serde_json::json!({ "year": year, "bytes": bytes.len() }),
        &format!("Downloaded Form E Cover PDF for {year}"),
        &audit_meta,
    )
    .await;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_ea_form_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<EaFormQuery>,
) -> AppResult<Json<crate::models::ea_form::EaFormData>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let employee_id = q.employee_id.ok_or_else(|| {
        crate::core::error::AppError::BadRequest("employee_id is required".into())
    })?;

    let data =
        ea_form_service::get_ea_form_data(&state.pool, company_id, employee_id, year).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "ea_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "year": year, "render_mode": "client_wasm" }),
        &format!("Downloaded EA Form PDF for {year}"),
        &audit_meta,
    )
    .await;
    Ok(Json(data))
}

pub async fn get_ea_form_batch_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearMaxItemsQuery>,
) -> AppResult<Json<ea_form_service::BatchEaRenderResponse>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let res =
        ea_form_service::get_batch_ea_form_data(&state.pool, company_id, year, q.max_items).await?;
    if !res.exceeds_cap {
        audit_report_download(
            &state.pool,
            company_id,
            auth.0.sub,
            "download",
            "ea_form_batch",
            None,
            serde_json::json!({ "year": year, "total_count": res.total_count, "render_mode": "client_wasm" }),
            &format!("Downloaded batch EA Forms ZIP for {year}"),
            &audit_meta,
        )
        .await;
    }
    Ok(Json(res))
}

pub async fn get_form_e_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<payroll_pdf::FormESummary>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let summary =
        statutory_export_service::get_form_e_summary(&state.pool, company_id, year).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "form_e_pdf",
        None,
        serde_json::json!({ "year": year, "render_mode": "client_wasm" }),
        &format!("Downloaded Form E Cover PDF for {year}"),
        &audit_meta,
    )
    .await;
    Ok(Json(ea_form_service::to_pdf_form_e_summary(&summary)))
}

pub async fn get_cp22_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(employee_id): Path<uuid::Uuid>,
) -> AppResult<Json<cp22_service::Cp22Data>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let data =
        cp22_service::get_cp22_data(&state.pool, company_id, employee_id, hide_archived).await?;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "cp22_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "render_mode": "client_wasm" }),
        "Downloaded Form CP22 PDF",
        &audit_meta,
    )
    .await;
    Ok(Json(data))
}

pub async fn get_cp22a_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(employee_id): Path<uuid::Uuid>,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<cp22_service::Cp22aData>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let data =
        cp22_service::get_cp22a_data(&state.pool, company_id, employee_id, q.year, hide_archived)
            .await?;
    let tax_year = data.tax_year;
    audit_report_download(
        &state.pool,
        company_id,
        auth.0.sub,
        "download",
        "cp22a_form",
        Some(employee_id),
        serde_json::json!({ "employee_id": employee_id, "year": tax_year, "render_mode": "client_wasm" }),
        &format!("Downloaded Form CP22A PDF for {tax_year}"),
        &audit_meta,
    )
    .await;
    Ok(Json(data))
}

pub async fn list_cp22_queue(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<Vec<crate::repositories::reads::cp22::Cp22QueueItem>>> {
    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    Ok(Json(
        cp22_service::list_cp22_queue(&state.pool, company_id, year, hide_archived).await?,
    ))
}
