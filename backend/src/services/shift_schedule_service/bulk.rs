use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::crypto::sha256_hex;
use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    BulkShiftDayChange, BulkShiftEmployee, BulkShiftPreview, BulkShiftPublished, BulkShiftRequest,
    CompanyDefaultTiming, EmployeeScheduleRow, EmployeeShiftOverviewRow, PublishBulkShiftRequest,
    RosterScope, ShiftDay, ShiftDayMode, ShiftTemplate,
};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::reads::shifts as shift_reads;
use crate::repositories::{clock, employees, shift_templates};
use crate::services::attendance_service::get_company_timezone;
use crate::services::audit_service::AuditRequestMeta;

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
        start: time::Time,
        end: time::Time,
        grace: i32,
    },
}

#[derive(Serialize)]
struct PlannedEmployee {
    review: BulkShiftEmployee,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    baseline_saved_at: Option<OffsetDateTime>,
    days: Vec<ShiftDay>,
}

pub(super) struct BatchPlan {
    pub(super) token: String,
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

pub(super) async fn validate_date(pool: &PgPool, company: Uuid, date: Date) -> AppResult<()> {
    let today = company_today(pool, company).await?;
    if !(0..=MAX_FUTURE_DAYS).contains(&(date - today).whole_days()) {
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

fn dated_baseline(row: &EmployeeShiftOverviewRow, index: usize) -> ShiftDay {
    let mode = if row.off_once || row.row_is_day_off == Some(true) {
        ShiftDayMode::Off
    } else if row.row_is_open == Some(true) {
        ShiftDayMode::Open
    } else if row.row_is_active == Some(true) {
        ShiftDayMode::Work
    } else {
        ShiftDayMode::Default
    };
    let work = mode == ShiftDayMode::Work;
    let named = work || mode == ShiftDayMode::Open;
    ShiftDay {
        day_of_week: index as i16,
        mode,
        start_time: row.row_start_time.filter(|_| work),
        end_time: row.row_end_time.filter(|_| work),
        grace_minutes: row.row_grace_minutes.filter(|_| work),
        shift_template_id: row.row_template_id.filter(|_| named),
        template_name: row.row_template_name.clone().filter(|_| named),
    }
}

fn roster_date(start: Date, sunday_index: usize) -> Date {
    let offset = (sunday_index + 6) % 7;
    start
        + time::Duration::days(offset as i64 - i64::from(start.weekday().number_days_from_monday()))
}

pub(super) async fn plan(
    conn: &mut PgConnection,
    company: Uuid,
    effective_from: Date,
    patterns: &[EmployeePattern],
    scope: RosterScope,
    templates: &[ShiftTemplate],
) -> AppResult<BatchPlan> {
    let active: HashSet<_> =
        shift_reads::overview_for_date(&mut *conn, company, effective_from, true)
            .await?
            .into_iter()
            .map(|row| row.employee_id)
            .collect();
    let default_timing = company_default(&mut *conn, company).await?;
    let mut dated = HashMap::new();
    if scope == RosterScope::WeekOnly {
        for index in 0..7 {
            let date = roster_date(effective_from, index);
            if date >= effective_from && patterns.iter().any(|(_, days)| days[index].is_some()) {
                for row in shift_reads::overview_for_date(&mut *conn, company, date, true).await? {
                    dated.insert(
                        (row.employee_id, index),
                        (
                            dated_baseline(&row, index),
                            row.has_date_override || row.off_once,
                        ),
                    );
                }
            }
        }
    }
    let mut schedules_by_emp: HashMap<Uuid, Vec<EmployeeScheduleRow>> = HashMap::new();
    if scope == RosterScope::RepeatWeekly {
        let emp_ids: Vec<Uuid> = patterns.iter().map(|(id, _)| *id).collect();
        for (emp_id, row) in
            employee_work_schedules::list_for_employees(&mut *conn, company, &emp_ids).await?
        {
            schedules_by_emp.entry(emp_id).or_default().push(row);
        }
    }
    let mut planned = Vec::with_capacity(patterns.len());

    for (employee_id, pattern) in patterns {
        let employee_id = *employee_id;
        if !active.contains(&employee_id) {
            return Err(AppError::NotFound(
                "An employee is unavailable for scheduling".into(),
            ));
        }
        let rows = schedules_by_emp
            .get(&employee_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let versions = group_versions(rows);
        let baseline = versions
            .iter()
            .find(|version| version.effective_from <= effective_from);
        let mut replaces_date = false;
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
            if scope == RosterScope::WeekOnly
                && assignment.is_some()
                && roster_date(effective_from, index) < effective_from
            {
                return Err(invalid("This assignment is before the start of the roster"));
            }
            let dated_day = dated.get(&(employee_id, index));
            if scope == RosterScope::WeekOnly && assignment.is_some() && dated_day.is_none() {
                return Err(invalid("An employee is unavailable on this roster date"));
            }
            let before = match dated_day {
                Some((day, _)) => day.clone(),
                None => {
                    baseline.map_or_else(|| empty.clone(), |version| version.days[index].clone())
                }
            };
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
                        mode: if template.is_open {
                            ShiftDayMode::Open
                        } else {
                            ShiftDayMode::Work
                        },
                        start_time: (!template.is_open).then_some(template.start_time),
                        end_time: (!template.is_open).then_some(template.end_time),
                        grace_minutes: (!template.is_open).then_some(template.grace_minutes),
                        shift_template_id: Some(template.id),
                        template_name: Some(template.name.clone()),
                        ..empty
                    }
                }
            };
            if before != after {
                replaces_date |= dated_day.is_some_and(|(_, explicit)| *explicit);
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
                replaces_existing: replaces_date
                    || baseline.is_some_and(|version| version.effective_from == effective_from),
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
    let bytes = serde_json::to_vec(&(company, effective_from, scope, &default_timing, &planned))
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
    effective_from: Date,
    patterns: &[EmployeePattern],
) -> AppResult<BulkShiftPreview> {
    let mut conn = pool.acquire().await?;
    let templates = shift_templates::list(&mut *conn, company).await?;
    Ok(plan(
        &mut conn,
        company,
        effective_from,
        patterns,
        RosterScope::RepeatWeekly,
        &templates,
    )
    .await?
    .into_preview())
}

impl BatchPlan {
    pub(super) fn into_preview(self) -> BulkShiftPreview {
        let plan = self;
        BulkShiftPreview {
            token: plan.token,
            company_default: plan.default_timing,
            employees: plan
                .employees
                .into_iter()
                .map(|employee| employee.review)
                .collect(),
        }
    }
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
    effective_from: Date,
    patterns: &[EmployeePattern],
    request: Publication<'_>,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkShiftPublished> {
    let tz = get_company_timezone(pool, company).await;
    let mut tx = pool.begin().await?;
    let ids: Vec<_> = patterns.iter().map(|(id, _)| *id).collect();
    employees::lock_many_for_update(&mut *tx, &ids, company).await?;
    let templates = shift_templates::list(&mut *tx, company).await?;
    let scope = RosterScope::RepeatWeekly;
    let plan = plan(
        &mut tx,
        company,
        effective_from,
        patterns,
        scope,
        &templates,
    )
    .await?;
    let (result, notified_ids) = apply_plan(
        &mut tx,
        company,
        effective_from,
        scope,
        plan,
        request,
        actor,
        audit_meta,
        &tz,
    )
    .await?;
    tx.commit().await?;
    if !notified_ids.is_empty() {
        let _ = crate::services::notification_service::notify_shift_published(
            pool,
            company,
            &notified_ids,
            &format!("Your shift schedule effective {effective_from} has been updated."),
        )
        .await;
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn apply_plan(
    tx: &mut PgConnection,
    company: Uuid,
    effective_from: Date,
    scope: RosterScope,
    plan: BatchPlan,
    request: Publication<'_>,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
    tz: &str,
) -> AppResult<(BulkShiftPublished, Vec<Uuid>)> {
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

    let (today, _) = clock::date_and_time_in_tz(&mut *tx, tz).await?;
    if effective_from < today {
        return Err(invalid(
            "A bulk shift change must start within the next year",
        ));
    }
    let mut repeat_emp_ids = Vec::new();
    let mut repeat_rows = Vec::new();
    let mut dated_rows = Vec::new();
    let mut notified_ids = Vec::new();

    let mut audit_company_ids = Vec::new();
    let mut audit_user_ids = Vec::new();
    let mut audit_actions = Vec::new();
    let mut audit_entity_types = Vec::new();
    let mut audit_entity_ids = Vec::new();
    let mut audit_old_values = Vec::new();
    let mut audit_new_values = Vec::new();
    let mut audit_descriptions = Vec::new();
    let mut audit_ips = Vec::new();
    let mut audit_uas = Vec::new();

    let req_ip = audit_meta.and_then(|m| m.ip_address.clone());
    let req_ua = audit_meta.and_then(|m| m.user_agent.clone());

    for employee in plan.employees {
        let review = employee.review;
        if review.changes.is_empty() || request.exclude_ids.contains(&review.employee_id) {
            continue;
        }
        if scope == RosterScope::RepeatWeekly {
            repeat_emp_ids.push(review.employee_id);
        }
        for day in employee.days {
            let row = NewScheduleRow {
                day_of_week: day.day_of_week,
                is_active: day.mode != ShiftDayMode::Default,
                is_day_off: day.mode == ShiftDayMode::Off,
                is_open: day.mode == ShiftDayMode::Open,
                start_time: day.start_time.unwrap_or(time::Time::MIDNIGHT),
                end_time: day.end_time.unwrap_or(time::Time::MIDNIGHT),
                grace_minutes: day.grace_minutes.unwrap_or_default(),
                shift_template_id: day.shift_template_id,
            };
            if scope == RosterScope::WeekOnly {
                if review
                    .changes
                    .iter()
                    .any(|change| change.after.day_of_week == day.day_of_week)
                {
                    let date = roster_date(effective_from, day.day_of_week as usize);
                    dated_rows.push((review.employee_id, date, row));
                }
            } else {
                repeat_rows.push((review.employee_id, row));
            }
        }

        audit_company_ids.push(Some(company));
        audit_user_ids.push(Some(actor));
        audit_actions.push(if review.replaces_existing {
            "update".to_owned()
        } else {
            "create".to_owned()
        });
        audit_entity_types.push("employee_shift_schedule".to_owned());
        audit_entity_ids.push(Some(review.employee_id));
        audit_old_values.push(None);
        audit_new_values.push(Some(serde_json::json!({
            "effective_from": effective_from,
            "scope": scope,
            "review_token": request.token,
            "changes": review.changes,
        })));
        audit_descriptions.push(Some("Published as part of a bulk shift batch".to_owned()));
        audit_ips.push(req_ip.clone());
        audit_uas.push(req_ua.clone());

        notified_ids.push(review.employee_id);
    }

    let published = notified_ids.len();
    if scope == RosterScope::RepeatWeekly {
        employee_work_schedules::delete_versions_many(
            &mut *tx,
            company,
            &repeat_emp_ids,
            effective_from,
        )
        .await?;
        employee_work_schedules::insert_rows_batch(
            &mut *tx,
            company,
            effective_from,
            Some(actor),
            &repeat_rows,
        )
        .await?;
    } else {
        employee_work_schedules::upsert_dates_batch(&mut *tx, company, actor, &dated_rows).await?;
    }

    if effective_from == today && !notified_ids.is_empty() {
        super::clear_absences_for_rest_days(&mut *tx, &notified_ids, today, tz).await?;
    }

    crate::repositories::audit_logs::insert_batch(
        &mut *tx,
        &audit_company_ids,
        &audit_user_ids,
        &audit_actions,
        &audit_entity_types,
        &audit_entity_ids,
        &audit_old_values,
        &audit_new_values,
        &audit_descriptions,
        &audit_ips,
        &audit_uas,
    )
    .await?;

    Ok((BulkShiftPublished { published }, notified_ids))
}
