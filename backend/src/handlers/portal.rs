use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult, multipart_error};
use crate::core::upload_path;
use crate::models::employee::Employee;
use crate::models::portal::*;
use crate::services::{portal_service, upload_service};

/// Per-company total upload storage quota (1 GiB).
use crate::services::upload_service::MAX_COMPANY_UPLOAD_BYTES;
/// Maximum unreferenced uploads per user.
const MAX_USER_UNREFERENCED_FILES: i64 = 25;
/// Maximum total unreferenced upload bytes per user (50 MiB).
const MAX_USER_UNREFERENCED_BYTES: i64 = 50 * 1024 * 1024;

/// Request ceiling for `/api/uploads`: 10 MiB file + 1 MiB multipart slack.
pub const UPLOAD_REQUEST_MAX_BYTES: usize = upload_service::MAX_UPLOAD_SIZE + 1024 * 1024;

fn get_employee_id(auth: &AuthUser) -> AppResult<Uuid> {
    auth.0
        .employee_id
        .ok_or_else(|| AppError::Forbidden("No employee profile linked".into()))
}

fn get_company_id(auth: &AuthUser) -> AppResult<Uuid> {
    auth.0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))
}

// ─── Profile ───

pub async fn get_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Employee>> {
    let employee_id = get_employee_id(&auth)?;
    let employee = portal_service::get_my_profile(&state.pool, employee_id).await?;
    Ok(Json(employee))
}

pub async fn my_documents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<crate::models::document::Document>>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let docs = crate::services::document_service::list_portal_documents(
        &state.pool,
        company_id,
        employee_id,
    )
    .await?;
    Ok(Json(docs))
}

// ─── Payslips ───

