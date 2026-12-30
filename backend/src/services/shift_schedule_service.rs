//! Per-employee shift schedules and shift templates.
//!
//! A schedule is saved as a whole week with an `effective_from` date. Saving a
//! new week never edits an older one, so dates before the change keep the
//! shift they were judged against. Only versions starting today or later can
//! be written or removed.

mod bulk;
mod duty_roster;
pub(crate) mod import;
mod import_settings;
pub use bulk::{preview_bulk, publish_bulk};

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::PgPool;
use time::{Date, Duration, PrimitiveDateTime, Time};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    CompanyDefaultTiming, CopyWeekRequest, CopyWeekResult, DailyCoverageSummary,
    EmployeeScheduleRow, EmployeeShiftDetail, EmployeeShiftOverview, EmployeeShiftRangeRow,
    PortalShiftDay, PortalShiftsResponse, SaveEmployeeShiftsRequest, ScheduleVersion,
    SetDatedShiftRequest, SetDatedShiftResult, SetShiftOffDaysRequest, SetShiftOffDaysResult,
    ShiftComplianceWarning, ShiftDay, ShiftDayMode, ShiftOverviewResponse, ShiftTemplate,
    ShiftTemplateRequest, TemplateCoverageCount, WeekRosterCell, WeekRosterEmployee,
    WeekRosterResponse,
};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::reads::shifts as shift_reads;
use crate::repositories::{
    attendance_records, clock, company_work_schedules, employees, holidays, shift_off_days,
    shift_templates, working_day_config,
};
use crate::services::attendance_service::get_company_timezone;
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::notification_service;
use crate::services::shift_rules::{DayPlan, ShiftTiming};

/// How far ahead a shift change may be scheduled.
const MAX_FUTURE_DAYS: i64 = 366;

/// A shift edit, including a one-date off, can start today or within a year.
pub(crate) fn ensure_editable_date(date: Date, today: Date) -> AppResult<()> {
    if date < today {
        return Err(AppError::BadRequest(
            "A shift change can start today or later, not in the past".into(),
        ));
    }
    if (date - today).whole_days() > MAX_FUTURE_DAYS {
        return Err(AppError::BadRequest(
            "A shift change can be scheduled at most one year ahead".into(),
        ));
    }
    Ok(())
}

fn parse_time(s: &str) -> AppResult<Time> {
    crate::core::datetime::parse_hm_or_hms(s)
        .ok_or_else(|| AppError::BadRequest(format!("Invalid time format '{}'. Use HH:MM", s)))
}

fn validate_timing(start: Time, end: Time, grace: i32) -> AppResult<()> {
    if start == end {
        return Err(AppError::BadRequest(
            "Start time and end time cannot be the same".into(),
        ));
    }
    if !(0..=120).contains(&grace) {
        return Err(AppError::BadRequest(
            "Grace minutes must be between 0 and 120".into(),
        ));
    }
    Ok(())
}

// ─── Resolution (used by check-in) ───

/// One-date assignments take precedence over the recurring weekday and company default.
pub async fn resolve_day_plans(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    dates: &[Date],
) -> AppResult<Vec<DayPlan>> {
    let rows = employee_work_schedules::find_effective_for_dates(pool, employee_id, dates).await?;
    let needs_default = dates
        .iter()
        .any(|d| !rows.iter().any(|r| r.date == *d && r.is_active));
    let default_plan = if needs_default {
        match company_work_schedules::find_default_timing(pool, company_id).await? {
            Some((start, end, grace)) => DayPlan::Work(ShiftTiming::new(start, end, grace)),
            None => DayPlan::Unscheduled,
        }
    } else {
        DayPlan::Unscheduled
    };
    Ok(dates
        .iter()
        .map(|d| match rows.iter().find(|r| r.date == *d) {
            Some(r) if r.is_open => DayPlan::Open,
            Some(r) if r.is_active && r.is_day_off => DayPlan::Off,
            Some(r) if r.is_active => {
                DayPlan::Work(ShiftTiming::new(r.start_time, r.end_time, r.grace_minutes))
            }
            _ => default_plan,
        })
        .collect())
}

/// Batched effective day-plan resolution across many `(employee_id, date)` pairs.
pub async fn resolve_day_plans_batch(
    pool: &PgPool,
    company_id: Uuid,
    pairs: &[(Uuid, Date)],
) -> AppResult<std::collections::HashMap<(Uuid, Date), DayPlan>> {
    let mut unique_pairs: Vec<(Uuid, Date)> = pairs.to_vec();
    unique_pairs.sort_unstable();
    unique_pairs.dedup();
    if unique_pairs.is_empty() {
        return Ok(std::collections::HashMap::new());
    }

    let (rows, default_timing) = tokio::try_join!(
        employee_work_schedules::find_effective_for_employee_dates(pool, &unique_pairs),
        company_work_schedules::find_default_timing(pool, company_id),
    )?;

    let default_plan = match default_timing {
        Some((start, end, grace)) => DayPlan::Work(ShiftTiming::new(start, end, grace)),
        None => DayPlan::Unscheduled,
    };

    let row_map: std::collections::HashMap<(Uuid, Date), employee_work_schedules::EffectiveDayRow> =
        rows.into_iter().map(|(id, r)| ((id, r.date), r)).collect();

    Ok(unique_pairs
        .into_iter()
        .map(|key| {
            let plan = match row_map.get(&key) {
                Some(r) if r.is_open => DayPlan::Open,
                Some(r) if r.is_active && r.is_day_off => DayPlan::Off,
                Some(r) if r.is_active => {
                    DayPlan::Work(ShiftTiming::new(r.start_time, r.end_time, r.grace_minutes))
                }
                _ => default_plan,
            };
            (key, plan)
        })
        .collect())
}

