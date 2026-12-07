use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
use crate::core::error::{AppError, AppResult};
use crate::core::extract::ValidatedJson;
use crate::models::payroll::{
    CancelPayrollRunRequest, CreatePayrollEntryRequest, CreatePayrollGroupRequest, GlExportQuery,
    ImportExternalPayrollRequest, JournalPreview, ParallelValidatePayrollResponse,
    PaymentFileQuery, PayrollEntry, PayrollEntryQuery, PayrollEntryWithEmployee, PayrollGroup,
    PayrollGroupListQuery, PayrollItem, PayrollOverview, PayrollPreview, PayrollRun,
    PayrollSummary, PayslipBreakdown, ProcessPayrollRequest, ReturnPayrollRunRequest,
    UpdatePayrollEntryRequest, UpdatePayrollGroupRequest, UpdatePayrollPcbRequest,
};
use crate::models::payroll_intelligence::{
    CompensationSimulateRequest, CompensationSimulateResponse, PayrollRunVarianceQuery,
    PayrollRunVarianceResponse,
};
use crate::services::audit_service::{AuditLogWithUser, AuditRequestMeta};
use crate::services::payroll_service::DeletePayrollGroupOutcome;
use crate::services::{
    payroll_engine, payroll_entry_service, payroll_external_service, payroll_intelligence_service,
    payroll_service,
};

/// Pay date for a request that does not name one: the 28th, falling back to the
/// 1st only if that day does not exist in the month.
///
/// Shared by `process` and `preview` so the preview is dated exactly as the run
/// it is previewing.
/// Fallible because it runs *before* `RunPeriod::resolve` validates the month.
/// `period_month` is caller-supplied, so 13 (or 0, or a negative that casts to a
/// huge `u32`) makes both `from_ymd_opt` calls return `None` — and the inner one
/// used to be `.unwrap()`ed, panicking the handler task on both `process` and
/// `preview` before any validation ran.
async fn resolve_pay_date(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    req: &ProcessPayrollRequest,
) -> AppResult<time::Date> {
    if let Some(pay_date) = req.pay_date {
        return Ok(pay_date);
    }
    let month = u32::try_from(req.period_month)
        .ok()
        .filter(|m| (1..=12).contains(m))
        .ok_or_else(|| {
            AppError::BadRequest(format!("Invalid period month: {}", req.period_month))
        })?;

    let payment_day = crate::repositories::payroll_groups::find_by_id_in_company(
        pool,
        req.payroll_group_id,
        company_id,
    )
    .await?
    .map(|g| g.payment_day)
    .unwrap_or(28)
    .clamp(1, 31) as u32;

    let next_month_start = if month == 12 {
        crate::core::datetime::ymd(req.period_year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(req.period_year, month + 1, 1)
    }
    .ok_or_else(|| AppError::BadRequest(format!("Invalid period year: {}", req.period_year)))?;
    let last_day = next_month_start
        .previous_day()
        .ok_or_else(|| AppError::BadRequest(format!("Invalid period year: {}", req.period_year)))?
        .day() as u32;

    crate::core::datetime::ymd(req.period_year, month, payment_day.min(last_day))
        .ok_or_else(|| AppError::BadRequest(format!("Invalid period year: {}", req.period_year)))
}

/// Submit a payroll run for background processing.
///
/// The run used to execute inside this request, bounded by the 30s
/// TimeoutLayer — a group big enough to need minutes could never finish.
/// Now the request only enqueues: the answer is 202 + a `background_jobs`
/// row, and `GET /api/jobs/{id}` reports progress until `succeeded` carries
/// `{run_id}` in `result`. The engine itself still commits all-or-nothing.
pub async fn process(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ProcessPayrollRequest>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let pay_date = resolve_pay_date(&state.pool, company_id, &req).await?;

    let job = crate::services::job_service::submit_payroll_run(
        &state.pool,
        company_id,
        auth.0.sub,
        req,
        pay_date,
        audit_meta,
    )
    .await?;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

/// Dry-run the same calculation `process` would commit.
///
/// Gated on `ManagePayrollDraft` like `process` itself: the response carries
/// every employee's projected net pay, which is payroll data.
pub async fn preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ProcessPayrollRequest>,
) -> AppResult<Json<PayrollPreview>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;

    let pay_date = resolve_pay_date(&state.pool, company_id, &req).await?;
    let preview = payroll_engine::preview_payroll_with_options(
        &state.pool,
        company_id,
        req.payroll_group_id,
        req.period_year,
        req.period_month,
        &req.run_type,
        req.employee_ids.as_deref(),
        pay_date,
        req.tax_year,
        req.contribution_year,
        req.contribution_month,
    )
    .await?;

    Ok(Json(preview))
}