pub async fn list_payslips(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<MyPayslip>>> {
    let employee_id = get_employee_id(&auth)?;
    let payslips = portal_service::get_my_payslips(&state.pool, employee_id).await?;
    Ok(Json(payslips))
}

// ─── Leave ───

pub async fn leave_types(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<LeaveType>>> {
    let company_id = get_company_id(&auth)?;
    let types = portal_service::get_leave_types(&state.pool, company_id).await?;
    Ok(Json(types))
}

pub async fn leave_balances(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<LeaveBalanceQuery>,
) -> AppResult<Json<Vec<LeaveBalanceWithType>>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let year = q
        .year
        .unwrap_or_else(|| time::OffsetDateTime::now_utc().year());
    let balances =
        portal_service::get_leave_balances(&state.pool, company_id, employee_id, year).await?;
    Ok(Json(balances))
}

pub async fn leave_requests(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<LeaveRequest>>> {
    let employee_id = get_employee_id(&auth)?;
    let requests = portal_service::get_leave_requests(&state.pool, employee_id).await?;
    Ok(Json(requests))
}

pub async fn create_leave(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateLeaveRequest>,
) -> AppResult<Json<LeaveRequest>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let access = upload_service::access_from_auth(&auth, company_id);
    let leave = portal_service::create_leave_request(
        &state.pool,
        employee_id,
        company_id,
        auth.0.sub,
        req,
        &access,
    )
    .await?;
    Ok(Json(leave))
}

pub async fn cancel_leave(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::cancel_leave_request(&state.pool, employee_id, auth.0.sub, id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete_leave(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::delete_leave_request(&state.pool, employee_id, id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── Claims ───

pub async fn list_claims(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ClaimQuery>,
) -> AppResult<Json<Vec<Claim>>> {
    let employee_id = get_employee_id(&auth)?;
    let claims = portal_service::get_claims(&state.pool, employee_id, q.status.as_deref()).await?;
    Ok(Json(claims))
}

pub async fn create_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateClaimRequest>,
) -> AppResult<Json<Claim>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let access = upload_service::access_from_auth(&auth, company_id);
    let claim = portal_service::create_claim(
        &state.pool,
        employee_id,
        company_id,
        auth.0.sub,
        req,
        &access,
    )
    .await?;
    Ok(Json(claim))
}

pub async fn submit_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Claim>> {
    let employee_id = get_employee_id(&auth)?;
    let claim = portal_service::submit_claim(&state.pool, employee_id, id).await?;
    Ok(Json(claim))
}

pub async fn cancel_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::cancel_claim(&state.pool, employee_id, id, auth.0.sub).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::delete_claim(&state.pool, employee_id, id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── Overtime ───

pub async fn list_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<crate::models::portal::OvertimeApplication>>> {
    let employee_id = get_employee_id(&auth)?;
    let apps = portal_service::get_overtime_applications(&state.pool, employee_id).await?;
    Ok(Json(apps))
}

pub async fn create_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<crate::models::portal::CreateOvertimeRequest>,
) -> AppResult<Json<crate::models::portal::OvertimeApplication>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let app = portal_service::create_overtime_application(
        &state.pool,
        employee_id,
        company_id,
        auth.0.sub,
        req,
    )
    .await?;
    Ok(Json(app))
}

pub async fn cancel_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::cancel_overtime_application(&state.pool, employee_id, id, auth.0.sub).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = get_employee_id(&auth)?;
    portal_service::delete_overtime_application(&state.pool, employee_id, id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── File Upload ───

pub async fn upload_file(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    if auth.0.employee_id.is_none()
        && !auth.can(Permission::ManageDocuments)
        && !auth.can(Permission::ManageApprovals)
        && !auth.can(Permission::ManageCompanySettings)
    {
        return Err(AppError::Forbidden(
            "You do not have permission to upload files".into(),
        ));
    }
    let company_id = get_company_id(&auth)?;
    let field = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e, "the upload", UPLOAD_REQUEST_MAX_BYTES))?
        .ok_or_else(|| AppError::BadRequest("No file provided".into()))?;

    let original_name = field
        .file_name()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "upload".to_string());

    let ext = upload_service::extension_of(&original_name);

    // Reject an unusable type before pulling the whole body off the wire; the
    // full gate below re-checks it alongside the size cap and the magic bytes.
    if !upload_path::ALLOWED_UPLOAD_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::BadRequest(format!(
            "File type .{} is not allowed. Allowed: {}",
            ext,
            upload_path::ALLOWED_UPLOAD_EXTENSIONS.join(", ")
        )));
    }

    let data = field
        .bytes()
        .await
        .map_err(|e| multipart_error(&e, "the file data", UPLOAD_REQUEST_MAX_BYTES))?;

    // Shared with backup restore, so a file cannot enter the store through an
    // archive that would have been refused at this door.
    upload_service::validate_upload_bytes(&original_name, &data)?;

    let file_len = data.len() as i64;
    let (unref_count, unref_bytes) = crate::repositories::uploaded_files::user_unreferenced_stats(
        &state.pool,
        company_id,
        auth.0.sub,
    )
    .await?;
    if unref_count >= MAX_USER_UNREFERENCED_FILES
        || unref_bytes.saturating_add(file_len) > MAX_USER_UNREFERENCED_BYTES
    {
        return Err(AppError::BadRequest(
            "You have reached your pending upload quota. Attach or remove unused uploads before uploading more."
                .into(),
        ));
    }

    let company_bytes =
        crate::repositories::uploaded_files::company_total_bytes(&state.pool, company_id).await?;
    if company_bytes.saturating_add(file_len) > MAX_COMPANY_UPLOAD_BYTES {
        return Err(AppError::BadRequest(
            "Company upload storage quota has been reached. Remove unused documents or contact support."
                .into(),
        ));
    }

    // Save to uploads directory
    tokio::fs::create_dir_all(upload_path::UPLOAD_DIR)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to create upload dir: {}", e)))?;

    let stored_name = format!(
        "{}_{}.{}",
        Uuid::new_v4(),
        sanitize_filename(&original_name),
        ext
    );
    // The name is server-generated, so this cannot fail — it goes through the
    // shared builder anyway so that no code path joins under the upload
    // directory by hand.
    let file_path = upload_path::stored_path(&stored_name)?;

    tokio::fs::write(&file_path, &data)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to save file: {}", e)))?;

    if let Err(err) = crate::repositories::uploaded_files::insert(
        &state.pool,
        &stored_name,
        company_id,
        Some(auth.0.sub),
        file_len,
    )
    .await
    {
        let _ = tokio::fs::remove_file(&file_path).await;
        return Err(err);
    }

    let file_url = format!("{}{}", upload_path::UPLOAD_URL_PREFIX, stored_name);

    Ok(Json(serde_json::json!({
        "url": file_url,
        "file_name": original_name,
        "size": data.len(),
    })))
}

