use std::collections::{HashMap, HashSet};

use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::models::merit::{
    BulkRecordMeritEntriesRequest, BulkRecordMeritEntriesResponse, CreateMeritItemRequest,
    MeritEntryView, MeritItem, MeritItemRemoval, MeritLateSuggestion, MeritMonth, MeritScore,
    MeritTemplateUpsert, RecordMeritEntryRequest, UpdateMeritItemRequest,
};
use crate::repositories::{merit_entries, merit_items};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::merit_catalog::HOTEL_SHEET;
use crate::services::{
    attendance_service, csv_helpers, shift_rules::DayPlan, shift_schedule_service,
};

const ITEM_ENTITY: &str = "merit_item";
const ENTRY_ENTITY: &str = "merit_entry";
pub const BASE_SCORE: i64 = 100;

pub fn band_for_score(score: i64) -> &'static str {
    if score >= 95 {
        "excellent"
    } else if score >= 85 {
        "very_good"
    } else if score >= 75 {
        "good"
    } else if score >= 60 {
        "satisfactory"
    } else {
        "needs_improvement"
    }
}

pub fn month_bounds(month: &str) -> AppResult<(Date, Date)> {
    if month.len() != 7 || month.as_bytes().get(4) != Some(&b'-') {
        return Err(AppError::Validation("Month must be YYYY-MM".into()));
    }
    let year: i32 = month[..4]
        .parse()
        .map_err(|_| AppError::Validation("Month must be YYYY-MM".into()))?;
    let mon: u32 = month[5..]
        .parse()
        .map_err(|_| AppError::Validation("Month must be YYYY-MM".into()))?;
    let start = crate::core::datetime::ymd(year, mon, 1)
        .ok_or_else(|| AppError::Validation("Month must be YYYY-MM".into()))?;
    let end = if mon == 12 {
        crate::core::datetime::ymd(year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(year, mon + 1, 1)
    }
    .ok_or_else(|| AppError::Validation("Month is out of range".into()))?;
    Ok((start, end))
}

pub fn current_month() -> String {
    let today = OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}", today.year(), u8::from(today.month()))
}

pub async fn current_month_for_company(pool: &PgPool, company_id: Uuid) -> String {
    let tz_name = attendance_service::get_company_timezone(pool, company_id).await;
    let parsed_tz = timezone::parse(&tz_name).unwrap_or_else(timezone::default_zone);
    let today = timezone::local_date(OffsetDateTime::now_utc(), &parsed_tz);
    format!("{:04}-{:02}", today.year(), u8::from(today.month()))
}

pub async fn list_items(
    pool: &PgPool,
    company_id: Uuid,
    department: Option<&str>,
    active_only: bool,
) -> AppResult<Vec<MeritItem>> {
    merit_items::list(pool, company_id, blank_as_none(department), active_only).await
}

pub async fn create_item(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateMeritItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItem> {
    let fields = clean_item(
        &req.department,
        &req.polarity,
        &req.name,
        &req.score_mode,
        req.points,
        req.guidance.as_deref(),
    )?;
    let sort_order = merit_items::next_sort_order(pool, company_id, &fields.department).await?;
    let item = merit_items::insert(
        pool,
        company_id,
        &fields.department,
        &fields.polarity,
        &fields.name,
        &fields.score_mode,
        fields.points,
        fields.guidance.as_deref(),
        sort_order,
    )
    .await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        ITEM_ENTITY,
        Some(item.id),
        None,
        Some(serde_json::to_value(&item).unwrap_or_default()),
        Some("Merit item created"),
        audit_meta,
    )
    .await;
    Ok(item)
}

