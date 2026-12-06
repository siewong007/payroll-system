use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::http_client;
use crate::models::calendar::{Holiday, MonthCalendar, WorkingDayConfig};
use crate::repositories::{holidays as holiday_repo, working_day_config as working_day_repo};
use crate::services::audit_service::{self, AuditRequestMeta};

/// Get all holidays for a company in a given year
pub async fn get_holidays(pool: &PgPool, company_id: Uuid, year: i32) -> AppResult<Vec<Holiday>> {
    holiday_repo::list_for_year(pool, company_id, year).await
}

/// Get a single holiday
pub async fn get_holiday(pool: &PgPool, company_id: Uuid, id: Uuid) -> AppResult<Holiday> {
    holiday_repo::get_by_id(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Holiday not found".into()))
}

/// Create a holiday
#[allow(clippy::too_many_arguments)]
pub async fn create_holiday(
    pool: &PgPool,
    company_id: Uuid,
    name: &str,
    date: Date,
    holiday_type: &str,
    description: Option<&str>,
    is_recurring: bool,
    state: Option<&str>,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Holiday> {
    let holiday = holiday_repo::insert(
        pool,
        company_id,
        name,
        date,
        holiday_type,
        description,
        is_recurring,
        state,
        created_by,
    )
    .await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "create_holiday",
        "holiday",
        Some(holiday.id),
        None,
        Some(serde_json::to_value(&holiday).unwrap_or_default()),
        Some(&format!(
            "Created holiday '{}' on {}",
            holiday.name, holiday.date
        )),
        audit_meta,
    )
    .await;
    Ok(holiday)
}

/// Update a holiday (all occurrences or a single year's recurring exception).
#[allow(clippy::too_many_arguments)]
pub async fn update_holiday(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    name: Option<&str>,
    date: Option<Date>,
    holiday_type: Option<&str>,
    description: Option<&str>,
    is_recurring: Option<bool>,
    state: Option<&str>,
    scope: Option<&str>,
    occurrence_year: Option<i32>,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Holiday> {
    let existing = holiday_repo::get_by_id(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Holiday not found".into()))?;
    let eff_scope = scope.unwrap_or("all").trim().to_ascii_lowercase();
    if eff_scope == "this_year" {
        if !existing.is_recurring {
            return Err(AppError::BadRequest(
                "Single-year exception scope is only supported for recurring holidays.".into(),
            ));
        }
        let year = occurrence_year
            .or_else(|| date.map(|d| d.year()))
            .unwrap_or_else(|| existing.date.year());
        if !(1900..=2100).contains(&year) {
            return Err(AppError::BadRequest(
                "occurrence_year must be between 1900 and 2100".into(),
            ));
        }
        let default_date = crate::core::datetime::ymd(
            year,
            crate::core::datetime::month_num(existing.date),
            u32::from(existing.date.day()),
        )
        .unwrap_or(existing.date);
        let override_date = date.unwrap_or(default_date);
        let exc = holiday_repo::upsert_exception(
            pool,
            company_id,
            existing.id,
            year,
            Some(override_date),
            name,
            holiday_type,
            description,
            updated_by,
        )
        .await?;
        let virtual_holiday = Holiday {
            date: exc.override_date.unwrap_or(override_date),
            name: exc
                .override_name
                .clone()
                .unwrap_or_else(|| existing.name.clone()),
            holiday_type: exc
                .override_holiday_type
                .clone()
                .unwrap_or_else(|| existing.holiday_type.clone()),
            description: exc
                .override_description
                .clone()
                .or_else(|| existing.description.clone()),
            ..existing.clone()
        };
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(updated_by),
            "upsert_holiday_exception",
            "holiday",
            Some(existing.id),
            Some(serde_json::to_value(&existing).unwrap_or_default()),
            Some(serde_json::to_value(&exc).unwrap_or_default()),
            Some(&format!(
                "Updated {year} occurrence of recurring holiday '{}' to {}",
                virtual_holiday.name, virtual_holiday.date
            )),
            audit_meta,
        )
        .await;
        return Ok(virtual_holiday);
    }
    if eff_scope != "all" {
        return Err(AppError::BadRequest(
            "Invalid scope; expected 'all' or 'this_year'".into(),
        ));
    }

    let holiday = holiday_repo::update(
        pool,
        id,
        company_id,
        name,
        date,
        holiday_type,
        description,
        is_recurring,
        state,
        updated_by,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Holiday not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update_holiday",
        "holiday",
        Some(holiday.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&holiday).unwrap_or_default()),
        Some(&format!(
            "Updated holiday '{}' ({})",
            holiday.name, holiday.date
        )),
        audit_meta,
    )
    .await;
    Ok(holiday)
}

/// Delete a holiday (all occurrences or suppress a single year of a recurring holiday).
pub async fn delete_holiday(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    scope: Option<&str>,
    occurrence_year: Option<i32>,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = holiday_repo::get_by_id(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Holiday not found".into()))?;
    let eff_scope = scope.unwrap_or("all").trim().to_ascii_lowercase();
    if eff_scope == "this_year" {
        if !existing.is_recurring {
            return Err(AppError::BadRequest(
                "Single-year exception scope is only supported for recurring holidays.".into(),
            ));
        }
        let year = occurrence_year.ok_or_else(|| {
            AppError::BadRequest(
                "occurrence_year is required when deleting a single occurrence.".into(),
            )
        })?;
        if !(1900..=2100).contains(&year) {
            return Err(AppError::BadRequest(
                "occurrence_year must be between 1900 and 2100".into(),
            ));
        }
        let exc = holiday_repo::upsert_exception(
            pool,
            company_id,
            existing.id,
            year,
            None,
            None,
            None,
            None,
            actor_id,
        )
        .await?;
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(actor_id),
            "suppress_holiday_exception",
            "holiday",
            Some(id),
            Some(serde_json::to_value(&existing).unwrap_or_default()),
            Some(serde_json::to_value(&exc).unwrap_or_default()),
            Some(&format!(
                "Suppressed {year} occurrence of recurring holiday '{}'",
                existing.name
            )),
            audit_meta,
        )
        .await;
        return Ok(());
    }
    if eff_scope != "all" {
        return Err(AppError::BadRequest(
            "Invalid scope; expected 'all' or 'this_year'".into(),
        ));
    }

    let rows = holiday_repo::delete(pool, id, company_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Holiday not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete_holiday",
        "holiday",
        Some(id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some(&format!(
            "Deleted holiday '{}' ({})",
            existing.name, existing.date
        )),
        audit_meta,
    )
    .await;
    Ok(())
}

/// Get working day configuration for a company
pub async fn get_working_days(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<WorkingDayConfig>> {
    working_day_repo::list_for_company(pool, company_id).await
}

/// Update working day configuration
pub async fn update_working_days(
    pool: &PgPool,
    company_id: Uuid,
    days: &[(i16, bool)],
) -> AppResult<Vec<WorkingDayConfig>> {
    update_working_days_audited(pool, company_id, days, None, None).await
}

pub async fn update_working_days_audited(
    pool: &PgPool,
    company_id: Uuid,
    days: &[(i16, bool)],
    actor_id: Option<Uuid>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Vec<WorkingDayConfig>> {
    if days.len() > 7 {
        return Err(AppError::BadRequest(
            "At most 7 working day entries can be provided".into(),
        ));
    }
    let mut seen = std::collections::HashSet::with_capacity(days.len());
    for &(day, _) in days {
        if !(0..=6).contains(&day) {
            return Err(AppError::BadRequest(format!(
                "Invalid day_of_week: {}. Must be 0-6.",
                day
            )));
        }
        if !seen.insert(day) {
            return Err(AppError::BadRequest(format!(
                "Duplicate day_of_week: {}",
                day
            )));
        }
    }
    let before = working_day_repo::list_for_company(pool, company_id).await?;
    let mut tx = pool.begin().await?;
    for &(day, is_working) in days {
        working_day_repo::upsert(&mut *tx, company_id, day, is_working).await?;
    }
    tx.commit().await?;
    let updated = get_working_days(pool, company_id).await?;
    if let Some(actor) = actor_id {
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(actor),
            "update_working_days",
            "working_day_config",
            None,
            Some(serde_json::to_value(&before).unwrap_or_default()),
            Some(serde_json::to_value(&updated).unwrap_or_default()),
            Some("Updated working day configuration"),
            audit_meta,
        )
        .await;
    }
    Ok(updated)
}

/// Get calendar summary for a month (working days count, holidays, config, approved leaves)
pub async fn get_month_calendar(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: u32,
    hide_archived: bool,
) -> AppResult<MonthCalendar> {
    if !(1900..=2100).contains(&year) {
        return Err(AppError::BadRequest(
            "Year must be between 1900 and 2100".into(),
        ));
    }
    if !(1..=12).contains(&month) {
        return Err(AppError::BadRequest("Invalid month".into()));
    }
    let month_start = crate::core::datetime::ymd(year, month, 1)
        .ok_or_else(|| AppError::BadRequest("Invalid month".into()))?;
    let time_month = u8::try_from(month)
        .ok()
        .and_then(|m| time::Month::try_from(m).ok())
        .ok_or_else(|| AppError::BadRequest("Invalid month".into()))?;
    let month_end = crate::core::datetime::ymd(year, month, u32::from(time_month.length(year)))
        .ok_or_else(|| AppError::BadRequest("Invalid month".into()))?;

    let (working_day_config, holidays, leaves) = tokio::try_join!(
        get_working_days(pool, company_id),
        get_holidays(pool, company_id, year),
        crate::repositories::leave_requests::list_approved_in_span(
            pool,
            company_id,
            month_start,
            month_end,
            hide_archived,
        ),
    )?;

    // Filter holidays to this month
    let month_holidays: Vec<Holiday> = holidays
        .into_iter()
        .filter(|h| crate::core::datetime::month_num(h.date) == month)
        .collect();

    let working_days =
        count_working_days_in_month(year, month, &working_day_config, &month_holidays);

    Ok(MonthCalendar {
        year,
        month,
        working_days,
        holidays: month_holidays,
        working_day_config,
        leaves,
    })
}

/// Sunday-first lookup. An empty config is Monday–Friday, matching auto-absence.
fn working_week(config: &[WorkingDayConfig]) -> [bool; 7] {
    let mut days = [false; 7];
    if config.is_empty() {
        days[1..=5].fill(true);
    } else {
        for c in config {
            if (0..=6).contains(&c.day_of_week) {
                days[c.day_of_week as usize] = c.is_working_day;
            }
        }
    }
    days
}

/// Inclusive count of company working days in `start..=end`, excluding holidays.
fn count_working_days_in_range(
    start: Date,
    end: Date,
    config: &[WorkingDayConfig],
    holidays: &std::collections::HashSet<Date>,
) -> i32 {
    if end < start {
        return 0;
    }
    let week = working_week(config);
    let mut count = 0;
    let mut d = start;
    while d <= end {
        let dow = d.weekday().number_days_from_sunday() as usize;
        if week[dow] && !holidays.contains(&d) {
            count += 1;
        }
        match d.next_day() {
            Some(next) => d = next,
            None => break,
        }
    }
    count
}

/// Count working days in a month, excluding holidays
fn count_working_days_in_month(
    year: i32,
    month: u32,
    config: &[WorkingDayConfig],
    holidays: &[Holiday],
) -> i32 {
    let first_day = match crate::core::datetime::ymd(year, month, 1) {
        Some(d) => d,
        None => return 0,
    };
    let last_day = if month == 12 {
        crate::core::datetime::ymd(year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(year, month + 1, 1)
    }
    .and_then(|d| d.previous_day())
    .unwrap_or(first_day);

    let holiday_dates: std::collections::HashSet<Date> = holidays.iter().map(|h| h.date).collect();
    count_working_days_in_range(first_day, last_day, config, &holiday_dates)
}

/// Widest range this function will evaluate, in days.
///
/// Deliberately looser than `leave_rules::MAX_LEAVE_SPAN_DAYS`: leave policy
/// belongs in `leave_rules`, and ten years is the widest legitimate reporting
/// window. This is the floor beneath every caller, so a future endpoint cannot
/// reintroduce an unbounded walk from somewhere else.
const MAX_CALENDAR_SPAN_DAYS: i64 = 3_660;

/// Count working days between two dates (inclusive), respecting company calendar
pub async fn count_working_days_between(
    pool: &PgPool,
    company_id: Uuid,
    start_date: Date,
    end_date: Date,
) -> AppResult<i32> {
    if (end_date - start_date).whole_days() > MAX_CALENDAR_SPAN_DAYS {
        return Err(AppError::BadRequest(
            "Date range is too large to evaluate".into(),
        ));
    }

    let config = get_working_days(pool, company_id).await?;

    // One query for the whole span. This used to be a `for yr in start..=end`
    // loop over `list_for_year`, so a client-supplied range acquired a fresh
    // pooled connection and ran a non-sargable seq scan once per year in it.
    let all_holidays = holiday_repo::list_for_range(pool, company_id, start_date, end_date).await?;

    let holiday_dates: std::collections::HashSet<Date> =
        all_holidays.iter().map(|h| h.date).collect();

    Ok(count_working_days_in_range(
        start_date,
        end_date,
        &config,
        &holiday_dates,
    ))
}

/// Count working days for a specific employee (respecting per-employee shift
/// rest days over company working-day config, while still excluding public holidays).
pub async fn count_working_days_for_employee(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    start_date: Date,
    end_date: Date,
) -> AppResult<i32> {
    if end_date < start_date {
        return Ok(0);
    }
    if (end_date - start_date).whole_days() > MAX_CALENDAR_SPAN_DAYS {
        return Err(AppError::BadRequest(
            "Date range is too large to evaluate".into(),
        ));
    }

    let config = get_working_days(pool, company_id).await?;
    let all_holidays = holiday_repo::list_for_range(pool, company_id, start_date, end_date).await?;
    let holiday_dates: std::collections::HashSet<Date> =
        all_holidays.iter().map(|h| h.date).collect();

    let mut dates = Vec::new();
    let mut cursor = start_date;
    while cursor <= end_date {
        dates.push(cursor);
        match cursor.next_day() {
            Some(next) => cursor = next,
            None => break,
        }
    }

    let shifts = crate::repositories::employee_work_schedules::find_effective_for_dates(
        pool,
        employee_id,
        &dates,
    )
    .await?;
    let shift_map: std::collections::HashMap<Date, bool> = shifts
        .into_iter()
        .filter(|s| s.is_active)
        .map(|s| (s.date, !s.is_day_off))
        .collect();

    let week = working_week(&config);
    let mut count = 0;
    for d in dates {
        if holiday_dates.contains(&d) {
            continue;
        }
        let is_work = shift_map
            .get(&d)
            .copied()
            .unwrap_or_else(|| week[d.weekday().number_days_from_sunday() as usize]);
        if is_work {
            count += 1;
        }
    }
    Ok(count)
}

/// Count leave days for an employee under `count_mode` (`"calendar_days"` for
/// consecutive statutory leaves like Maternity/Paternity, `"working_days"` otherwise).
pub async fn count_leave_days_for_employee(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    count_mode: &str,
    start_date: Date,
    end_date: Date,
) -> AppResult<i32> {
    if end_date < start_date {
        return Ok(0);
    }
    if (end_date - start_date).whole_days() > MAX_CALENDAR_SPAN_DAYS {
        return Err(AppError::BadRequest(
            "Date range is too large to evaluate".into(),
        ));
    }
    if count_mode == "calendar_days" {
        return Ok(((end_date - start_date).whole_days() + 1) as i32);
    }
    count_working_days_for_employee(pool, company_id, employee_id, start_date, end_date).await
}

/// Import holidays from a Google Calendar ICS URL
///
/// The fetch itself is `core::http_client`'s job: the URL arrives in request
/// JSON, so it is a request-forgery vector unless the scheme, the resolved
/// addresses, the redirect policy, the timeout and the body size are all
/// constrained together. Doing any of that here would put a second, drifting
/// copy of the policy next to the one the upload path already trusts.
pub async fn import_from_ics(
    pool: &PgPool,
    company_id: Uuid,
    ics_url: &str,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Vec<Holiday>> {
    let ics_text = http_client::fetch_public_text(ics_url, http_client::MAX_ICS_BYTES).await?;
    import_from_ics_text(pool, company_id, &ics_text, created_by, "url", audit_meta).await
}

const MAX_ICS_EVENTS: usize = 500;
const MAX_ICS_LINES: usize = 20_000;

fn unfold_ics_lines(ics_text: &str) -> AppResult<Vec<String>> {
    let mut unfolded: Vec<String> = Vec::new();
    for (idx, raw_line) in ics_text.lines().enumerate() {
        if idx >= MAX_ICS_LINES {
            return Err(AppError::BadRequest(format!(
                "Calendar contains more than the maximum of {MAX_ICS_LINES} lines."
            )));
        }
        let line = raw_line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t'))
            && let Some(last) = unfolded.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        unfolded.push(line.to_string());
    }
    Ok(unfolded)
}

fn parse_ics_date(val: &str) -> Option<Date> {
    let digits = val.trim().get(..8)?;
    crate::core::datetime::parse_ymd_compact(digits)
}

struct ParsedIcsHoliday {
    name: String,
    date: Date,
    description: Option<String>,
}

/// Import holidays from raw ICS text content
pub async fn import_from_ics_text(
    pool: &PgPool,
    company_id: Uuid,
    ics_text: &str,
    created_by: Uuid,
    source_kind: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Vec<Holiday>> {
    let mut parsed = Vec::new();
    let mut event_count: usize = 0;
    let mut in_event = false;
    let mut name = String::new();
    let mut date: Option<Date> = None;
    let mut description: Option<String> = None;

    for raw_line in unfold_ics_lines(ics_text)? {
        let line = raw_line.trim();
        if line == "BEGIN:VEVENT" {
            event_count += 1;
            if event_count > MAX_ICS_EVENTS {
                return Err(AppError::BadRequest(format!(
                    "Calendar contains more than the maximum of {MAX_ICS_EVENTS} events."
                )));
            }
            in_event = true;
            name = String::new();
            date = None;
            description = None;
        } else if line == "END:VEVENT" {
            if in_event
                && let Some(d) = date
                && !name.is_empty()
            {
                parsed.push(ParsedIcsHoliday {
                    name: std::mem::take(&mut name),
                    date: d,
                    description: description.take(),
                });
            }
            in_event = false;
        } else if in_event {
            if let Some(val) = line.strip_prefix("SUMMARY:").or_else(|| {
                line.starts_with("SUMMARY;")
                    .then(|| line.split_once(':').map(|(_, v)| v))
                    .flatten()
            }) {
                name = val.chars().take(200).collect();
            } else if let Some(val) = line
                .strip_prefix("DTSTART;VALUE=DATE:")
                .or_else(|| line.strip_prefix("DTSTART:"))
                .or_else(|| {
                    line.starts_with("DTSTART;")
                        .then(|| line.split_once(':').map(|(_, v)| v))
                        .flatten()
                })
            {
                date = parse_ics_date(val);
            } else if let Some(val) = line.strip_prefix("DESCRIPTION:").or_else(|| {
                line.starts_with("DESCRIPTION;")
                    .then(|| line.split_once(':').map(|(_, v)| v))
                    .flatten()
            }) {
                description = Some(
                    val.replace("\\n", "\n")
                        .replace("\\,", ",")
                        .chars()
                        .take(1000)
                        .collect(),
                );
            }
        }
    }

    let mut tx = pool.begin().await?;
    let pairs: Vec<(Date, String)> = parsed.iter().map(|ev| (ev.date, ev.name.clone())).collect();
    let mut existing = holiday_repo::find_existing_pairs(&mut *tx, company_id, &pairs).await?;
    let mut holidays = Vec::new();
    for ev in parsed {
        if existing.insert((ev.date, ev.name.clone())) {
            let h = holiday_repo::insert(
                &mut *tx,
                company_id,
                &ev.name,
                ev.date,
                "public_holiday",
                ev.description.as_deref(),
                false,
                None,
                created_by,
            )
            .await?;
            holidays.push(h);
        }
    }
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "import_holidays_ics",
        "holiday",
        None,
        None,
        Some(serde_json::json!({
            "source": source_kind,
            "imported_count": holidays.len(),
        })),
        Some(&format!(
            "Imported {} holidays via ICS ({})",
            holidays.len(),
            source_kind
        )),
        audit_meta,
    )
    .await;

    Ok(holidays)
}

/// Get total working days in a month for a company
pub async fn get_working_days_in_month(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: u32,
) -> AppResult<i32> {
    if !(1900..=2100).contains(&year) {
        return Err(AppError::BadRequest(
            "Year must be between 1900 and 2100".into(),
        ));
    }
    let first_day = crate::core::datetime::ymd(year, month, 1)
        .ok_or_else(|| AppError::BadRequest("Invalid month".into()))?;
    let last_day = if month == 12 {
        crate::core::datetime::ymd(year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(year, month + 1, 1)
    }
    .and_then(|d| d.previous_day())
    .ok_or_else(|| AppError::BadRequest("Invalid month".into()))?;

    count_working_days_between(pool, company_id, first_day, last_day).await
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::{count_working_days_in_month, count_working_days_in_range};
    use crate::models::calendar::{Holiday, WorkingDayConfig};

    fn day(day_of_week: i16, is_working_day: bool) -> WorkingDayConfig {
        WorkingDayConfig {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            day_of_week,
            is_working_day,
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
        }
    }

    /// Sunday-indexed, matching `Weekday::num_days_from_sunday`.
    fn week(working: &[i16]) -> Vec<WorkingDayConfig> {
        (0..7).map(|dow| day(dow, working.contains(&dow))).collect()
    }

    fn holiday(year: i32, month: u32, day_of_month: u32) -> Holiday {
        Holiday {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            name: "Test Holiday".to_string(),
            date: crate::core::datetime::ymd(year, month, day_of_month)
                .expect("valid holiday date"),
            holiday_type: "public_holiday".to_string(),
            description: None,
            is_recurring: false,
            state: None,
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
            created_by: None,
            updated_by: None,
        }
    }

    #[test]
    fn empty_config_defaults_to_a_monday_to_friday_week() {
        // July 2026 starts on a Wednesday and has 23 weekdays.
        assert_eq!(count_working_days_in_month(2026, 7, &[], &[]), 23);
    }

    #[test]
    fn an_explicit_monday_to_friday_config_matches_the_default() {
        assert_eq!(
            count_working_days_in_month(2026, 7, &week(&[1, 2, 3, 4, 5]), &[]),
            count_working_days_in_month(2026, 7, &[], &[])
        );
    }

    #[test]
    fn a_six_day_week_adds_every_saturday() {
        // July 2026 has four Saturdays.
        assert_eq!(
            count_working_days_in_month(2026, 7, &week(&[1, 2, 3, 4, 5, 6]), &[]),
            27
        );
    }

    #[test]
    fn a_seven_day_week_counts_the_whole_month() {
        assert_eq!(
            count_working_days_in_month(2026, 7, &week(&[0, 1, 2, 3, 4, 5, 6]), &[]),
            31
        );
    }

    /// John's Salim Inn case: 12–13 December 2026 is Saturday–Sunday.
    #[test]
    fn weekend_leave_in_december_2026_counts_on_a_seven_day_calendar() {
        let start = crate::core::datetime::ymd(2026, 12, 12).unwrap();
        let end = crate::core::datetime::ymd(2026, 12, 13).unwrap();
        let empty = std::collections::HashSet::new();
        assert_eq!(
            count_working_days_in_range(start, end, &[], &empty),
            0,
            "Mon–Fri default must not count Sat–Sun"
        );
        assert_eq!(
            count_working_days_in_range(start, end, &week(&[1, 2, 3, 4, 5]), &empty),
            0
        );
        assert_eq!(
            count_working_days_in_range(start, end, &week(&[0, 1, 2, 3, 4, 5, 6]), &empty),
            2,
            "a 7-day company counts both Saturday and Sunday"
        );
        assert_eq!(
            count_working_days_in_range(start, start, &week(&[0, 1, 2, 3, 4, 5, 6]), &empty),
            1,
            "a single Saturday is one working day"
        );
    }

    #[test]
    fn a_week_with_no_working_days_counts_nothing() {
        assert_eq!(count_working_days_in_month(2026, 7, &week(&[]), &[]), 0);
    }

    #[test]
    fn holidays_falling_on_working_days_are_deducted() {
        // 2026-07-01 is a Wednesday.
        assert_eq!(
            count_working_days_in_month(2026, 7, &[], &[holiday(2026, 7, 1)]),
            22
        );
    }

    #[test]
    fn a_holiday_on_a_non_working_day_changes_nothing() {
        // 2026-07-04 is a Saturday, already excluded by a Mon–Fri week.
        assert_eq!(
            count_working_days_in_month(2026, 7, &[], &[holiday(2026, 7, 4)]),
            23
        );
    }

    #[test]
    fn a_holiday_is_never_deducted_twice() {
        let duplicated = vec![holiday(2026, 7, 1), holiday(2026, 7, 1)];
        assert_eq!(count_working_days_in_month(2026, 7, &[], &duplicated), 22);
    }

    #[test]
    fn holidays_outside_the_month_are_ignored() {
        let others = vec![holiday(2026, 6, 15), holiday(2026, 8, 3)];
        assert_eq!(count_working_days_in_month(2026, 7, &[], &others), 23);
    }

    #[test]
    fn february_respects_leap_years() {
        // 2028 is a leap year: 29 February falls on a Tuesday.
        assert_eq!(count_working_days_in_month(2028, 2, &[], &[]), 21);
        assert_eq!(count_working_days_in_month(2026, 2, &[], &[]), 20);
    }

    #[test]
    fn december_rolls_over_the_year_to_find_its_last_day() {
        // The month-end calculation crosses into January of the next year; a
        // wrong roll-over would silently truncate December.
        assert_eq!(
            count_working_days_in_month(2026, 12, &week(&[0, 1, 2, 3, 4, 5, 6]), &[]),
            31
        );
    }

    #[test]
    fn every_month_of_a_full_year_is_counted_under_an_all_days_week() {
        let all_days = week(&[0, 1, 2, 3, 4, 5, 6]);
        let expected = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

        for (index, days) in expected.into_iter().enumerate() {
            let month = index as u32 + 1;
            assert_eq!(
                count_working_days_in_month(2026, month, &all_days, &[]),
                days,
                "month {month} should have {days} days"
            );
        }
    }

    #[test]
    fn an_invalid_month_yields_zero_rather_than_panicking() {
        assert_eq!(count_working_days_in_month(2026, 13, &[], &[]), 0);
        assert_eq!(count_working_days_in_month(2026, 0, &[], &[]), 0);
    }

    #[test]
    fn out_of_range_day_of_week_entries_are_ignored() {
        // A malformed config row must not panic on an array index.
        let config = vec![day(1, true), day(9, true), day(-1, true)];
        assert_eq!(count_working_days_in_month(2026, 7, &config, &[]), 4);
    }
}
