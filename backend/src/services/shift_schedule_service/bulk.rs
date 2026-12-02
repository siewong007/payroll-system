use std::collections::HashSet;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::core::crypto::sha256_hex;
use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    BulkShiftDayChange, BulkShiftEmployee, BulkShiftPreview, BulkShiftPublished, BulkShiftRequest,
    CompanyDefaultTiming, PublishBulkShiftRequest, ShiftDay, ShiftDayMode,
};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::reads::shifts as shift_reads;
use crate::repositories::{attendance_records, clock, employees, shift_templates};
use crate::services::attendance_service::get_company_timezone;
use crate::services::audit_service::{self, AuditRequestMeta};

use super::{MAX_FUTURE_DAYS, company_default, company_today, group_versions};

pub(super) type EmployeePattern = (Uuid, [Option<Assignment>; 7]);

#[derive(Clone, Copy)]
pub(super) enum Assignment {
    Template(Uuid),
    Open,
    Off,
    /// Company work schedule, with no own shift.
    Default,
    /// Own hours that are not a named template.
    Custom {
        start: chrono::NaiveTime,
        end: chrono::NaiveTime,
        grace: i32,
    },
}

#[derive(Serialize)]
struct PlannedEmployee {
    review: BulkShiftEmployee,
    baseline_saved_at: Option<DateTime<Utc>>,
    days: Vec<ShiftDay>,
}

struct BatchPlan {
    token: String,
    employees: Vec<PlannedEmployee>,
    default_timing: Option<CompanyDefaultTiming>,
}

fn invalid(message: &str) -> AppError {
    AppError::BadRequest(message.into())
}

async fn validate_batch(pool: &PgPool, company: Uuid, batch: &BulkShiftRequest) -> AppResult<()> {
    if batch.employee_ids.is_empty()
        || batch.employee_ids.len() > 200
        || batch.employee_ids.iter().collect::<HashSet<_>>().len() != batch.employee_ids.len()
    {
        return Err(invalid("Select between 1 and 200 distinct employees"));
    }
    if batch.weekdays.is_empty()
        || batch.weekdays.iter().any(|day| !(0..7).contains(day))
        || batch.weekdays.iter().collect::<HashSet<_>>().len() != batch.weekdays.len()
    {
        return Err(invalid("Select valid, distinct weekdays for the pattern"));
    }
    validate_date(pool, company, batch.effective_from).await
}

pub(super) async fn validate_date(pool: &PgPool, company: Uuid, date: NaiveDate) -> AppResult<()> {
    let today = company_today(pool, company).await?;
    if !(0..=MAX_FUTURE_DAYS).contains(&(date - today).num_days()) {
        return Err(invalid(
            "A bulk shift change must start within the next year",
        ));
    }
    Ok(())
}

fn bulk_patterns(batch: &BulkShiftRequest) -> Vec<EmployeePattern> {
    let mut days = [None; 7];
    for &weekday in &batch.weekdays {
        days[weekday as usize] = Some(Assignment::Template(batch.template_id));
    }
    batch.employee_ids.iter().map(|&id| (id, days)).collect()
}