// ─── Team Calendar & Holidays ───

pub async fn team_calendar(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<TeamCalendarQuery>,
) -> AppResult<Json<Vec<TeamLeaveEntry>>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let now = time::OffsetDateTime::now_utc();
    let year = q.year.unwrap_or(now.year());
    let month = q
        .month
        .unwrap_or(crate::core::datetime::month_num(now.date()));
    let entries =
        portal_service::get_team_calendar(&state.pool, employee_id, company_id, year, month)
            .await?;
    Ok(Json(entries))
}

pub async fn my_teams(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<crate::models::team::Team>>> {
    let employee_id = get_employee_id(&auth)?;
    let teams = crate::services::team_service::get_employee_teams(&state.pool, employee_id).await?;
    Ok(Json(teams))
}

pub async fn list_colleagues(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<PortalColleague>>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let rows = portal_service::list_colleagues(&state.pool, company_id, employee_id).await?;
    Ok(Json(rows))
}

pub async fn portal_holidays(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<TeamCalendarQuery>,
) -> AppResult<Json<Vec<crate::models::calendar::Holiday>>> {
    let company_id = get_company_id(&auth)?;
    let year = q.year.unwrap_or(time::OffsetDateTime::now_utc().year());
    let holidays =
        crate::services::calendar_service::get_holidays(&state.pool, company_id, year).await?;
    Ok(Json(holidays))
}

#[derive(serde::Deserialize)]
pub struct PortalWorkingDaysQuery {
    pub start_date: Option<time::Date>,
    pub end_date: Option<time::Date>,
    pub leave_type_id: Option<Uuid>,
}

pub async fn portal_working_days(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PortalWorkingDaysQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = get_company_id(&auth)?;
    match (q.start_date, q.end_date) {
        (Some(start), Some(end)) => {
            if end < start {
                return Err(AppError::BadRequest(
                    "end_date must not be before start_date".into(),
                ));
            }
            let count_mode = if let Some(lt_id) = q.leave_type_id {
                crate::repositories::leave_types::find_by_id_in_company(
                    &state.pool,
                    lt_id,
                    company_id,
                )
                .await?
                .map(|lt| lt.count_mode)
                .unwrap_or_else(|| "working_days".to_string())
            } else {
                "working_days".to_string()
            };
            let working_days = if count_mode == "calendar_days" {
                crate::services::leave_rules::validate_range(start, end)?;
                ((end - start).whole_days() + 1) as i32
            } else if let Some(employee_id) = auth.0.employee_id {
                crate::services::calendar_service::count_leave_days_for_employee(
                    &state.pool,
                    company_id,
                    employee_id,
                    &count_mode,
                    start,
                    end,
                )
                .await?
            } else {
                crate::services::calendar_service::count_working_days_between(
                    &state.pool,
                    company_id,
                    start,
                    end,
                )
                .await?
            };
            Ok(Json(serde_json::json!({ "working_days": working_days })))
        }
        (None, None) => {
            let config =
                crate::services::calendar_service::get_working_days(&state.pool, company_id)
                    .await?;
            Ok(Json(serde_json::to_value(config).map_err(|e| {
                AppError::Internal(format!("Serialize working days: {e}"))
            })?))
        }
        _ => Err(AppError::BadRequest(
            "Both start_date and end_date are required".into(),
        )),
    }
}

// ─── Leave Calendar Export (.ics) ───

fn escape_ics_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            _ => out.push(c),
        }
    }
    out
}

