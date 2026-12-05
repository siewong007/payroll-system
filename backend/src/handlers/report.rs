use axum::{
    Json,
    extract::{Path, Query, State},
};
use time::OffsetDateTime;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::report::{DateRangeQuery, EaFormQuery, YearMonthQuery, YearQuery};
use crate::services::cp22_service;
use crate::services::report_service::{self, *};

fn current_year_month() -> (i32, i32) {
    let now = OffsetDateTime::now_utc().date();
    (now.year(), now.month() as i32)
}

fn current_year() -> i32 {
    current_year_month().0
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
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes = statutory_export_service::export_epf(&state.pool, company_id, year, month).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"EPF_Export_{}_{:02}.csv\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_socso(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes =
        statutory_export_service::export_socso(&state.pool, company_id, year, month).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"SOCSO_Export_{}_{:02}.csv\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_eis(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes = statutory_export_service::export_eis(&state.pool, company_id, year, month).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"EIS_Export_{}_{:02}.csv\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_pcb(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes =
        statutory_export_service::export_pcb_cp39(&state.pool, company_id, year, month).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"CP39_PCB_{}_{:02}.txt\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_lindung_24h(
    State(state): State<AppState>,
    auth: AuthUser,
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
    Query(q): Query<YearMonthQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let (default_year, default_month) = current_year_month();
    let year = q.year.unwrap_or(default_year);
    let month = q.month.unwrap_or(default_month);
    let bytes = statutory_export_service::export_hrdf(&state.pool, company_id, year, month).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"HRDF_eTRiS_{}_{:02}.csv\"",
                year, month
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

pub async fn export_cp8d(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<YearQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let bytes = statutory_export_service::export_cp8d(&state.pool, company_id, year).await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"CP8D_FormE_{}.csv\"", year),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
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
    Query(q): Query<YearQuery>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = auth.authorize(Permission::ViewStatutoryExports)?;
    let year = q.year.unwrap_or_else(current_year);
    let bytes = ea_form_service::generate_batch_ea_zip(&state.pool, company_id, year).await?;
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
    let filename =
        cp22_service::safe_cp22_filename("CP22A", &data.base.employee_number, Some(data.tax_year));
    let bytes = crate::services::payslip_pdf_service::run_pdf_render(move || {
        cp22_service::generate_cp22a_pdf(&data)
    })
    .await?;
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