pub async fn get_payslip_breakdown(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((run_id, employee_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<PayslipBreakdown>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    Ok(Json(
        payroll_service::get_payslip_breakdown(&state.pool, company_id, run_id, employee_id)
            .await?,
    ))
}

fn mask_payroll_run_privileged_actors(
    run: &mut PayrollRun,
    priv_ids: &std::collections::HashSet<Uuid>,
) {
    let mask = |field: &mut Option<Uuid>| {
        if field.is_some_and(|id| priv_ids.contains(&id)) {
            *field = None;
        }
    };
    mask(&mut run.processed_by);
    mask(&mut run.submitted_by);
    mask(&mut run.approved_by);
    mask(&mut run.locked_by);
    mask(&mut run.cancelled_by);
    mask(&mut run.created_by);
    mask(&mut run.updated_by);
}

async fn mask_run_if_needed(
    pool: &sqlx::PgPool,
    auth: &AuthUser,
    run: &mut PayrollRun,
) -> AppResult<()> {
    if crate::services::user_service::hides_privileged_users(auth) {
        let priv_ids = crate::repositories::users::privileged_user_ids(pool).await?;
        mask_payroll_run_privileged_actors(run, &priv_ids);
    }
    Ok(())
}

async fn mask_runs_if_needed(
    pool: &sqlx::PgPool,
    auth: &AuthUser,
    runs: &mut [PayrollRun],
) -> AppResult<()> {
    if !runs.is_empty() && crate::services::user_service::hides_privileged_users(auth) {
        let priv_ids = crate::repositories::users::privileged_user_ids(pool).await?;
        for run in runs {
            mask_payroll_run_privileged_actors(run, &priv_ids);
        }
    }
    Ok(())
}

pub async fn list_runs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<PayrollRun>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut runs = payroll_service::list_runs(&state.pool, company_id).await?;
    mask_runs_if_needed(&state.pool, &auth, &mut runs).await?;

    Ok(Json(runs))
}

pub async fn get_run(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let key = format!("payroll_run_paid:{company_id}:{id}:{hide_privileged}");
    if let Some(cached) = state.cache.get(&key) {
        return Ok(cached_json_response(&headers, &cached, "private, no-cache"));
    }

    let mut summary = payroll_service::get_summary(&state.pool, company_id, id).await?;
    mask_run_if_needed(&state.pool, &auth, &mut summary.payroll_run).await?;

    if summary.payroll_run.status == "paid" {
        let entry = state.cache.put_json(
            key,
            Some(company_id),
            "payroll_runs",
            &summary,
            Duration::from_secs(600),
        )?;
        return Ok(cached_json_response(&headers, &entry, "private, no-cache"));
    }

    Ok(Json(summary).into_response())
}

pub async fn list_run_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<AuditLogWithUser>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let priv_ids = if hide_privileged {
        Some(crate::repositories::users::privileged_user_ids(&state.pool).await?)
    } else {
        None
    };
    let mut logs =
        payroll_service::list_run_audit_logs(&state.pool, company_id, id, hide_privileged).await?;
    crate::services::audit_service::redact_audit_logs(
        &mut logs,
        false,
        !auth.can(Permission::ManageEmployees),
        !auth.can(Permission::ViewEmailLogs),
        priv_ids.as_ref(),
    );

    Ok(Json(logs))
}