pub async fn export_leave_ics(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<LeaveBalanceQuery>,
) -> Result<axum::response::Response, AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let employee_id = get_employee_id(&auth)?;
    let year = q.year.unwrap_or(time::OffsetDateTime::now_utc().year());
    if !(1900..=2100).contains(&year) {
        return Err(AppError::BadRequest(
            "Year must be between 1900 and 2100".into(),
        ));
    }

    let leaves = crate::repositories::reads::portal::approved_leaves_for_year(
        &state.pool,
        employee_id,
        year,
    )
    .await?;

    let mut ics = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//PayrollMY//Leave Calendar//EN\r\nCALSCALE:GREGORIAN\r\n",
    );

    for lr in &leaves {
        let uid = lr.id;
        let summary = escape_ics_text(lr.leave_type_name.as_deref().unwrap_or("Leave"));
        let dtstart = crate::core::datetime::format_ymd_compact(lr.start_date);
        // DTEND in VEVENT DATE type is exclusive, so add 1 day
        let dtend = lr
            .end_date
            .next_day()
            .map(crate::core::datetime::format_ymd_compact)
            .unwrap_or_default();
        let description = escape_ics_text(lr.reason.as_deref().unwrap_or(""));

        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}@payrollmy\r\nDTSTART;VALUE=DATE:{dtstart}\r\nDTEND;VALUE=DATE:{dtend}\r\nSUMMARY:{summary}\r\nDESCRIPTION:{description}\r\nSTATUS:CONFIRMED\r\nEND:VEVENT\r\n"
        ));
    }

    ics.push_str("END:VCALENDAR\r\n");

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/calendar; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"leave-{}.ics\"", year),
        )
        .body(Body::from(ics))
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

// ─── Upcoming Shifts & Shift Calendar Export (.ics) ───

pub async fn my_shifts(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<crate::models::shift::PortalShiftsQuery>,
) -> AppResult<Json<crate::models::shift::PortalShiftsResponse>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    Ok(Json(
        crate::services::shift_schedule_service::get_my_shifts(
            &state.pool,
            company_id,
            employee_id,
            q.start_date,
            q.days,
        )
        .await?,
    ))
}

fn format_hms_compact(t: time::Time) -> String {
    format!("{:02}{:02}{:02}", t.hour(), t.minute(), t.second())
}