pub async fn update_item(
    pool: &PgPool,
    company_id: Uuid,
    item_id: Uuid,
    req: UpdateMeritItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItem> {
    let existing = merit_items::get(pool, company_id, item_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let fields = clean_item(
        &req.department,
        &req.polarity,
        &req.name,
        &req.score_mode,
        req.points,
        req.guidance.as_deref(),
    )?;
    let item = merit_items::update(
        pool,
        company_id,
        item_id,
        &fields.department,
        &fields.polarity,
        &fields.name,
        &fields.score_mode,
        fields.points,
        fields.guidance.as_deref(),
        req.is_active,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update",
        ITEM_ENTITY,
        Some(item.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&item).unwrap_or_default()),
        Some("Merit item updated"),
        audit_meta,
    )
    .await;
    Ok(item)
}

pub async fn remove_item(
    pool: &PgPool,
    company_id: Uuid,
    item_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItemRemoval> {
    let existing = merit_items::get(pool, company_id, item_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    if merit_entries::item_has_entries(pool, company_id, item_id).await? {
        let item = merit_items::set_active(pool, company_id, item_id, false)
            .await?
            .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(actor_id),
            "update",
            ITEM_ENTITY,
            Some(item.id),
            Some(serde_json::to_value(&existing).unwrap_or_default()),
            Some(serde_json::to_value(&item).unwrap_or_default()),
            Some("Merit item deactivated"),
            audit_meta,
        )
        .await;
        return Ok(MeritItemRemoval {
            deleted: false,
            deactivated: true,
        });
    }
    let rows = merit_items::delete(pool, company_id, item_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Merit item not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        ITEM_ENTITY,
        Some(item_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some("Merit item deleted"),
        audit_meta,
    )
    .await;
    Ok(MeritItemRemoval {
        deleted: true,
        deactivated: false,
    })
}

pub async fn apply_hotel_sheet(
    pool: &PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<usize> {
    let mut tx = pool.begin().await?;
    for (index, item) in HOTEL_SHEET.iter().enumerate() {
        merit_items::upsert_template(
            &mut *tx,
            company_id,
            MeritTemplateUpsert {
                template_key: item.key,
                department: item.department,
                polarity: item.polarity,
                name: item.name,
                score_mode: item.score_mode,
                points: item.points,
                guidance: item.guidance,
                sort_order: index as i32,
            },
        )
        .await?;
    }
    tx.commit().await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "apply_template",
        ITEM_ENTITY,
        None,
        None,
        Some(serde_json::json!({ "items": HOTEL_SHEET.len() })),
        Some("Hotel merit sheet applied"),
        audit_meta,
    )
    .await;
    Ok(HOTEL_SHEET.len())
}

pub async fn list_entries(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    employee_id: Option<Uuid>,
    hide_privileged: bool,
) -> AppResult<Vec<MeritEntryView>> {
    let (start, end) = month_bounds(month)?;
    merit_entries::list_for_month(pool, company_id, start, end, employee_id, hide_privileged).await
}

pub async fn record_entry(
    pool: &PgPool,
    company_id: Uuid,
    req: RecordMeritEntryRequest,
    actor_id: Uuid,
    hide_privileged: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritEntryView> {
    let item = merit_items::get(pool, company_id, req.item_id)
        .await?
        .filter(|item| item.is_active)
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let quantity = quantity_for(&item.score_mode, req.quantity)?;
    let points_applied = item
        .points
        .checked_mul(quantity)
        .ok_or_else(|| AppError::Validation("That quantity makes the score too large".into()))?;
    let note = clean_note(req.note.as_deref())?;
    if let Some(actor) = crate::repositories::users::get_by_id(pool, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            pool,
            actor_id,
            req.employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot record a merit entry on your own employee record".into(),
        ));
    }
    let inserted = merit_entries::insert(
        pool,
        company_id,
        req.employee_id,
        req.item_id,
        req.occurred_on,
        quantity,
        points_applied,
        note.as_deref(),
        actor_id,
        hide_privileged,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let view = merit_entries::get_view(pool, company_id, inserted.id, hide_privileged)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit entry not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        ENTRY_ENTITY,
        Some(view.id),
        None,
        Some(serde_json::to_value(&view).unwrap_or_default()),
        Some("Merit entry recorded"),
        audit_meta,
    )
    .await;
    Ok(view)
}

pub async fn bulk_record_entries(
    pool: &PgPool,
    company_id: Uuid,
    req: BulkRecordMeritEntriesRequest,
    actor_id: Uuid,
    hide_privileged: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkRecordMeritEntriesResponse> {
    if req.entries.is_empty() {
        return Err(AppError::Validation(
            "Provide at least one merit entry to record".into(),
        ));
    }
    if req.entries.len() > 200 {
        return Err(AppError::Validation(
            "Bulk merit recording is limited to 200 entries per request".into(),
        ));
    }

    let items: HashMap<Uuid, MeritItem> = merit_items::list(pool, company_id, None, true)
        .await?
        .into_iter()
        .map(|i| (i.id, i))
        .collect();

    let is_super_admin = crate::repositories::users::get_by_id(pool, actor_id)
        .await?
        .is_some_and(|u| u.roles.iter().any(|r| r == "super_admin"));

    struct PreparedEntry {
        employee_id: Uuid,
        item_id: Uuid,
        occurred_on: Date,
        quantity: i32,
        points_applied: i32,
        note: Option<String>,
        is_per_minute: bool,
    }

    let mut unique_emps = HashSet::with_capacity(req.entries.len());
    let mut prepared = Vec::with_capacity(req.entries.len());
    let mut min_date: Option<Date> = None;
    let mut max_date: Option<Date> = None;
    let mut has_per_minute = false;

    for entry in &req.entries {
        let item = items
            .get(&entry.item_id)
            .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
        let quantity = quantity_for(&item.score_mode, entry.quantity)?;
        let points_applied = item.points.checked_mul(quantity).ok_or_else(|| {
            AppError::Validation("That quantity makes the score too large".into())
        })?;
        let note = clean_note(entry.note.as_deref())?;
        unique_emps.insert(entry.employee_id);
        let is_per_minute = item.score_mode == "per_minute";
        if is_per_minute {
            has_per_minute = true;
            min_date = Some(min_date.map_or(entry.occurred_on, |m| m.min(entry.occurred_on)));
            max_date = Some(max_date.map_or(entry.occurred_on, |m| m.max(entry.occurred_on)));
        }
        prepared.push(PreparedEntry {
            employee_id: entry.employee_id,
            item_id: entry.item_id,
            occurred_on: entry.occurred_on,
            quantity,
            points_applied,
            note,
            is_per_minute,
        });
    }

    if !is_super_admin {
        for emp_id in unique_emps {
            if crate::repositories::users::is_employee_owned_by_user(
                pool, actor_id, emp_id, company_id,
            )
            .await?
            {
                return Err(AppError::Forbidden(
                    "You cannot record a merit entry on your own employee record".into(),
                ));
            }
        }
    }

    let mut recorded_per_minute: HashSet<(Uuid, Date)> =
        if has_per_minute && let (Some(min_d), Some(max_d)) = (min_date, max_date) {
            let end_excl = max_d.next_day().unwrap_or(max_d);
            merit_entries::recorded_per_minute_keys(pool, company_id, min_d, end_excl)
                .await?
                .into_iter()
                .collect()
        } else {
            HashSet::new()
        };

    let mut tx = pool.begin().await?;
    let mut created = Vec::new();
    let mut skipped_duplicates = 0usize;

    for item in prepared {
        if item.is_per_minute && !recorded_per_minute.insert((item.employee_id, item.occurred_on)) {
            skipped_duplicates += 1;
            continue;
        }
        let inserted = merit_entries::insert(
            &mut *tx,
            company_id,
            item.employee_id,
            item.item_id,
            item.occurred_on,
            item.quantity,
            item.points_applied,
            item.note.as_deref(),
            actor_id,
            hide_privileged,
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
        let view = merit_entries::get_view(&mut *tx, company_id, inserted.id, hide_privileged)
            .await?
            .ok_or_else(|| AppError::NotFound("Merit entry not found".into()))?;
        created.push(view);
    }

    tx.commit().await?;

    if !created.is_empty() {
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(actor_id),
            "bulk_create",
            ENTRY_ENTITY,
            None,
            None,
            Some(serde_json::json!({
                "created_count": created.len(),
                "skipped_duplicates": skipped_duplicates,
            })),
            Some(&format!(
                "Bulk recorded {} merit entry/entries",
                created.len()
            )),
            audit_meta,
        )
        .await;
    }

    Ok(BulkRecordMeritEntriesResponse {
        created,
        skipped_duplicates,
    })
}

pub async fn delete_entry(
    pool: &PgPool,
    company_id: Uuid,
    entry_id: Uuid,
    actor_id: Uuid,
    hide_privileged: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = merit_entries::get_view(pool, company_id, entry_id, hide_privileged)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit entry not found".into()))?;
    if let Some(actor) = crate::repositories::users::get_by_id(pool, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            pool,
            actor_id,
            existing.employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot delete a merit entry on your own employee record".into(),
        ));
    }
    let rows = merit_entries::delete(pool, company_id, entry_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Merit entry not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        ENTRY_ENTITY,
        Some(entry_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some("Merit entry deleted"),
        audit_meta,
    )
    .await;
    Ok(())
}

pub async fn month_summary(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    department: Option<&str>,
    hide_privileged: bool,
) -> AppResult<MeritMonth> {
    let (start, end) = month_bounds(month)?;
    let totals = merit_entries::month_totals(
        pool,
        company_id,
        start,
        end,
        blank_as_none(department),
        hide_privileged,
    )
    .await?;
    let rows = totals
        .into_iter()
        .map(|row| {
            let score = BASE_SCORE + row.merit_points + row.demerit_points;
            MeritScore {
                employee_id: row.employee_id,
                employee_number: row.employee_number,
                full_name: row.full_name,
                department: row.department,
                merit_points: row.merit_points,
                demerit_points: row.demerit_points,
                score,
                band: band_for_score(score).to_string(),
            }
        })
        .collect();
    Ok(MeritMonth {
        month: month.to_string(),
        base_score: BASE_SCORE,
        rows,
    })
}

struct CleanItem {
    department: String,
    polarity: String,
    name: String,
    score_mode: String,
    points: i32,
    guidance: Option<String>,
}

fn clean_item(
    department: &str,
    polarity: &str,
    name: &str,
    score_mode: &str,
    points: i32,
    guidance: Option<&str>,
) -> AppResult<CleanItem> {
    let department = department.trim();
    let name = name.trim();
    if department.is_empty() || department.len() > 100 {
        return Err(AppError::Validation(
            "Department must be 1–100 characters".into(),
        ));
    }
    if name.is_empty() || name.len() > 400 {
        return Err(AppError::Validation(
            "Item name must be 1–400 characters".into(),
        ));
    }
    let polarity = polarity.trim();
    let score_mode = score_mode.trim();
    let points_ok = matches!(
        (polarity, score_mode, points),
        ("merit", "fixed", 1..=50)
            | ("demerit", "fixed", -50..=-1)
            | ("demerit", "per_minute", -60..=-1)
    );
    if !points_ok {
        return Err(AppError::Validation(
            "Points do not match the item type. Merits are +1 to +50. Demerits are -1 to -50, or -1 to -60 per minute.".into(),
        ));
    }
    Ok(CleanItem {
        department: department.to_string(),
        polarity: polarity.to_string(),
        name: name.to_string(),
        score_mode: score_mode.to_string(),
        points,
        guidance: clean_guidance(guidance)?,
    })
}

fn clean_guidance(guidance: Option<&str>) -> AppResult<Option<String>> {
    let Some(guidance) = guidance else {
        return Ok(None);
    };
    let guidance = guidance.trim();
    if guidance.is_empty() {
        return Ok(None);
    }
    if guidance.len() > 300 {
        return Err(AppError::Validation(
            "Item note must be 300 characters or fewer".into(),
        ));
    }
    Ok(Some(guidance.to_string()))
}

fn clean_note(note: Option<&str>) -> AppResult<Option<String>> {
    let Some(note) = note else {
        return Ok(None);
    };
    let note = note.trim();
    if note.is_empty() {
        return Ok(None);
    }
    if note.len() > 500 {
        return Err(AppError::Validation(
            "Note must be 500 characters or fewer".into(),
        ));
    }
    Ok(Some(note.to_string()))
}

fn quantity_for(score_mode: &str, requested: Option<i32>) -> AppResult<i32> {
    let quantity = requested.unwrap_or(1);
    let max = if score_mode == "per_minute" { 1440 } else { 99 };
    if (1..=max).contains(&quantity) {
        Ok(quantity)
    } else {
        Err(AppError::Validation(format!(
            "Quantity must be between 1 and {max}"
        )))
    }
}

fn blank_as_none(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub async fn export_month_csv(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    department: Option<&str>,
    hide_privileged: bool,
) -> AppResult<Vec<u8>> {
    let summary = month_summary(pool, company_id, month, department, hide_privileged).await?;
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Month",
        "Employee No",
        "Employee Name",
        "Department",
        "Base Score",
        "Merit Points",
        "Demerit Points",
        "Final Score",
        "Band",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    for row in &summary.rows {
        wtr.write_record([
            summary.month.as_str(),
            csv_helpers::neutralize_formula(&row.employee_number).as_str(),
            csv_helpers::neutralize_formula(&row.full_name).as_str(),
            csv_helpers::neutralize_formula(row.department.as_deref().unwrap_or("")).as_str(),
            &summary.base_score.to_string(),
            &row.merit_points.to_string(),
            &row.demerit_points.to_string(),
            &row.score.to_string(),
            csv_helpers::neutralize_formula(&row.band).as_str(),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))
}

fn compute_late_minutes(local_date: Date, local_time: time::Time, plans: &[DayPlan]) -> i32 {
    let check_in_dt = local_date.with_time(local_time);
    let calc_over =
        |shift_date: Date, timing: crate::services::shift_rules::ShiftTiming| -> Option<i32> {
            let start_dt = shift_date.with_time(timing.start);
            let late_after = start_dt + Duration::minutes(i64::from(timing.grace_minutes.max(0)));
            let end_dt = start_dt + Duration::minutes(timing.length_minutes());
            if check_in_dt > late_after && check_in_dt <= end_dt {
                let mins = (check_in_dt - start_dt).whole_minutes().clamp(1, 1440);
                Some(mins as i32)
            } else {
                None
            }
        };

    if let DayPlan::Work(yesterday_timing) = plans[0]
        && yesterday_timing.is_overnight()
        && let Some(prev_date) = local_date.previous_day()
        && let Some(mins) = calc_over(prev_date, yesterday_timing)
    {
        return mins;
    }
    if let DayPlan::Work(today_timing) = plans[1]
        && let Some(mins) = calc_over(local_date, today_timing)
    {
        return mins;
    }
    1
}

pub async fn late_suggestions(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    hide_privileged: bool,
) -> AppResult<Vec<MeritLateSuggestion>> {
    let (start, end) = month_bounds(month)?;
    let tz_name = attendance_service::get_company_timezone(pool, company_id).await;
    let parsed_tz = timezone::parse(&tz_name).unwrap_or_else(timezone::default_zone);
    let start_utc = timezone::local_midnight_utc(start, &parsed_tz);
    let end_utc = timezone::local_midnight_utc(end, &parsed_tz);

    let (records, recorded, items) = tokio::try_join!(
        merit_entries::late_attendance_in_bounds(
            pool,
            company_id,
            start_utc,
            end_utc,
            hide_privileged
        ),
        merit_entries::recorded_per_minute_keys(pool, company_id, start, end),
        merit_items::list(pool, company_id, None, true),
    )?;

    let recorded_set: HashSet<(Uuid, Date)> = recorded.into_iter().collect();
    let per_minute_items: Vec<&MeritItem> = items
        .iter()
        .filter(|i| i.score_mode == "per_minute" && i.polarity == "demerit")
        .collect();

    let mut local_rows = Vec::with_capacity(records.len());
    let mut schedule_pairs: Vec<(Uuid, Date)> = Vec::with_capacity(records.len() * 3);
    for row in records {
        let (local_date, local_time) = timezone::local_naive_date_time(row.check_in_at, &parsed_tz);
        if local_date < start || local_date >= end {
            continue;
        }
        schedule_pairs.push((
            row.employee_id,
            local_date.previous_day().unwrap_or(local_date),
        ));
        schedule_pairs.push((row.employee_id, local_date));
        schedule_pairs.push((row.employee_id, local_date.next_day().unwrap_or(local_date)));
        local_rows.push((row, local_date, local_time));
    }

    let plan_map =
        shift_schedule_service::resolve_day_plans_batch(pool, company_id, &schedule_pairs).await?;

    let mut suggestions = Vec::with_capacity(local_rows.len());
    for (row, local_date, local_time) in local_rows {
        let plans = [
            plan_map
                .get(&(
                    row.employee_id,
                    local_date.previous_day().unwrap_or(local_date),
                ))
                .copied()
                .unwrap_or(DayPlan::Unscheduled),
            plan_map
                .get(&(row.employee_id, local_date))
                .copied()
                .unwrap_or(DayPlan::Unscheduled),
            plan_map
                .get(&(row.employee_id, local_date.next_day().unwrap_or(local_date)))
                .copied()
                .unwrap_or(DayPlan::Unscheduled),
        ];
        let late_minutes = compute_late_minutes(local_date, local_time, &plans);
        let matched_item = row
            .department
            .as_deref()
            .and_then(|dept| {
                per_minute_items
                    .iter()
                    .copied()
                    .find(|i| i.department.eq_ignore_ascii_case(dept))
            })
            .or_else(|| per_minute_items.first().copied());

        let suggested_item_id = matched_item.map(|i| i.id);
        let suggested_points = matched_item.map(|i| i.points * late_minutes);
        let already_recorded = recorded_set.contains(&(row.employee_id, local_date));

        suggestions.push(MeritLateSuggestion {
            employee_id: row.employee_id,
            employee_number: row.employee_number,
            full_name: row.full_name,
            department: row.department,
            occurred_on: local_date,
            check_in_at: row.check_in_at,
            late_minutes,
            already_recorded,
            suggested_item_id,
            suggested_points,
        });
    }

    suggestions.sort_by(|a, b| {
        a.already_recorded
            .cmp(&b.already_recorded)
            .then_with(|| b.occurred_on.cmp(&a.occurred_on))
            .then_with(|| a.full_name.cmp(&b.full_name))
    });

    Ok(suggestions)
}

#[cfg(test)]
mod tests {
    use super::{band_for_score, current_month, month_bounds};

    #[test]
    fn current_month_formats_as_yyyy_mm() {
        let month = current_month();
        assert_eq!(month.len(), 7, "expected YYYY-MM, got {month}");
        assert!(
            month_bounds(&month).is_ok(),
            "month_bounds failed for {month}"
        );
    }

    #[test]
    fn bands_follow_the_printed_scale_and_stay_open_at_both_ends() {
        assert_eq!(band_for_score(120), "excellent");
        assert_eq!(band_for_score(100), "excellent");
        assert_eq!(band_for_score(95), "excellent");
        assert_eq!(band_for_score(94), "very_good");
        assert_eq!(band_for_score(85), "very_good");
        assert_eq!(band_for_score(84), "good");
        assert_eq!(band_for_score(75), "good");
        assert_eq!(band_for_score(74), "satisfactory");
        assert_eq!(band_for_score(60), "satisfactory");
        assert_eq!(band_for_score(59), "needs_improvement");
        assert_eq!(band_for_score(0), "needs_improvement");
        assert_eq!(band_for_score(-4), "needs_improvement");
    }
}