pub async fn delete_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    payroll_service::delete_run(&state.pool, company_id, id, auth.0.sub, Some(&audit_meta)).await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn update_item_pcb(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((run_id, employee_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdatePayrollPcbRequest>,
) -> AppResult<Json<PayrollSummary>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut summary = payroll_service::update_item_pcb(
        &state.pool,
        company_id,
        run_id,
        employee_id,
        req.pcb_amount,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut summary.payroll_run).await?;

    Ok(Json(summary))
}

pub async fn submit_run_for_approval(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PayrollRun>> {
    auth.require_permission(Permission::SubmitPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut run = crate::services::payroll_lifecycle_service::submit_for_approval(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;

    Ok(Json(run))
}

pub async fn approve_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PayrollRun>> {
    auth.require_permission(Permission::ApprovePayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut run = crate::services::payroll_lifecycle_service::approve(
        &state.pool,
        company_id,
        id,
        &auth,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;

    Ok(Json(run))
}

pub async fn return_run_for_changes(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReturnPayrollRunRequest>,
) -> AppResult<Json<PayrollRun>> {
    auth.require_permission(Permission::ApprovePayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut run = crate::services::payroll_lifecycle_service::return_for_changes(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        req.reason,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;

    Ok(Json(run))
}

pub async fn lock_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PayrollRun>> {
    auth.require_permission(Permission::MarkPayrollPaid)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut run = crate::services::payroll_lifecycle_service::lock_as_paid_with_mailer(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;

    Ok(Json(run))
}

pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PayrollGroupListQuery>,
) -> AppResult<Json<Vec<PayrollGroup>>> {
    if !auth.can(Permission::ViewPayroll) && !auth.can(Permission::ManagePayrollDraft) {
        return Err(AppError::Forbidden(
            "You do not have permission to view payroll groups".into(),
        ));
    }
    let company_id = auth.company_id()?;
    let include_inactive =
        q.include_inactive.unwrap_or(false) && auth.can(Permission::ManagePayrollDraft);
    let groups =
        payroll_service::list_groups_filtered(&state.pool, company_id, include_inactive).await?;

    Ok(Json(groups))
}

pub async fn create_group(
    State(state): State<AppState>,
    auth: AuthUser,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<CreatePayrollGroupRequest>,
) -> AppResult<Json<PayrollGroup>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let created =
        payroll_service::create_group(&state.pool, company_id, req, auth.0.sub, Some(&meta))
            .await?;
    Ok(Json(created))
}

pub async fn update_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<UpdatePayrollGroupRequest>,
) -> AppResult<Json<PayrollGroup>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let updated =
        payroll_service::update_group(&state.pool, company_id, id, req, auth.0.sub, Some(&meta))
            .await?;
    Ok(Json(updated))
}

pub async fn delete_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
) -> AppResult<Json<DeletePayrollGroupOutcome>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let outcome = payroll_service::delete_or_deactivate_group(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&meta),
    )
    .await?;
    Ok(Json(outcome))
}

pub async fn list_entries(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PayrollEntryQuery>,
) -> AppResult<Json<Vec<PayrollEntryWithEmployee>>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let entries = payroll_entry_service::list_entries(
        &state.pool,
        company_id,
        q.period_year,
        q.period_month,
        q.employee_id,
        q.item_type.as_deref(),
        q.include_processed.unwrap_or(false),
    )
    .await?;

    Ok(Json(entries))
}

pub async fn create_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreatePayrollEntryRequest>,
) -> AppResult<Json<PayrollEntry>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let entry = payroll_entry_service::create_entry(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(entry))
}