pub async fn export_shifts_ics(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<crate::models::shift::PortalShiftsQuery>,
) -> Result<axum::response::Response, AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let schedule = crate::services::shift_schedule_service::get_my_shifts(
        &state.pool,
        company_id,
        employee_id,
        q.start_date,
        Some(q.days.unwrap_or(30)),
    )
    .await?;

    let mut ics = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//PayrollMY//Shift Schedule//EN\r\nCALSCALE:GREGORIAN\r\n",
    );
    let tz = escape_ics_text(&schedule.timezone);

    for day in &schedule.days {
        if day.mode == crate::models::shift::ShiftDayMode::Off
            || (day.on_leave && day.leave_status.as_deref() == Some("approved"))
        {
            continue;
        }
        let ymd = crate::core::datetime::format_ymd_compact(day.date);
        let uid = format!("shift-{employee_id}-{ymd}@payrollmy");
        let base_label = day.template_name.as_deref().unwrap_or(match day.mode {
            crate::models::shift::ShiftDayMode::Open => "Flexible Shift",
            _ => "Work Shift",
        });
        let summary_raw = if let Some(ref h_name) = day.holiday_name {
            format!("{base_label} (PH: {h_name})")
        } else {
            base_label.to_string()
        };
        let summary = escape_ics_text(&summary_raw);

        if day.mode == crate::models::shift::ShiftDayMode::Open {
            let dtend = day
                .date
                .next_day()
                .map(crate::core::datetime::format_ymd_compact)
                .unwrap_or_else(|| ymd.clone());
            ics.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;VALUE=DATE:{ymd}\r\nDTEND;VALUE=DATE:{dtend}\r\nSUMMARY:{summary}\r\nSTATUS:CONFIRMED\r\nEND:VEVENT\r\n"
            ));
        } else if let (Some(start), Some(end)) = (day.start_time, day.end_time) {
            let end_date = if end <= start {
                day.date.next_day().unwrap_or(day.date)
            } else {
                day.date
            };
            let end_ymd = crate::core::datetime::format_ymd_compact(end_date);
            let start_hms = format_hms_compact(start);
            let end_hms = format_hms_compact(end);
            ics.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;TZID={tz}:{ymd}T{start_hms}\r\nDTEND;TZID={tz}:{end_ymd}T{end_hms}\r\nSUMMARY:{summary}\r\nSTATUS:CONFIRMED\r\nEND:VEVENT\r\n"
            ));
        }
    }

    ics.push_str("END:VCALENDAR\r\n");

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/calendar; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"shifts-{}.ics\"",
                schedule.start_date
            ),
        )
        .body(Body::from(ics))
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

// ─── Payslip PDF Download ───

pub async fn download_payslip_pdf(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<axum::response::Response, AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let employee_id = get_employee_id(&auth)?;
    let bytes =
        crate::services::payslip_pdf_service::generate_payslip_pdf(&state.pool, id, employee_id)
            .await?;

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"payslip.pdf\"",
        )
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_payslip_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<payroll_pdf::PayslipRenderPayload>> {
    let employee_id = get_employee_id(&auth)?;
    let payload = crate::services::payslip_pdf_service::get_portal_payslip_render_payload(
        &state.pool,
        id,
        employee_id,
    )
    .await?;
    Ok(Json(payload))
}

// ─── Self-Service EA Form ───

pub async fn list_my_ea_years(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<i32>>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let years = crate::services::ea_form_service::list_years_for_employee(
        &state.pool,
        employee_id,
        company_id,
    )
    .await?;
    Ok(Json(years))
}