pub async fn current_attendance_schedule(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<crate::models::shift::AttendanceSchedule>> {
    use crate::models::shift::AttendanceSchedule;
    let tz = get_company_timezone(pool, company_id).await;
    let (today, time) = clock::date_and_time_in_tz(pool, &tz).await?;
    let dates = [today - time::Duration::days(1), today];
    let plans = resolve_day_plans(pool, employee_id, company_id, &dates).await?;
    let shift = |timing: ShiftTiming, outside_hours| AttendanceSchedule::Shift {
        start_time: timing.start,
        end_time: timing.end,
        overnight: timing.is_overnight(),
        outside_hours,
    };
    Ok(match (plans[0], plans[1]) {
        (_, DayPlan::Open) => Some(AttendanceSchedule::Open),
        (DayPlan::Work(previous), _) if previous.is_overnight() && time < previous.end => {
            Some(shift(previous, false))
        }
        (_, DayPlan::Work(today)) => Some(shift(
            today,
            time < today.start || (!today.is_overnight() && time >= today.end),
        )),
        (_, DayPlan::Off) => Some(AttendanceSchedule::Off),
        _ => None,
    })
}

pub(crate) async fn company_today(pool: &PgPool, company_id: Uuid) -> AppResult<Date> {
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    Ok(today)
}

async fn company_default(
    pool: impl sqlx::Executor<'_, Database = sqlx::Postgres>,
    company_id: Uuid,
) -> AppResult<Option<CompanyDefaultTiming>> {
    Ok(
        company_work_schedules::find_default_timing(pool, company_id)
            .await?
            .map(
                |(start_time, end_time, grace_minutes)| CompanyDefaultTiming {
                    start_time,
                    end_time,
                    grace_minutes,
                },
            ),
    )
}

// ─── Templates ───

pub async fn list_templates(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<ShiftTemplate>> {
    shift_templates::list(pool, company_id).await
}

fn validate_template(req: &ShiftTemplateRequest) -> AppResult<shift_templates::TemplateValues<'_>> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::BadRequest(
            "Shift name must be 1–60 characters".into(),
        ));
    }
    if req.is_open {
        return Ok(shift_templates::TemplateValues {
            name,
            start: Time::MIDNIGHT,
            end: Time::MIDNIGHT,
            grace: 0,
            unpaid_break_minutes: None,
            is_open: true,
        });
    }
    if let Some(break_mins) = req.unpaid_break_minutes
        && !(0..=480).contains(&break_mins)
    {
        return Err(AppError::BadRequest(
            "Unpaid break minutes must be between 0 and 480".into(),
        ));
    }
    let start = parse_time(&req.start_time)?;
    let end = parse_time(&req.end_time)?;
    let grace = req.grace_minutes.unwrap_or(15);
    validate_timing(start, end, grace)?;
    Ok(shift_templates::TemplateValues {
        name,
        start,
        end,
        grace,
        unpaid_break_minutes: req.unpaid_break_minutes,
        is_open: false,
    })
}

pub async fn create_template(
    pool: &PgPool,
    company_id: Uuid,
    req: &ShiftTemplateRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftTemplate> {
    let values = validate_template(req)?;
    let template = shift_templates::insert(pool, company_id, Uuid::now_v7(), &values).await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        "shift_template",
        Some(template.id),
        None,
        serde_json::to_value(&template).ok(),
        Some("Shift template created"),
        audit_meta,
    )
    .await;
    Ok(template)
}

