//! Per-employee shift schedules and shift templates.
//!
//! A schedule is saved as a whole week with an `effective_from` date. Saving a
//! new week never edits an older one, so dates before the change keep the
//! shift they were judged against. Only versions starting today or later can
//! be written or removed.

mod bulk;
pub(crate) mod import;
mod import_settings;
pub use bulk::{preview_bulk, publish_bulk};

use std::collections::BTreeMap;

use sqlx::PgPool;
use time::{Date, Time};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    CompanyDefaultTiming, EmployeeScheduleRow, EmployeeShiftDetail, EmployeeShiftOverview,
    SaveEmployeeShiftsRequest, ScheduleVersion, SetShiftOffDaysRequest, SetShiftOffDaysResult,
    ShiftDay, ShiftDayMode, ShiftOverviewResponse, ShiftTemplate, ShiftTemplateRequest,
};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::reads::shifts as shift_reads;
use crate::repositories::{
    attendance_records, clock, company_work_schedules, employees, shift_off_days, shift_templates,
};
use crate::services::attendance_service::get_company_timezone;
use crate::services::audit_service::{self, AuditRequestMeta};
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
            is_open: true,
        });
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