pub async fn download_my_ea_form(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<crate::models::report::YearQuery>,
) -> Result<axum::response::Response, AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let year = q
        .year
        .unwrap_or_else(|| time::OffsetDateTime::now_utc().year());
    let data = crate::services::ea_form_service::get_portal_ea_form_data(
        &state.pool,
        company_id,
        employee_id,
        year,
    )
    .await?;
    let filename = crate::services::ea_form_service::safe_ea_filename(year, &data.employee_number);
    let bytes = crate::services::payslip_pdf_service::run_pdf_render(move || {
        crate::services::ea_form_service::generate_ea_form_pdf(&data)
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
        .map_err(|e| AppError::Internal(format!("Response error: {e}")))
}

pub async fn get_my_ea_form_render_data(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<crate::models::report::YearQuery>,
) -> AppResult<Json<crate::models::ea_form::EaFormData>> {
    let employee_id = get_employee_id(&auth)?;
    let company_id = get_company_id(&auth)?;
    let year = q
        .year
        .unwrap_or_else(|| time::OffsetDateTime::now_utc().year());
    let data = crate::services::ea_form_service::get_portal_ea_form_data(
        &state.pool,
        company_id,
        employee_id,
        year,
    )
    .await?;
    Ok(Json(data))
}

fn sanitize_filename(name: &str) -> String {
    let stem = name
        .rsplit('.')
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(".");
    stem.chars()
        .map(|c| {
            // ASCII-only on purpose: `take(50)` counts characters, but the
            // stored-name length bound counts bytes. Admitting multi-byte
            // alphanumerics let a 50-character stem reach 200 bytes and push the
            // whole name past that bound, so a legitimate upload could be
            // rejected by its own generated name. The caller's original filename
            // is preserved separately, so nothing user-visible is lost.
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(50)
        .collect()
}

pub async fn serve_upload(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(filename): Path<String>,
) -> Result<axum::response::Response, AppError> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    // An upload has no owner of its own, so entitlement is decided by the record
    // that references it. Filename validation and the reverse lookup both live
    // in the service; this handler only lifts the caller's authority out of the
    // token.
    let company_id = get_company_id(&auth)?;
    let access = upload_service::access_from_auth(&auth, company_id);

    let data = upload_service::read_authorized(&state.pool, &filename, &access).await?;

    let ext = upload_service::extension_of(&filename);
    let content_type = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    };
    let is_raster_image = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp");
    let safe_name = upload_path::sanitize_stored_name(&filename).unwrap_or("download");
    let content_disposition = if is_raster_image {
        "inline".to_string()
    } else {
        format!("attachment; filename=\"{}\"", safe_name)
    };

    // Defense-in-depth behind the authorization above:
    //   - `nosniff` stops the browser MIME-sniffing an upload into an
    //     executable type (e.g. treating a disguised file as HTML/JS).
    //   - Non-image uploads force `Content-Disposition: attachment`.
    //   - A locked-down CSP neutralizes any active content if a markup file
    //     were ever served from this same-origin path.
    //   - `private` caching keeps user documents out of shared/CDN caches, and
    //     now also out of a cache that a *different* user could read from: the
    //     response body varies by caller, not by URL alone.
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_DISPOSITION, content_disposition)
        .header(header::CACHE_CONTROL, "no-store, private")
        .header("X-Content-Type-Options", "nosniff")
        .header(
            "Content-Security-Policy",
            "default-src 'none'; img-src 'self'; sandbox",
        )
        .body(Body::from(data))
        .map_err(|_| AppError::Internal("Failed to build upload response".into()))
}

// ─── ESS Profile / Bank / Tax-Relief Change Requests ───

pub async fn list_profile_change_requests(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<crate::models::approval::EmployeeChangeRequest>>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let rows = crate::services::change_request_service::list_my_requests(
        &state.pool,
        company_id,
        employee_id,
    )
    .await?;
    Ok(Json(rows))
}

pub async fn create_profile_change_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Json(req): Json<crate::models::approval::CreateEmployeeChangeRequest>,
) -> AppResult<Json<crate::models::approval::EmployeeChangeRequest>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let created = crate::services::change_request_service::submit_request(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(created))
}

pub async fn cancel_profile_change_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    crate::services::change_request_service::cancel_my_request(
        &state.pool,
        company_id,
        employee_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── Employee Shift Swaps ───

pub async fn list_my_shift_swaps(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<crate::models::shift::ShiftSwap>>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let rows =
        crate::services::shift_swap_service::list_my_swaps(&state.pool, company_id, employee_id)
            .await?;
    Ok(Json(rows))
}

pub async fn create_shift_swap(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Json(req): Json<crate::models::shift::CreateShiftSwapRequest>,
) -> AppResult<Json<crate::models::shift::ShiftSwap>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let created = crate::services::shift_swap_service::create_swap(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(created))
}

pub async fn peer_respond_shift_swap(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<crate::models::shift::PeerRespondShiftSwapRequest>,
) -> AppResult<Json<crate::models::shift::ShiftSwap>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    let updated = crate::services::shift_swap_service::peer_respond(
        &state.pool,
        company_id,
        id,
        employee_id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}

pub async fn cancel_shift_swap(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = get_company_id(&auth)?;
    let employee_id = get_employee_id(&auth)?;
    crate::services::shift_swap_service::cancel_swap(
        &state.pool,
        company_id,
        id,
        employee_id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}