async fn plan(
    conn: &mut PgConnection,
    company: Uuid,
    effective_from: NaiveDate,
    patterns: &[EmployeePattern],
    default_timing: Option<CompanyDefaultTiming>,
) -> AppResult<BatchPlan> {
    let active: HashSet<_> = shift_reads::overview_for_date(&mut *conn, company, effective_from)
        .await?
        .into_iter()
        .map(|row| row.employee_id)
        .collect();
    let templates = shift_templates::list(&mut *conn, company).await?;
    let mut planned = Vec::with_capacity(patterns.len());

    for (employee_id, pattern) in patterns {
        let employee_id = *employee_id;
        if !active.contains(&employee_id) {
            return Err(AppError::NotFound(
                "An employee is unavailable for scheduling".into(),
            ));
        }
        let rows =
            employee_work_schedules::list_for_employee(&mut *conn, company, employee_id).await?;
        let versions = group_versions(&rows);
        let baseline = versions
            .iter()
            .find(|version| version.effective_from <= effective_from);
        let mut changes = Vec::new();
        let mut days = Vec::with_capacity(7);
        for (index, assignment) in pattern.iter().enumerate() {
            let empty = ShiftDay {
                day_of_week: index as i16,
                mode: ShiftDayMode::Default,
                start_time: None,
                end_time: None,
                grace_minutes: None,
                shift_template_id: None,
                template_name: None,
            };
            let before =
                baseline.map_or_else(|| empty.clone(), |version| version.days[index].clone());
            let after = match assignment {
                None => before.clone(),
                Some(Assignment::Open) => ShiftDay {
                    mode: ShiftDayMode::Open,
                    ..empty
                },
                Some(Assignment::Off) => ShiftDay {
                    mode: ShiftDayMode::Off,
                    ..empty
                },
                Some(Assignment::Default) => empty.clone(),
                Some(Assignment::Custom { start, end, grace }) => ShiftDay {
                    mode: ShiftDayMode::Work,
                    start_time: Some(*start),
                    end_time: Some(*end),
                    grace_minutes: Some(*grace),
                    ..empty
                },
                Some(Assignment::Template(id)) => {
                    let template = templates
                        .iter()
                        .find(|item| item.id == *id)
                        .ok_or_else(|| invalid("Shift template not found"))?;
                    ShiftDay {
                        mode: ShiftDayMode::Work,
                        start_time: Some(template.start_time),
                        end_time: Some(template.end_time),
                        grace_minutes: Some(template.grace_minutes),
                        shift_template_id: Some(template.id),
                        template_name: Some(template.name.clone()),
                        ..empty
                    }
                }
            };
            if before != after {
                changes.push(BulkShiftDayChange {
                    before,
                    after: after.clone(),
                });
            }
            days.push(after);
        }
        planned.push(PlannedEmployee {
            review: BulkShiftEmployee {
                employee_id,
                changes,
                replaces_existing: baseline
                    .is_some_and(|version| version.effective_from == effective_from),
                next_effective_from: versions
                    .iter()
                    .rev()
                    .find(|version| version.effective_from > effective_from)
                    .map(|version| version.effective_from),
            },
            baseline_saved_at: baseline.map(|version| version.saved_at),
            days,
        });
    }
    // Include the reviewed timing, saved version revision and scope in the fingerprint.
    let bytes = serde_json::to_vec(&(company, effective_from, &default_timing, &planned))
        .map_err(|error| AppError::Internal(error.to_string()))?;
    Ok(BatchPlan {
        token: sha256_hex(&bytes),
        employees: planned,
        default_timing,
    })
}

pub async fn preview_bulk(
    pool: &PgPool,
    company: Uuid,
    batch: &BulkShiftRequest,
) -> AppResult<BulkShiftPreview> {
    validate_batch(pool, company, batch).await?;
    preview_patterns(pool, company, batch.effective_from, &bulk_patterns(batch)).await
}

pub(super) async fn preview_patterns(
    pool: &PgPool,
    company: Uuid,
    effective_from: NaiveDate,
    patterns: &[EmployeePattern],
) -> AppResult<BulkShiftPreview> {
    let default_timing = company_default(pool, company).await?;
    let mut conn = pool.acquire().await?;
    let plan = plan(&mut conn, company, effective_from, patterns, default_timing).await?;
    Ok(BulkShiftPreview {
        token: plan.token,
        company_default: plan.default_timing,
        employees: plan
            .employees
            .into_iter()
            .map(|employee| employee.review)
            .collect(),
    })
}

pub async fn publish_bulk(
    pool: &PgPool,
    company: Uuid,
    request: &PublishBulkShiftRequest,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkShiftPublished> {
    let batch = &request.batch;
    validate_batch(pool, company, batch).await?;
    publish_patterns(
        pool,
        company,
        batch.effective_from,
        &bulk_patterns(batch),
        request.into(),
        actor,
        audit_meta,
    )
    .await
}

pub(super) struct Publication<'a> {
    pub token: &'a str,
    pub replace_ids: &'a [Uuid],
    pub exclude_ids: &'a [Uuid],
}