pub async fn update_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePayrollEntryRequest>,
) -> AppResult<Json<PayrollEntry>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let updated = payroll_entry_service::update_entry(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(updated))
}

pub async fn delete_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    payroll_entry_service::delete_entry(&state.pool, company_id, id, auth.0.sub, Some(&audit_meta))
        .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn download_run_payslips_pdf(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(run_id): Path<Uuid>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let bytes = crate::services::payslip_pdf_service::generate_bulk_payslips(
        &state.pool,
        run_id,
        company_id,
    )
    .await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"payslips.pdf\"",
        )
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

pub async fn download_employee_payslip_pdf(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((run_id, employee_id)): Path<(Uuid, Uuid)>,
) -> Result<axum::response::Response, crate::core::error::AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    let (bytes, filename) =
        crate::services::payslip_pdf_service::generate_payslip_pdf_for_run_employee(
            &state.pool,
            company_id,
            run_id,
            employee_id,
        )
        .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "download",
        "employee_payslip_pdf",
        Some(employee_id),
        None,
        Some(serde_json::json!({ "payroll_run_id": run_id, "bytes": bytes.len() })),
        Some(&format!(
            "Downloaded single payslip PDF for employee {employee_id}"
        )),
        Some(&audit_meta),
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
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_run_payslips_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(run_id): Path<Uuid>,
    Query(q): Query<crate::models::report::MaxItemsQuery>,
) -> AppResult<Json<crate::services::payslip_pdf_service::BulkPayslipsRenderResponse>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    let res = crate::services::payslip_pdf_service::get_bulk_payslips_render_payload(
        &state.pool,
        run_id,
        company_id,
        q.max_items,
    )
    .await?;
    Ok(Json(res))
}

pub async fn get_employee_payslip_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((run_id, employee_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<payroll_pdf::PayslipRenderPayload>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    let payload = crate::services::payslip_pdf_service::get_run_employee_payslip_render_payload(
        &state.pool,
        company_id,
        run_id,
        employee_id,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "download",
        "employee_payslip_pdf",
        Some(employee_id),
        None,
        Some(serde_json::json!({ "payroll_run_id": run_id, "render_mode": "client_wasm" })),
        Some(&format!(
            "Downloaded single payslip PDF for employee {employee_id}"
        )),
        Some(&audit_meta),
    )
    .await;

    Ok(Json(payload))
}

pub async fn email_run_payslips(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<crate::models::payroll::PayslipEmailDispatchResponse>> {
    if !auth.can(Permission::ApprovePayroll) && !auth.can(Permission::MarkPayrollPaid) {
        return Err(AppError::Forbidden(
            "ApprovePayroll or MarkPayrollPaid permission required".into(),
        ));
    }
    let company_id = auth.company_id()?;
    let res = crate::services::email_service::dispatch_run_payslip_emails(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        auth.0.sub,
    )
    .await?;
    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "email_payslips",
        "payroll_run",
        Some(id),
        None,
        Some(serde_json::json!({
            "queued": res.queued,
            "skipped_no_email": res.skipped_no_email,
            "smtp_disabled": res.smtp_disabled,
        })),
        Some(&format!(
            "Queued {} payslip emails ({} skipped)",
            res.queued, res.skipped_no_email
        )),
        Some(&audit_meta),
    )
    .await;
    Ok(Json(res))
}

pub async fn get_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<PayrollItem>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    let items = payroll_service::list_items(&state.pool, company_id, id).await?;

    Ok(Json(items))
}

/// The operational payroll dashboard: committed period totals, status
/// pipeline, variance vs the previous period, department split and the live
/// action queue. Read-only; figures come from committed runs.
pub async fn overview(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<PayrollOverview>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut overview_data = payroll_service::overview(&state.pool, company_id).await?;
    mask_runs_if_needed(&state.pool, &auth, &mut overview_data.recent_runs).await?;
    Ok(Json(overview_data))
}