pub async fn update_template(
    pool: &PgPool,
    company_id: Uuid,
    template_id: Uuid,
    req: &ShiftTemplateRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftTemplate> {
    let existing = shift_templates::get(pool, company_id, template_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift template not found".into()))?;
    let values = validate_template(req)?;
    let template = shift_templates::update(pool, company_id, template_id, &values)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift template not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update",
        "shift_template",
        Some(template.id),
        serde_json::to_value(&existing).ok(),
        serde_json::to_value(&template).ok(),
        Some("Shift template updated (staff schedules keep the times they were saved with)"),
        audit_meta,
    )
    .await;
    Ok(template)
}

pub async fn delete_template(
    pool: &PgPool,
    company_id: Uuid,
    template_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = shift_templates::get(pool, company_id, template_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift template not found".into()))?;
    shift_templates::delete(pool, company_id, template_id).await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        "shift_template",
        Some(template_id),
        serde_json::to_value(&existing).ok(),
        None,
        Some("Shift template deleted (staff schedules keep their times)"),
        audit_meta,
    )
    .await;
    Ok(())
}

// ─── Employee schedules ───

fn row_to_day(r: &EmployeeScheduleRow) -> ShiftDay {
    let mode = if !r.is_active {
        ShiftDayMode::Default
    } else if r.is_open {
        ShiftDayMode::Open
    } else if r.is_day_off {
        ShiftDayMode::Off
    } else {
        ShiftDayMode::Work
    };
    let work = mode == ShiftDayMode::Work;
    ShiftDay {
        day_of_week: r.day_of_week,
        mode,
        start_time: work.then_some(r.start_time),
        end_time: work.then_some(r.end_time),
        grace_minutes: work.then_some(r.grace_minutes),
        shift_template_id: r.shift_template_id,
        template_name: r.template_name.clone(),
    }
}

/// Group stored rows into week versions (newest first). A weekday missing
/// from a version (only possible for rows written before versioning) is shown
/// as the company default.
pub(crate) fn group_versions(rows: &[EmployeeScheduleRow]) -> Vec<ScheduleVersion> {
    let mut by_date: BTreeMap<Date, Vec<&EmployeeScheduleRow>> = BTreeMap::new();
    for r in rows {
        by_date.entry(r.effective_from).or_default().push(r);
    }
    by_date
        .into_iter()
        .rev()
        .map(|(effective_from, rows)| {
            let saved_at = rows
                .iter()
                .map(|r| r.created_at)
                .max()
                .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
            let days = (0..7i16)
                .map(|dow| match rows.iter().find(|r| r.day_of_week == dow) {
                    Some(r) => row_to_day(r),
                    None => ShiftDay {
                        day_of_week: dow,
                        mode: ShiftDayMode::Default,
                        start_time: None,
                        end_time: None,
                        grace_minutes: None,
                        shift_template_id: None,
                        template_name: None,
                    },
                })
                .collect();
            ScheduleVersion {
                effective_from,
                days,
                saved_at,
            }
        })
        .collect()
}

pub async fn get_employee_shifts(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<EmployeeShiftDetail> {
    if !employees::exists_in_company(pool, employee_id, company_id).await? {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    let (full_name, employee_number) = employees::name_and_number(pool, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let today = company_today(pool, company_id).await?;
    let rows = employee_work_schedules::list_for_employee(pool, company_id, employee_id).await?;
    let versions = group_versions(&rows);
    let current_effective_from = versions
        .iter()
        .map(|v| v.effective_from)
        .find(|d| *d <= today);
    Ok(EmployeeShiftDetail {
        employee_id,
        full_name,
        employee_number,
        today,
        company_default: company_default(pool, company_id).await?,
        current_effective_from,
        versions,
    })
}

/// Validate a submitted week into the seven rows to store.
pub(crate) fn build_week_rows(
    req: &SaveEmployeeShiftsRequest,
    templates: &[ShiftTemplate],
) -> AppResult<Vec<NewScheduleRow>> {
    if req.days.len() != 7 {
        return Err(AppError::BadRequest(
            "A shift schedule must list all seven days of the week".into(),
        ));
    }
    let mut seen = [false; 7];
    let mut out = Vec::with_capacity(7);
    for d in &req.days {
        if !(0..=6).contains(&d.day_of_week) || seen[d.day_of_week as usize] {
            return Err(AppError::BadRequest(
                "Each day of the week (0–6) must appear exactly once".into(),
            ));
        }
        seen[d.day_of_week as usize] = true;
        let placeholder = crate::core::datetime::hms(0, 0, 0).expect("midnight");
        let linked = d
            .shift_template_id
            .map(|id| {
                templates
                    .iter()
                    .find(|t| t.id == id)
                    .ok_or_else(|| AppError::BadRequest("Shift template not found".into()))
            })
            .transpose()?;
        let row = match d.mode {
            ShiftDayMode::Default | ShiftDayMode::Open => NewScheduleRow {
                day_of_week: d.day_of_week,
                is_active: d.mode == ShiftDayMode::Open,
                is_day_off: false,
                is_open: d.mode == ShiftDayMode::Open,
                start_time: placeholder,
                end_time: placeholder,
                grace_minutes: 0,
                shift_template_id: linked
                    .filter(|t| d.mode == ShiftDayMode::Open && t.is_open)
                    .map(|t| t.id),
            },
            ShiftDayMode::Off => NewScheduleRow {
                day_of_week: d.day_of_week,
                is_active: true,
                is_day_off: true,
                is_open: false,
                start_time: placeholder,
                end_time: placeholder,
                grace_minutes: 0,
                shift_template_id: None,
            },
            ShiftDayMode::Work => {
                let template = linked;
                let start = match (&d.start_time, template) {
                    (Some(s), _) => parse_time(s)?,
                    (None, Some(t)) => t.start_time,
                    (None, None) => {
                        return Err(AppError::BadRequest(
                            "Each working day needs a start and end time".into(),
                        ));
                    }
                };
                let end = match (&d.end_time, template) {
                    (Some(s), _) => parse_time(s)?,
                    (None, Some(t)) => t.end_time,
                    (None, None) => {
                        return Err(AppError::BadRequest(
                            "Each working day needs a start and end time".into(),
                        ));
                    }
                };
                let grace = d
                    .grace_minutes
                    .or(template.map(|t| t.grace_minutes))
                    .unwrap_or(15);
                validate_timing(start, end, grace)?;
                NewScheduleRow {
                    day_of_week: d.day_of_week,
                    is_active: true,
                    is_day_off: false,
                    is_open: false,
                    start_time: start,
                    end_time: end,
                    grace_minutes: grace,
                    shift_template_id: template.map(|t| t.id),
                }
            }
        };
        out.push(row);
    }
    out.sort_by_key(|r| r.day_of_week);
    Ok(out)
}

/// A dated working shift can supersede an open or off recurring weekday.
pub(super) async fn clear_absence_for_rest_day(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    today: Date,
    tz: &str,
) -> AppResult<()> {
    let rows = employee_work_schedules::find_effective_for_dates(&mut *conn, employee_id, &[today])
        .await?;
    if rows
        .iter()
        .any(|r| r.is_active && (r.is_open || r.is_day_off))
    {
        attendance_records::delete_auto_absent_today(conn, employee_id, tz).await?;
    }
    Ok(())
}

pub(super) async fn clear_absences_for_rest_days(
    conn: &mut sqlx::PgConnection,
    employee_ids: &[Uuid],
    today: Date,
    tz: &str,
) -> AppResult<()> {
    if employee_ids.is_empty() {
        return Ok(());
    }
    let pairs: Vec<(Uuid, Date)> = employee_ids.iter().map(|id| (*id, today)).collect();
    let rows =
        employee_work_schedules::find_effective_for_employee_dates(&mut *conn, &pairs).await?;
    let clear_ids: Vec<Uuid> = rows
        .into_iter()
        .filter(|(_, r)| r.is_active && (r.is_open || r.is_day_off))
        .map(|(emp_id, _)| emp_id)
        .collect();
    if !clear_ids.is_empty() {
        attendance_records::delete_auto_absent_today_many(conn, &clear_ids, tz).await?;
    }
    Ok(())
}

pub async fn save_employee_shifts(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    req: &SaveEmployeeShiftsRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeShiftDetail> {
    if !employees::exists_in_company(pool, employee_id, company_id).await? {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    ensure_editable_date(req.effective_from, today)?;
    let templates = shift_templates::list(pool, company_id).await?;
    let rows = build_week_rows(req, &templates)?;

    let before = employee_work_schedules::list_for_employee(pool, company_id, employee_id).await?;
    let replaced: Vec<ScheduleVersion> = group_versions(&before)
        .into_iter()
        .filter(|v| v.effective_from == req.effective_from)
        .collect();

    let mut tx = pool.begin().await?;
    employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
    employee_work_schedules::delete_version(&mut *tx, company_id, employee_id, req.effective_from)
        .await?;
    for row in &rows {
        employee_work_schedules::insert_row(
            &mut *tx,
            company_id,
            employee_id,
            req.effective_from,
            Some(actor_id),
            row,
        )
        .await?;
    }
    let today_row = &rows[today.weekday().number_days_from_sunday() as usize];
    if req.effective_from == today && (today_row.is_open || today_row.is_day_off) {
        clear_absence_for_rest_day(&mut tx, employee_id, today, &tz).await?;
    }
    tx.commit().await?;

    let detail = get_employee_shifts(pool, company_id, employee_id).await?;
    let saved = detail
        .versions
        .iter()
        .find(|v| v.effective_from == req.effective_from);
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        if replaced.is_empty() {
            "create"
        } else {
            "update"
        },
        "employee_shift_schedule",
        Some(employee_id),
        replaced.first().and_then(|v| serde_json::to_value(v).ok()),
        saved.and_then(|v| serde_json::to_value(v).ok()),
        Some(&format!(
            "Shift schedule saved, effective from {}",
            req.effective_from
        )),
        audit_meta,
    )
    .await;
    let _ = notification_service::notify_shift_published(
        pool,
        company_id,
        &[employee_id],
        &format!(
            "Your weekly shift schedule effective {} has been updated.",
            req.effective_from
        ),
    )
    .await;
    Ok(detail)
}

/// Remove a version that has not started yet. Versions already in force are
/// history and stay; replace them by saving a new version from today.
pub async fn delete_employee_shift_version(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    effective_from: Date,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeShiftDetail> {
    if !employees::exists_in_company(pool, employee_id, company_id).await? {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    let today = company_today(pool, company_id).await?;
    if effective_from <= today {
        return Err(AppError::BadRequest(
            "Only a shift change that has not started yet can be removed".into(),
        ));
    }
    let mut tx = pool.begin().await?;
    employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
    let deleted =
        employee_work_schedules::delete_version(&mut *tx, company_id, employee_id, effective_from)
            .await?;
    if deleted == 0 {
        return Err(AppError::NotFound("Shift schedule not found".into()));
    }
    tx.commit().await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        "employee_shift_schedule",
        Some(employee_id),
        None,
        None,
        Some(&format!(
            "Upcoming shift schedule from {effective_from} removed"
        )),
        audit_meta,
    )
    .await;
    get_employee_shifts(pool, company_id, employee_id).await
}

/// Save or clear a day off for one date. The weekly pattern is left as it is,
/// so the following week shows the usual shift again.
pub async fn set_off_days(
    pool: &PgPool,
    company_id: Uuid,
    req: &SetShiftOffDaysRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<SetShiftOffDaysResult> {
    let mut ids = req.employee_ids.clone();
    ids.sort();
    ids.dedup();
    if ids.is_empty() || ids.len() > 200 {
        return Err(AppError::BadRequest(
            "Select between 1 and 200 distinct employees".into(),
        ));
    }
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    ensure_editable_date(req.date, today)?;

    let mut tx = pool.begin().await?;
    let matched = shift_off_days::matching_employees(&mut *tx, company_id, &ids).await?;
    if matched.is_empty() {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    employees::lock_many_for_update(&mut *tx, &matched, company_id).await?;
    let updated = if req.off {
        shift_off_days::insert_many(&mut *tx, company_id, &matched, req.date, actor_id).await?
    } else {
        shift_off_days::delete_many(&mut *tx, company_id, &matched, req.date).await?
    };
    if req.off && req.date == today {
        for id in &matched {
            attendance_records::delete_auto_absent_today(&mut *tx, *id, &tz).await?;
        }
    }
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        if req.off { "create" } else { "delete" },
        "employee_shift_off_day",
        None,
        None,
        Some(serde_json::json!({
            "date": req.date,
            "employee_ids": matched,
            "updated": updated,
        })),
        Some(if req.off {
            "Day off saved for one date"
        } else {
            "One-date day off removed"
        }),
        audit_meta,
    )
    .await;
    let summary = if req.off {
        format!("{} has been marked as a rest day for you.", req.date)
    } else {
        format!("Your rest day override on {} has been removed.", req.date)
    };
    let _ =
        notification_service::notify_shift_published(pool, company_id, &matched, &summary).await;
    Ok(SetShiftOffDaysResult {
        date: req.date,
        updated: i64::try_from(updated).unwrap_or(i64::MAX),
    })
}

pub async fn overview(
    pool: &PgPool,
    company_id: Uuid,
    date: Option<Date>,
    hide_archived: bool,
) -> AppResult<ShiftOverviewResponse> {
    let date = match date {
        Some(d) => d,
        None => company_today(pool, company_id).await?,
    };
    let default = company_default(pool, company_id).await?;
    let rows = shift_reads::overview_for_date(pool, company_id, date, hide_archived).await?;
    let employees = rows
        .into_iter()
        .map(|r| {
            let own = r.row_is_active == Some(true);
            let off_once = r.off_once;
            let (mode, start, end, grace, template) = if own && r.row_is_day_off == Some(true) {
                (ShiftDayMode::Off, None, None, None, None)
            } else if r.row_is_open == Some(true) {
                (ShiftDayMode::Open, None, None, None, r.row_template_name)
            } else if own {
                (
                    ShiftDayMode::Work,
                    r.row_start_time,
                    r.row_end_time,
                    r.row_grace_minutes,
                    r.row_template_name,
                )
            } else {
                (
                    ShiftDayMode::Default,
                    default.as_ref().map(|d| d.start_time),
                    default.as_ref().map(|d| d.end_time),
                    default.as_ref().map(|d| d.grace_minutes),
                    None,
                )
            };
            EmployeeShiftOverview {
                employee_id: r.employee_id,
                full_name: r.full_name,
                employee_number: r.employee_number,
                department: r.department,
                mode,
                start_time: start,
                end_time: end,
                grace_minutes: grace,
                template_name: template,
                has_own_schedule: r.current_effective_from.is_some(),
                current_effective_from: r.current_effective_from,
                next_effective_from: r.next_effective_from,
                off_once,
            }
        })
        .collect();
    Ok(ShiftOverviewResponse {
        date,
        company_default: default,
        employees,
    })
}

fn shift_duration_minutes(start: Time, end: Time, unpaid_break_minutes: i32) -> i32 {
    let start_secs =
        start.hour() as i32 * 3600 + start.minute() as i32 * 60 + start.second() as i32;
    let end_secs = end.hour() as i32 * 3600 + end.minute() as i32 * 60 + end.second() as i32;
    let gross_mins = if end_secs <= start_secs {
        ((end_secs + 86_400) - start_secs) / 60
    } else {
        (end_secs - start_secs) / 60
    };
    (gross_mins - unpaid_break_minutes.max(0)).max(0)
}

#[allow(clippy::type_complexity)]
fn resolve_range_cell(
    r: &EmployeeShiftRangeRow,
    default_sched: Option<&crate::models::work_schedule::WorkSchedule>,
    working_days: &HashMap<i16, bool>,
    holiday_map: &HashMap<Date, String>,
) -> WeekRosterCell {
    let dow = r.work_date.weekday().number_days_from_sunday() as i16;
    let own = r.row_is_active == Some(true);
    let default_break = default_sched.map(|d| d.unpaid_break_minutes).unwrap_or(0);
    let holiday_name = holiday_map.get(&r.work_date).cloned();
    let is_holiday = holiday_name.is_some();
    let on_leave = r.leave_status.as_deref() == Some("approved");

    let (mode, start, end, grace, unpaid_break, template_id, template_name, scheduled_minutes) =
        if own && r.row_is_day_off == Some(true) {
            (ShiftDayMode::Off, None, None, None, None, None, None, 0)
        } else if r.row_is_open == Some(true) {
            (
                ShiftDayMode::Open,
                None,
                None,
                None,
                None,
                r.row_template_id,
                r.row_template_name.clone(),
                0,
            )
        } else if own {
            let brk = r.row_template_unpaid_break_minutes.unwrap_or(default_break);
            let mins = match (r.row_start_time, r.row_end_time) {
                (Some(s), Some(e)) => shift_duration_minutes(s, e, brk),
                _ => 0,
            };
            (
                ShiftDayMode::Work,
                r.row_start_time,
                r.row_end_time,
                r.row_grace_minutes,
                Some(brk),
                r.row_template_id,
                r.row_template_name.clone(),
                mins,
            )
        } else {
            let company_is_working = working_days.get(&dow).copied().unwrap_or(true);
            let mins = if company_is_working {
                default_sched
                    .map(|d| {
                        shift_duration_minutes(d.start_time, d.end_time, d.unpaid_break_minutes)
                    })
                    .unwrap_or(0)
            } else {
                0
            };
            (
                ShiftDayMode::Default,
                default_sched.map(|d| d.start_time),
                default_sched.map(|d| d.end_time),
                default_sched.map(|d| d.grace_minutes),
                default_sched.map(|d| d.unpaid_break_minutes),
                None,
                None,
                mins,
            )
        };

    WeekRosterCell {
        date: r.work_date,
        day_of_week: dow,
        mode,
        start_time: start,
        end_time: end,
        grace_minutes: grace,
        unpaid_break_minutes: unpaid_break,
        shift_template_id: template_id,
        template_name,
        scheduled_minutes,
        off_once: r.off_once,
        has_date_override: r.has_date_override,
        is_holiday,
        holiday_name,
        on_leave,
        leave_type_name: r.leave_type_name.clone(),
        leave_status: r.leave_status.clone(),
    }
}

fn build_compliance_warnings(
    days: &[WeekRosterCell],
    weekly_scheduled_minutes: i32,
    rest_days_count: i32,
    monthly_ot_minutes: i64,
) -> Vec<ShiftComplianceWarning> {
    let mut warnings = Vec::new();
    // EA 1955 s.60A(1): normal hours of work limit = 45 hours/week (2700 minutes)
    if weekly_scheduled_minutes > 45 * 60 {
        warnings.push(ShiftComplianceWarning {
            code: "weekly_hours_exceeded".into(),
            severity: "warning".into(),
            date: None,
            details: serde_json::json!({
                "scheduled_minutes": weekly_scheduled_minutes,
                "limit_minutes": 45 * 60,
            }),
        });
    }
    // EA 1955 s.59(1): at least 1 rest day in every 7-day week
    if rest_days_count == 0 {
        warnings.push(ShiftComplianceWarning {
            code: "no_weekly_rest_day".into(),
            severity: "warning".into(),
            date: None,
            details: serde_json::json!({}),
        });
    }
    // Turnaround < 8 hours between consecutive fixed shifts
    for pair in days.windows(2) {
        let prev = &pair[0];
        let next = &pair[1];
        if prev.scheduled_minutes > 0
            && next.scheduled_minutes > 0
            && !prev.on_leave
            && !next.on_leave
            && let (Some(ps), Some(pe), Some(ns)) =
                (prev.start_time, prev.end_time, next.start_time)
        {
            let prev_end_date = if pe <= ps {
                prev.date + Duration::days(1)
            } else {
                prev.date
            };
            let prev_end_dt = PrimitiveDateTime::new(prev_end_date, pe);
            let next_start_dt = PrimitiveDateTime::new(next.date, ns);
            let gap_minutes = (next_start_dt - prev_end_dt).whole_minutes();
            if gap_minutes < 8 * 60 {
                warnings.push(ShiftComplianceWarning {
                    code: "short_turnaround".into(),
                    severity: "warning".into(),
                    date: Some(next.date),
                    details: serde_json::json!({
                        "rest_minutes": gap_minutes,
                        "minimum_minutes": 8 * 60,
                    }),
                });
            }
        }
    }
    // Employment (Limitation of Overtime Work) Regulations 1980: 104 hours/month
    if monthly_ot_minutes > 104 * 60 {
        warnings.push(ShiftComplianceWarning {
            code: "monthly_ot_limit_exceeded".into(),
            severity: "critical".into(),
            date: None,
            details: serde_json::json!({
                "monthly_ot_minutes": monthly_ot_minutes,
                "limit_minutes": 104 * 60,
            }),
        });
    } else if monthly_ot_minutes >= 90 * 60 {
        warnings.push(ShiftComplianceWarning {
            code: "monthly_ot_limit_near".into(),
            severity: "warning".into(),
            date: None,
            details: serde_json::json!({
                "monthly_ot_minutes": monthly_ot_minutes,
                "limit_minutes": 104 * 60,
            }),
        });
    }
    warnings
}

/// 7-day hospitality roster view with leave/holiday overlays, EA 1955 warnings,
/// and per-day template coverage summary.
pub async fn week_roster(
    pool: &PgPool,
    company_id: Uuid,
    start_date: Option<Date>,
    hide_archived: bool,
) -> AppResult<WeekRosterResponse> {
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    let week_start = match start_date {
        Some(d) => d,
        None => {
            let offset = i64::from(today.weekday().number_days_from_monday());
            today - Duration::days(offset)
        }
    };
    let week_end = week_start + Duration::days(6);

    let default_sched = company_work_schedules::get_default(pool, company_id).await?;
    let company_default = default_sched.as_ref().map(|d| CompanyDefaultTiming {
        start_time: d.start_time,
        end_time: d.end_time,
        grace_minutes: d.grace_minutes,
    });

    let working_days: HashMap<i16, bool> = working_day_config::list_for_company(pool, company_id)
        .await?
        .into_iter()
        .map(|w| (w.day_of_week, w.is_working_day))
        .collect();

    let mut holiday_map: HashMap<Date, String> = HashMap::new();
    for h in holidays::list_for_range(pool, company_id, week_start, week_end).await? {
        holiday_map.entry(h.date).or_insert(h.name);
    }

    let month_start = Date::from_calendar_date(week_start.year(), week_start.month(), 1)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let (next_year, next_month) = if week_start.month() == time::Month::December {
        (week_start.year() + 1, time::Month::January)
    } else {
        (week_start.year(), week_start.month().next())
    };
    let next_month_start = Date::from_calendar_date(next_year, next_month, 1)
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let ot_map: HashMap<Uuid, i64> = shift_reads::monthly_ot_minutes_for_company(
        pool,
        company_id,
        &tz,
        month_start,
        next_month_start,
    )
    .await?
    .into_iter()
    .map(|r| (r.employee_id, r.ot_minutes))
    .collect();

    let rows = shift_reads::overview_for_date_range(
        pool,
        company_id,
        week_start,
        week_end,
        None,
        hide_archived,
    )
    .await?;

    struct EmpAcc {
        employee_id: Uuid,
        full_name: String,
        employee_number: String,
        department: Option<String>,
        current_effective_from: Option<Date>,
        next_effective_from: Option<Date>,
        days: Vec<WeekRosterCell>,
    }

    let mut accs: Vec<EmpAcc> = Vec::new();
    let mut emp_idx: HashMap<Uuid, usize> = HashMap::new();
    for r in rows {
        let idx = if let Some(&i) = emp_idx.get(&r.employee_id) {
            i
        } else {
            let i = accs.len();
            emp_idx.insert(r.employee_id, i);
            accs.push(EmpAcc {
                employee_id: r.employee_id,
                full_name: r.full_name.clone(),
                employee_number: r.employee_number.clone(),
                department: r.department.clone(),
                current_effective_from: r.current_effective_from,
                next_effective_from: r.next_effective_from,
                days: Vec::with_capacity(7),
            });
            i
        };
        let cell = resolve_range_cell(&r, default_sched.as_ref(), &working_days, &holiday_map);
        accs[idx].days.push(cell);
    }

    type DailyCountBucket = (i64, i64, i64, BTreeMap<(Option<Uuid>, String), i64>);
    let mut daily_counts: Vec<DailyCountBucket> = vec![(0, 0, 0, BTreeMap::new()); 7];

    let employees: Vec<WeekRosterEmployee> = accs
        .into_iter()
        .map(|emp| {
            let mut weekly_scheduled_minutes = 0;
            let mut rest_days_count = 0;
            for (day_i, cell) in emp.days.iter().enumerate() {
                let dow = cell.day_of_week;
                let default_working = working_days.get(&dow).copied().unwrap_or(true);
                let is_rest = cell.mode == ShiftDayMode::Off
                    || (cell.mode == ShiftDayMode::Default && !default_working);
                if is_rest {
                    rest_days_count += 1;
                }
                if !cell.on_leave {
                    weekly_scheduled_minutes += cell.scheduled_minutes;
                }
                if let Some((sched, off, leave, by_tpl)) = daily_counts.get_mut(day_i) {
                    if cell.on_leave {
                        *leave += 1;
                    } else if is_rest {
                        *off += 1;
                    } else {
                        *sched += 1;
                        let key = match cell.mode {
                            ShiftDayMode::Work => (
                                cell.shift_template_id,
                                cell.template_name
                                    .clone()
                                    .unwrap_or_else(|| "Custom shift".to_string()),
                            ),
                            ShiftDayMode::Open => (
                                cell.shift_template_id,
                                cell.template_name
                                    .clone()
                                    .unwrap_or_else(|| "Flexible / Open".to_string()),
                            ),
                            ShiftDayMode::Default => (None, "Company default".to_string()),
                            ShiftDayMode::Off => (None, "Off".to_string()),
                        };
                        *by_tpl.entry(key).or_insert(0) += 1;
                    }
                }
            }
            let monthly_ot_minutes = ot_map.get(&emp.employee_id).copied().unwrap_or(0);
            let warnings = build_compliance_warnings(
                &emp.days,
                weekly_scheduled_minutes,
                rest_days_count,
                monthly_ot_minutes,
            );
            WeekRosterEmployee {
                employee_id: emp.employee_id,
                full_name: emp.full_name,
                employee_number: emp.employee_number,
                department: emp.department,
                has_own_schedule: emp.current_effective_from.is_some(),
                current_effective_from: emp.current_effective_from,
                next_effective_from: emp.next_effective_from,
                weekly_scheduled_minutes,
                rest_days_count,
                monthly_ot_minutes,
                warnings,
                days: emp.days,
            }
        })
        .collect();

    let daily_coverage: Vec<DailyCoverageSummary> = (0..7)
        .map(|day_i| {
            let date = week_start + Duration::days(day_i as i64);
            let (scheduled_count, off_count, leave_count, by_tpl) = daily_counts
                .get(day_i)
                .cloned()
                .unwrap_or((0, 0, 0, BTreeMap::new()));
            let holiday_name = holiday_map.get(&date).cloned();
            let by_template = by_tpl
                .into_iter()
                .map(
                    |((template_id, template_name), count)| TemplateCoverageCount {
                        template_id,
                        template_name,
                        count,
                    },
                )
                .collect();
            DailyCoverageSummary {
                date,
                scheduled_count,
                off_count,
                leave_count,
                is_holiday: holiday_name.is_some(),
                holiday_name,
                by_template,
            }
        })
        .collect();

    Ok(WeekRosterResponse {
        start_date: week_start,
        end_date: week_end,
        today,
        company_default,
        employees,
        daily_coverage,
    })
}

fn build_dated_row(
    req: &SetDatedShiftRequest,
    templates: &[ShiftTemplate],
) -> AppResult<NewScheduleRow> {
    let dow = req.date.weekday().number_days_from_sunday() as i16;
    let placeholder = crate::core::datetime::hms(0, 0, 0).expect("midnight");
    let linked = req
        .shift_template_id
        .map(|id| {
            templates
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(|| AppError::BadRequest("Shift template not found".into()))
        })
        .transpose()?;
    Ok(match req.mode {
        ShiftDayMode::Default | ShiftDayMode::Open => NewScheduleRow {
            day_of_week: dow,
            is_active: req.mode == ShiftDayMode::Open,
            is_day_off: false,
            is_open: req.mode == ShiftDayMode::Open,
            start_time: placeholder,
            end_time: placeholder,
            grace_minutes: 0,
            shift_template_id: linked
                .filter(|t| req.mode == ShiftDayMode::Open && t.is_open)
                .map(|t| t.id),
        },
        ShiftDayMode::Off => NewScheduleRow {
            day_of_week: dow,
            is_active: true,
            is_day_off: true,
            is_open: false,
            start_time: placeholder,
            end_time: placeholder,
            grace_minutes: 0,
            shift_template_id: None,
        },
        ShiftDayMode::Work => {
            let template = linked;
            let start = match (&req.start_time, template) {
                (Some(s), _) => parse_time(s)?,
                (None, Some(t)) => t.start_time,
                (None, None) => {
                    return Err(AppError::BadRequest(
                        "Each working day needs a start and end time".into(),
                    ));
                }
            };
            let end = match (&req.end_time, template) {
                (Some(s), _) => parse_time(s)?,
                (None, Some(t)) => t.end_time,
                (None, None) => {
                    return Err(AppError::BadRequest(
                        "Each working day needs a start and end time".into(),
                    ));
                }
            };
            let grace = req
                .grace_minutes
                .or(template.map(|t| t.grace_minutes))
                .unwrap_or(15);
            validate_timing(start, end, grace)?;
            NewScheduleRow {
                day_of_week: dow,
                is_active: true,
                is_day_off: false,
                is_open: false,
                start_time: start,
                end_time: end,
                grace_minutes: grace,
                shift_template_id: template.map(|t| t.id),
            }
        }
    })
}

/// Set or override a shift for specific employees on one calendar date only.
pub async fn set_dated_shifts(
    pool: &PgPool,
    company_id: Uuid,
    req: &SetDatedShiftRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<SetDatedShiftResult> {
    let mut ids = req.employee_ids.clone();
    ids.sort();
    ids.dedup();
    if ids.is_empty() || ids.len() > 200 {
        return Err(AppError::BadRequest(
            "Select between 1 and 200 distinct employees".into(),
        ));
    }
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    ensure_editable_date(req.date, today)?;

    let templates = shift_templates::list(pool, company_id).await?;
    let row = build_dated_row(req, &templates)?;

    let mut tx = pool.begin().await?;
    let matched = shift_off_days::matching_employees(&mut *tx, company_id, &ids).await?;
    if matched.is_empty() {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    employees::lock_many_for_update(&mut *tx, &matched, company_id).await?;

    for &emp_id in &matched {
        employee_work_schedules::upsert_date(&mut tx, company_id, emp_id, req.date, actor_id, &row)
            .await?;
        if req.date == today && (row.is_day_off || row.is_open) {
            attendance_records::delete_auto_absent_today(&mut *tx, emp_id, &tz).await?;
        }
    }
    tx.commit().await?;

    let updated = i64::try_from(matched.len()).unwrap_or(i64::MAX);
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update",
        "employee_dated_shift",
        None,
        None,
        Some(serde_json::json!({
            "date": req.date,
            "mode": req.mode,
            "shift_template_id": row.shift_template_id,
            "employee_ids": matched,
        })),
        Some("Dated shift override saved for one date"),
        audit_meta,
    )
    .await;

    let _ = notification_service::notify_shift_published(
        pool,
        company_id,
        &matched,
        &format!("Your shift for {} has been updated.", req.date),
    )
    .await;

    Ok(SetDatedShiftResult {
        date: req.date,
        updated,
    })
}

/// Copy one 7-day week's effective roster assignments onto another week starting today or later.
pub async fn copy_previous_week(
    pool: &PgPool,
    company_id: Uuid,
    req: &CopyWeekRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<CopyWeekResult> {
    if req.source_start_date == req.target_start_date {
        return Err(AppError::BadRequest(
            "Source week and target week must be different".into(),
        ));
    }
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    ensure_editable_date(req.target_start_date, today)?;
    ensure_editable_date(req.target_start_date + Duration::days(6), today)?;

    let source_end = req.source_start_date + Duration::days(6);
    let default_sched = company_work_schedules::get_default(pool, company_id).await?;
    let working_days: HashMap<i16, bool> = working_day_config::list_for_company(pool, company_id)
        .await?
        .into_iter()
        .map(|w| (w.day_of_week, w.is_working_day))
        .collect();
    let rows = shift_reads::overview_for_date_range(
        pool,
        company_id,
        req.source_start_date,
        source_end,
        None,
        false,
    )
    .await?;

    let filter_ids: Option<HashSet<Uuid>> = req
        .employee_ids
        .as_ref()
        .map(|ids| ids.iter().copied().collect());
    if let Some(ref f) = filter_ids
        && (f.is_empty() || f.len() > 200)
    {
        return Err(AppError::BadRequest(
            "Select between 1 and 200 distinct employees".into(),
        ));
    }

    let placeholder = crate::core::datetime::hms(0, 0, 0).expect("midnight");
    let holiday_map = HashMap::new();
    let mut ops: Vec<(Uuid, Date, NewScheduleRow)> = Vec::new();
    let mut emp_set: HashSet<Uuid> = HashSet::new();

    for r in &rows {
        if let Some(ref f) = filter_ids
            && !f.contains(&r.employee_id)
        {
            continue;
        }
        let offset = (r.work_date - req.source_start_date).whole_days();
        if !(0..=6).contains(&offset) {
            continue;
        }
        let target_date = req.target_start_date + Duration::days(offset);
        let cell = resolve_range_cell(r, default_sched.as_ref(), &working_days, &holiday_map);
        let target_dow = target_date.weekday().number_days_from_sunday() as i16;
        let sched_row = match cell.mode {
            ShiftDayMode::Default => NewScheduleRow {
                day_of_week: target_dow,
                is_active: false,
                is_day_off: false,
                is_open: false,
                start_time: placeholder,
                end_time: placeholder,
                grace_minutes: 0,
                shift_template_id: None,
            },
            ShiftDayMode::Off => NewScheduleRow {
                day_of_week: target_dow,
                is_active: true,
                is_day_off: true,
                is_open: false,
                start_time: placeholder,
                end_time: placeholder,
                grace_minutes: 0,
                shift_template_id: None,
            },
            ShiftDayMode::Open => NewScheduleRow {
                day_of_week: target_dow,
                is_active: true,
                is_day_off: false,
                is_open: true,
                start_time: placeholder,
                end_time: placeholder,
                grace_minutes: 0,
                shift_template_id: cell.shift_template_id,
            },
            ShiftDayMode::Work => NewScheduleRow {
                day_of_week: target_dow,
                is_active: true,
                is_day_off: false,
                is_open: false,
                start_time: cell.start_time.unwrap_or(placeholder),
                end_time: cell.end_time.unwrap_or(placeholder),
                grace_minutes: cell.grace_minutes.unwrap_or(15),
                shift_template_id: cell.shift_template_id,
            },
        };
        emp_set.insert(r.employee_id);
        ops.push((r.employee_id, target_date, sched_row));
    }

    let mut locked_ids: Vec<Uuid> = emp_set.into_iter().collect();
    locked_ids.sort();
    if locked_ids.is_empty() {
        return Err(AppError::NotFound("Employee not found".into()));
    }

    let mut tx = pool.begin().await?;
    employees::lock_many_for_update(&mut *tx, &locked_ids, company_id).await?;
    for (emp_id, target_date, sched_row) in &ops {
        employee_work_schedules::upsert_date(
            &mut tx,
            company_id,
            *emp_id,
            *target_date,
            actor_id,
            sched_row,
        )
        .await?;
        if *target_date == today && (sched_row.is_day_off || sched_row.is_open) {
            attendance_records::delete_auto_absent_today(&mut *tx, *emp_id, &tz).await?;
        }
    }
    tx.commit().await?;

    let updated_employees = locked_ids.len();
    let updated_days = ops.len();
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        "employee_week_copy",
        None,
        None,
        Some(serde_json::json!({
            "source_start_date": req.source_start_date,
            "target_start_date": req.target_start_date,
            "updated_employees": updated_employees,
            "updated_days": updated_days,
        })),
        Some("Copied weekly shift roster"),
        audit_meta,
    )
    .await;

    let _ = notification_service::notify_shift_published(
        pool,
        company_id,
        &locked_ids,
        &format!(
            "Your shift schedule for week starting {} has been published.",
            req.target_start_date
        ),
    )
    .await;

    Ok(CopyWeekResult {
        source_start_date: req.source_start_date,
        target_start_date: req.target_start_date,
        updated_employees,
        updated_days,
    })
}

/// Self-service upcoming shifts for the signed-in employee.
pub async fn get_my_shifts(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    start_date: Option<Date>,
    days: Option<i64>,
) -> AppResult<PortalShiftsResponse> {
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    let start = start_date.unwrap_or(today);
    let num_days = days.unwrap_or(14).clamp(1, 60);
    let end = start + Duration::days(num_days - 1);

    let default_sched = company_work_schedules::get_default(pool, company_id).await?;
    let company_default = default_sched.as_ref().map(|d| CompanyDefaultTiming {
        start_time: d.start_time,
        end_time: d.end_time,
        grace_minutes: d.grace_minutes,
    });
    let working_days: HashMap<i16, bool> = working_day_config::list_for_company(pool, company_id)
        .await?
        .into_iter()
        .map(|w| (w.day_of_week, w.is_working_day))
        .collect();

    let mut holiday_map: HashMap<Date, String> = HashMap::new();
    for h in holidays::list_for_range(pool, company_id, start, end).await? {
        holiday_map.entry(h.date).or_insert(h.name);
    }

    let rows = shift_reads::overview_for_date_range(
        pool,
        company_id,
        start,
        end,
        Some(employee_id),
        false,
    )
    .await?;

    let days_out = rows
        .iter()
        .map(|r| {
            let cell = resolve_range_cell(r, default_sched.as_ref(), &working_days, &holiday_map);
            let default_working = working_days.get(&cell.day_of_week).copied().unwrap_or(true);
            let mode = if cell.mode == ShiftDayMode::Default && !default_working {
                ShiftDayMode::Off
            } else {
                cell.mode
            };
            PortalShiftDay {
                date: cell.date,
                day_of_week: cell.day_of_week,
                mode,
                start_time: if mode == ShiftDayMode::Off {
                    None
                } else {
                    cell.start_time
                },
                end_time: if mode == ShiftDayMode::Off {
                    None
                } else {
                    cell.end_time
                },
                grace_minutes: if mode == ShiftDayMode::Off {
                    None
                } else {
                    cell.grace_minutes
                },
                unpaid_break_minutes: if mode == ShiftDayMode::Off {
                    None
                } else {
                    cell.unpaid_break_minutes
                },
                template_name: cell.template_name,
                off_once: cell.off_once,
                has_date_override: cell.has_date_override,
                is_holiday: cell.is_holiday,
                holiday_name: cell.holiday_name,
                on_leave: cell.on_leave,
                leave_type_name: cell.leave_type_name,
                leave_status: cell.leave_status,
            }
        })
        .collect();

    Ok(PortalShiftsResponse {
        start_date: start,
        end_date: end,
        timezone: tz,
        company_default,
        days: days_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::shift::ShiftDayInput;

    fn day(dow: i16, mode: ShiftDayMode, s: Option<&str>, e: Option<&str>) -> ShiftDayInput {
        ShiftDayInput {
            day_of_week: dow,
            mode,
            start_time: s.map(str::to_string),
            end_time: e.map(str::to_string),
            grace_minutes: None,
            shift_template_id: None,
        }
    }

    fn req(days: Vec<ShiftDayInput>) -> SaveEmployeeShiftsRequest {
        SaveEmployeeShiftsRequest {
            effective_from: crate::core::datetime::ymd(2026, 12, 7).unwrap(),
            days,
        }
    }

    fn night_week() -> Vec<ShiftDayInput> {
        (0..7)
            .map(|d| {
                if d == 0 {
                    day(d, ShiftDayMode::Off, None, None)
                } else {
                    day(d, ShiftDayMode::Work, Some("22:00"), Some("07:00"))
                }
            })
            .collect()
    }

    #[test]
    fn a_day_off_can_start_today_and_not_before_or_past_a_year() {
        let today = crate::core::datetime::ymd(2026, 12, 3).unwrap();
        assert!(ensure_editable_date(today, today).is_ok());
        assert!(ensure_editable_date(today + time::Duration::days(366), today).is_ok());
        assert!(ensure_editable_date(today - time::Duration::days(1), today).is_err());
        assert!(ensure_editable_date(today + time::Duration::days(367), today).is_err());
    }

    #[test]
    fn a_full_week_with_an_overnight_shift_is_accepted() {
        let rows = build_week_rows(&req(night_week()), &[]).unwrap();
        assert_eq!(rows.len(), 7);
        assert!(rows[0].is_day_off && rows[0].is_active);
        assert_eq!(
            rows[1].start_time,
            crate::core::datetime::hms(22, 0, 0).unwrap()
        );
        assert_eq!(
            rows[1].end_time,
            crate::core::datetime::hms(7, 0, 0).unwrap()
        );
        assert_eq!(rows[1].grace_minutes, 15);
    }

    #[test]
    fn a_partial_or_duplicated_week_is_rejected() {
        let mut short = night_week();
        short.pop();
        assert!(build_week_rows(&req(short), &[]).is_err());
        let mut dup = night_week();
        dup[6].day_of_week = 5;
        assert!(build_week_rows(&req(dup), &[]).is_err());
    }

    #[test]
    fn equal_start_and_end_or_missing_times_are_rejected() {
        let mut same = night_week();
        same[2] = day(2, ShiftDayMode::Work, Some("09:00"), Some("09:00"));
        assert!(build_week_rows(&req(same), &[]).is_err());
        let mut missing = night_week();
        missing[3] = day(3, ShiftDayMode::Work, None, Some("18:00"));
        assert!(build_week_rows(&req(missing), &[]).is_err());
    }

    #[test]
    fn a_template_fills_times_and_unknown_templates_are_rejected() {
        let tpl = ShiftTemplate {
            id: Uuid::nil(),
            is_open: false,
            company_id: Uuid::nil(),
            name: "Night".into(),
            start_time: crate::core::datetime::hms(23, 0, 0).unwrap(),
            end_time: crate::core::datetime::hms(8, 0, 0).unwrap(),
            grace_minutes: 5,
            unpaid_break_minutes: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            updated_at: time::OffsetDateTime::UNIX_EPOCH,
        };
        let mut week = night_week();
        week[4] = ShiftDayInput {
            shift_template_id: Some(Uuid::nil()),
            ..day(4, ShiftDayMode::Work, None, None)
        };
        let rows = build_week_rows(&req(week), std::slice::from_ref(&tpl)).unwrap();
        assert_eq!(rows[4].start_time, tpl.start_time);
        assert_eq!(rows[4].grace_minutes, 5);
        assert_eq!(rows[4].shift_template_id, Some(Uuid::nil()));

        let mut bad = night_week();
        bad[4].shift_template_id = Some(Uuid::from_u128(7));
        assert!(build_week_rows(&req(bad), &[tpl]).is_err());
    }

    #[test]
    fn versions_group_newest_first_and_fill_missing_days_as_default() {
        let mk = |dow: i16, from: (i32, u32, u32)| EmployeeScheduleRow {
            day_of_week: dow,
            effective_from: crate::core::datetime::ymd(from.0, from.1, from.2).unwrap(),
            is_active: true,
            is_day_off: false,
            is_open: false,
            start_time: crate::core::datetime::hms(9, 0, 0).unwrap(),
            end_time: crate::core::datetime::hms(18, 0, 0).unwrap(),
            grace_minutes: 15,
            shift_template_id: None,
            template_name: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
        };
        let rows = vec![
            mk(1, (1970, 1, 1)),
            mk(1, (2026, 12, 7)),
            mk(2, (2026, 12, 7)),
        ];
        let v = group_versions(&rows);
        assert_eq!(v.len(), 2);
        assert_eq!(
            v[0].effective_from,
            crate::core::datetime::ymd(2026, 12, 7).unwrap()
        );
        assert_eq!(v[1].days.len(), 7);
        assert_eq!(v[1].days[0].mode, ShiftDayMode::Default);
        assert_eq!(v[1].days[1].mode, ShiftDayMode::Work);
    }
}