impl<'a> From<&'a PublishBulkShiftRequest> for Publication<'a> {
    fn from(request: &'a PublishBulkShiftRequest) -> Self {
        Self {
            token: &request.token,
            replace_ids: &request.replace_ids,
            exclude_ids: &request.exclude_ids,
        }
    }
}

pub(super) async fn publish_patterns(
    pool: &PgPool,
    company: Uuid,
    effective_from: NaiveDate,
    patterns: &[EmployeePattern],
    request: Publication<'_>,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkShiftPublished> {
    let default_timing = company_default(pool, company).await?;
    let tz = get_company_timezone(pool, company).await;
    let mut tx = pool.begin().await?;
    let ids: Vec<_> = patterns.iter().map(|(id, _)| *id).collect();
    employees::lock_many_for_update(&mut *tx, &ids, company).await?;
    let plan = plan(&mut tx, company, effective_from, patterns, default_timing).await?;
    if plan.token != request.token {
        return Err(AppError::Conflict(
            "Schedules changed since this preview. Review the batch again.".into(),
        ));
    }
    let conflicts: HashSet<_> = plan
        .employees
        .iter()
        .filter(|employee| employee.review.replaces_existing && !employee.review.changes.is_empty())
        .map(|employee| employee.review.employee_id)
        .collect();
    let decisions: HashSet<_> = request
        .replace_ids
        .iter()
        .chain(request.exclude_ids)
        .copied()
        .collect();
    if decisions != conflicts
        || decisions.len() != request.replace_ids.len() + request.exclude_ids.len()
    {
        return Err(AppError::Conflict(
            "Resolve every schedule conflict before publishing".into(),
        ));
    }

    let (today, _) = clock::date_and_time_in_tz(&mut *tx, &tz).await?;
    if effective_from < today {
        return Err(invalid(
            "A bulk shift change must start within the next year",
        ));
    }
    let mut published = 0;
    for employee in plan.employees {
        let review = employee.review;
        if review.changes.is_empty() || request.exclude_ids.contains(&review.employee_id) {
            continue;
        }
        employee_work_schedules::delete_version(
            &mut *tx,
            company,
            review.employee_id,
            effective_from,
        )
        .await?;
        if effective_from == today
            && matches!(
                employee.days[today.weekday().num_days_from_sunday() as usize].mode,
                ShiftDayMode::Open | ShiftDayMode::Off
            )
        {
            attendance_records::delete_auto_absent_today(&mut *tx, review.employee_id, &tz).await?;
        }
        for day in employee.days {
            let row = NewScheduleRow {
                day_of_week: day.day_of_week,
                is_active: day.mode != ShiftDayMode::Default,
                is_day_off: day.mode == ShiftDayMode::Off,
                is_open: day.mode == ShiftDayMode::Open,
                start_time: day.start_time.unwrap_or_default(),
                end_time: day.end_time.unwrap_or_default(),
                grace_minutes: day.grace_minutes.unwrap_or_default(),
                shift_template_id: day.shift_template_id,
            };
            employee_work_schedules::insert_row(
                &mut *tx,
                company,
                review.employee_id,
                effective_from,
                Some(actor),
                &row,
            )
            .await?;
        }
        audit_service::log_action_with_metadata(
            &mut *tx, Some(company), Some(actor),
            if review.replaces_existing { "update" } else { "create" },
            "employee_shift_schedule", Some(review.employee_id), None,
            Some(serde_json::json!({ "effective_from": effective_from, "review_token": request.token, "changes": review.changes })),
            Some("Published as part of a bulk shift batch"), audit_meta,
        ).await?;
        published += 1;
    }
    tx.commit().await?;
    Ok(BulkShiftPublished { published })
}