/// Cancel a run before money moves: draft/processed by the preparer,
/// pending_approval/approved by the approver. `paid` exits via `reverse_run`.
pub async fn cancel_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<CancelPayrollRunRequest>,
) -> AppResult<Json<PayrollRun>> {
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut run = crate::services::payroll_lifecycle_service::cancel(
        &state.pool,
        company_id,
        id,
        &auth,
        req.reason,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;

    Ok(Json(run))
}

/// Reverse a paid run: the ledger truthfully shows it voided, consumed claims
/// and entries are released, payslip history stays (plan item 11).
pub async fn reverse_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<CancelPayrollRunRequest>,
) -> AppResult<Json<PayrollRun>> {
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut run = crate::services::payroll_lifecycle_service::reverse_paid_run(
        &state.pool,
        company_id,
        id,
        &auth,
        req.reason,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "payroll_runs");
    state
        .cache
        .invalidate_namespace(Some(company_id), "dashboard");
    mask_run_if_needed(&state.pool, &auth, &mut run).await?;
    Ok(Json(run))
}

/// Download the bank payment file (CSV) for an approved/paid run. Gated on
/// `MarkPayrollPaid` — the file carries bank account numbers, so the same role
/// that marks a run paid is the one trusted to export it.
pub async fn download_payment_file(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Query(q): Query<PaymentFileQuery>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::MarkPayrollPaid)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let (bytes, content_type, filename) = payroll_service::export_payment_file_with_format(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        q.format.as_deref(),
        q.value_date,
        Some(&audit_meta),
    )
    .await?;

    Ok((
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    ))
}

pub async fn download_gl_export(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Query(q): Query<GlExportQuery>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let (bytes, content_type, filename) = payroll_service::export_gl(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        q.format.as_deref(),
        Some(&audit_meta),
    )
    .await?;

    Ok((
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    ))
}

/// Balanced journal preview for an approved/paid run. Finance-facing, so it
/// shares the `MarkPayrollPaid` gate with the payment file.
pub async fn journal_preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<JournalPreview>> {
    auth.require_permission(Permission::MarkPayrollPaid)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    Ok(Json(
        payroll_service::journal_preview(&state.pool, company_id, id).await?,
    ))
}

pub async fn import_external_verified(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ImportExternalPayrollRequest>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;

    let mut summary = payroll_external_service::import_external_verified_run(
        &state.pool,
        company_id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    mask_run_if_needed(&state.pool, &auth, &mut summary.payroll_run).await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

pub async fn parallel_validate(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ParallelValidatePayrollResponse>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    Ok(Json(
        payroll_external_service::parallel_validate_run(&state.pool, company_id, id).await?,
    ))
}

pub async fn attendance_staging_preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<crate::models::payroll::AttendanceStagingQuery>,
) -> AppResult<Json<Vec<crate::models::payroll::AttendanceStagingCandidate>>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    Ok(Json(
        payroll_entry_service::preview_attendance_staging(
            &state.pool,
            company_id,
            q.period_year,
            q.period_month,
        )
        .await?,
    ))
}

pub async fn apply_attendance_staging(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<crate::models::payroll::ApplyAttendanceStagingRequest>,
) -> AppResult<Json<crate::models::payroll::ApplyAttendanceStagingResponse>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    Ok(Json(
        payroll_entry_service::apply_attendance_staging(
            &state.pool,
            company_id,
            req,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

pub async fn get_run_variance(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<PayrollRunVarianceQuery>,
) -> AppResult<Json<PayrollRunVarianceResponse>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    Ok(Json(
        payroll_intelligence_service::compute_run_variance(
            &state.pool,
            company_id,
            id,
            q.baseline_run_id,
        )
        .await?,
    ))
}

pub async fn simulate_compensation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CompensationSimulateRequest>,
) -> AppResult<Json<CompensationSimulateResponse>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    Ok(Json(
        payroll_intelligence_service::simulate_compensation(&state.pool, company_id, req).await?,
    ))
}
