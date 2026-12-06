use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::datetime::{self, month_num};
use crate::core::error::{AppError, AppResult};
use crate::models::portal::{LeaveRequest, LeaveTenureTier, LeaveType};
use crate::repositories::{leave_balances, leave_types};
use crate::services::calendar_service;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YearAllocation {
    pub year: i32,
    pub days: Decimal,
}

/// Completed full years of service between `date_joined` and `as_of` (floored at 0).
pub fn completed_service_years(date_joined: Date, as_of: Date) -> i32 {
    if as_of <= date_joined {
        return 0;
    }
    let mut years = as_of.year() - date_joined.year();
    if (month_num(as_of), as_of.day()) < (month_num(date_joined), date_joined.day()) {
        years -= 1;
    }
    years.max(0)
}

/// Resolve an employee's annual entitlement for a leave type in `year`, factoring in
/// optional EA 1955 tenure tiers and `prorate_mid_year`.
pub fn resolve_entitled_days(lt: &LeaveType, date_joined: Date, year: i32) -> Decimal {
    if date_joined.year() > year {
        return Decimal::ZERO;
    }

    let base_days = lt
        .tenure_tiers
        .as_ref()
        .and_then(|v| serde_json::from_value::<Vec<LeaveTenureTier>>(v.clone()).ok())
        .filter(|tiers| !tiers.is_empty())
        .and_then(|tiers| {
            let years_of_service = datetime::ymd(year, 1, 1)
                .map(|jan1| completed_service_years(date_joined, jan1))
                .unwrap_or(0);
            tiers
                .into_iter()
                .find(|t| {
                    years_of_service >= t.min_years
                        && t.max_years.is_none_or(|max_y| years_of_service < max_y)
                })
                .map(|t| t.days)
        })
        .unwrap_or(lt.default_days);

    if lt.prorate_mid_year {
        crate::services::portal_service::calculate_prorated_days(base_days, date_joined, year)
    } else {
        base_days
    }
}

/// Compute the last calendar date on which carried-forward leave from `from_year`
/// remains valid in `to_year` (`expiry_months = 3` -> `to_year-03-31`, `0` -> `None`).
pub fn compute_carry_forward_expiry(to_year: i32, expiry_months: i32) -> Option<Date> {
    if expiry_months <= 0 {
        return None;
    }
    let total_months = to_year * 12 + expiry_months;
    let next_year = total_months.div_euclid(12);
    let next_month = (total_months.rem_euclid(12) + 1) as u32;
    datetime::ymd(next_year, next_month, 1).and_then(|d| d.previous_day())
}

/// Validate and normalize an optional AM/PM half-day session tag.
pub fn normalize_half_day_session(
    days: Decimal,
    raw_session: Option<&str>,
) -> AppResult<Option<String>> {
    let trimmed = raw_session.map(str::trim).filter(|s| !s.is_empty());
    let has_half =
        (days * Decimal::from(2)).fract() == Decimal::ZERO && days.fract() == Decimal::new(5, 1);
    match trimmed {
        None => Ok(None),
        Some(s) => {
            if !has_half {
                return Err(AppError::BadRequest(
                    "Half-day session (AM/PM) is only valid for half-day leave amounts".into(),
                ));
            }
            let lower = s.to_ascii_lowercase();
            if !matches!(lower.as_str(), "am" | "pm") {
                return Err(AppError::BadRequest(
                    "Half-day session must be 'am' or 'pm'".into(),
                ));
            }
            Ok(Some(lower))
        }
    }
}

/// Enforce mandatory attachment rules for leave types (e.g. Hospitalisation Leave / MC).
pub fn ensure_required_attachment(
    leave_type: &LeaveType,
    attachment_url: Option<&str>,
) -> AppResult<()> {
    if leave_type.requires_attachment && attachment_url.map(str::trim).is_none_or(str::is_empty) {
        return Err(AppError::BadRequest(
            "An attachment (such as a medical certificate) is required for this leave type".into(),
        ));
    }
    Ok(())
}

/// Split a leave request across calendar years so cross-year leave charges each
/// year's balance accurately. Single-year requests return a single `(year, days)` entry.
pub async fn compute_year_allocations(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    count_mode: &str,
    start_date: Date,
    end_date: Date,
    total_days: Decimal,
) -> AppResult<Vec<YearAllocation>> {
    if start_date.year() == end_date.year() {
        return Ok(vec![YearAllocation {
            year: start_date.year(),
            days: total_days,
        }]);
    }

    let mut remaining = total_days;
    let mut allocations = Vec::new();
    for yr in start_date.year()..=end_date.year() {
        let yr_start = datetime::ymd(yr, 1, 1)
            .ok_or_else(|| AppError::Internal("Invalid leave year start".into()))?;
        let yr_end = datetime::ymd(yr, 12, 31)
            .ok_or_else(|| AppError::Internal("Invalid leave year end".into()))?;
        let chunk_start = start_date.max(yr_start);
        let chunk_end = end_date.min(yr_end);
        let chunk_capacity = calendar_service::count_leave_days_for_employee(
            pool,
            company_id,
            employee_id,
            count_mode,
            chunk_start,
            chunk_end,
        )
        .await?;
        let is_last = yr == end_date.year();
        let alloc = if is_last {
            remaining
        } else {
            remaining.min(Decimal::from(chunk_capacity))
        };
        if alloc > Decimal::ZERO {
            allocations.push(YearAllocation {
                year: yr,
                days: alloc,
            });
            remaining -= alloc;
        }
    }

    if remaining > Decimal::ZERO {
        if let Some(last) = allocations.last_mut() {
            last.days += remaining;
        } else {
            allocations.push(YearAllocation {
                year: start_date.year(),
                days: total_days,
            });
        }
    }

    Ok(allocations)
}

/// Read stored cross-year allocations from a leave request, falling back to `(start_date.year(), days)`.
pub fn effective_year_allocations(lr: &LeaveRequest) -> Vec<YearAllocation> {
    if let Some(ref val) = lr.year_allocations
        && let Ok(parsed) = serde_json::from_value::<Vec<YearAllocation>>(val.clone())
        && !parsed.is_empty()
    {
        return parsed;
    }
    vec![YearAllocation {
        year: lr.start_date.year(),
        days: lr.days,
    }]
}

/// Serialize allocations for persistence (only needed for multi-year spans, though harmless for single-year).
pub fn allocations_to_json(allocations: &[YearAllocation]) -> Option<serde_json::Value> {
    if allocations.len() <= 1 {
        None
    } else {
        serde_json::to_value(allocations).ok()
    }
}

/// Reserves `days` against one or more yearly balance rows atomically inside `conn`.
pub async fn reserve_pending_allocations(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    leave_type_id: Uuid,
    allocations: &[YearAllocation],
    request_start_date: Date,
) -> AppResult<()> {
    let mut sorted = allocations.to_vec();
    sorted.sort_by_key(|a| a.year);

    let is_paid = leave_types::get_is_paid(&mut *conn, leave_type_id)
        .await?
        .unwrap_or(true);

    for alloc in sorted {
        let jan1 = datetime::ymd(alloc.year, 1, 1).unwrap_or(request_start_date);
        let as_of_date = request_start_date.max(jan1);
        let rows = if is_paid {
            leave_balances::add_pending_within_entitlement(
                &mut *conn,
                employee_id,
                leave_type_id,
                alloc.days,
                alloc.year,
                as_of_date,
            )
            .await?
        } else {
            leave_balances::add_pending(
                &mut *conn,
                employee_id,
                leave_type_id,
                alloc.days,
                alloc.year,
            )
            .await?
        };
        if rows > 0 {
            continue;
        }

        match leave_balances::get_balance_for_year(
            &mut *conn,
            employee_id,
            leave_type_id,
            alloc.year,
            as_of_date,
        )
        .await?
        {
            None => {
                let year = alloc.year;
                return Err(AppError::BadRequest(format!(
                    "Leave balance for {year} has not been initialized for this leave type"
                )));
            }
            Some((entitled, taken, pending, carried)) => {
                let remaining = entitled + carried - taken - pending;
                let days = alloc.days;
                return Err(AppError::BadRequest(format!(
                    "Insufficient leave balance: {remaining} day(s) remaining, {days} requested"
                )));
            }
        }
    }
    Ok(())
}

pub async fn reserve_pending_days(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
) -> AppResult<()> {
    let jan1 =
        datetime::ymd(year, 1, 1).ok_or_else(|| AppError::Internal("Invalid leave year".into()))?;
    reserve_pending_allocations(
        conn,
        employee_id,
        leave_type_id,
        &[YearAllocation { year, days }],
        jan1,
    )
    .await
}

pub async fn move_allocations_pending_to_taken(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    leave_type_id: Uuid,
    allocations: &[YearAllocation],
) -> AppResult<()> {
    let mut sorted = allocations.to_vec();
    sorted.sort_by_key(|a| a.year);
    for alloc in sorted {
        leave_balances::move_pending_to_taken(
            &mut *conn,
            employee_id,
            leave_type_id,
            alloc.days,
            alloc.year,
        )
        .await?;
    }
    Ok(())
}

pub async fn subtract_pending_allocations(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    leave_type_id: Uuid,
    allocations: &[YearAllocation],
) -> AppResult<()> {
    let mut sorted = allocations.to_vec();
    sorted.sort_by_key(|a| a.year);
    for alloc in sorted {
        leave_balances::subtract_pending(
            &mut *conn,
            employee_id,
            leave_type_id,
            alloc.days,
            alloc.year,
        )
        .await?;
    }
    Ok(())
}

pub async fn subtract_taken_allocations(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    leave_type_id: Uuid,
    allocations: &[YearAllocation],
) -> AppResult<()> {
    let mut sorted = allocations.to_vec();
    sorted.sort_by_key(|a| a.year);
    for alloc in sorted {
        leave_balances::subtract_taken(
            &mut *conn,
            employee_id,
            leave_type_id,
            alloc.days,
            alloc.year,
        )
        .await?;
    }
    Ok(())
}

/// Longest period a single leave request may cover, inclusive of both ends.
///
/// A year plus a day accommodates a full-year sabbatical that crosses a leap
/// year. Anything larger is a typo or an attack.
pub const MAX_LEAVE_SPAN_DAYS: i64 = 366;

/// Bounds a requested leave period before anything reads the calendar.
pub fn validate_range(start_date: Date, end_date: Date) -> AppResult<()> {
    if start_date > end_date {
        return Err(AppError::BadRequest(
            "Leave start date must not be after the end date".into(),
        ));
    }
    let span = (end_date - start_date).whole_days() + 1;
    if span > MAX_LEAVE_SPAN_DAYS {
        return Err(AppError::BadRequest(format!(
            "A leave request may not span more than {MAX_LEAVE_SPAN_DAYS} days ({span} requested)"
        )));
    }
    Ok(())
}

/// Validates a leave period against the expected days for the selected leave type.
pub fn validate_period_with_mode(
    start_date: Date,
    end_date: Date,
    days: Decimal,
    expected_days: i32,
    count_mode: &str,
) -> AppResult<()> {
    if start_date > end_date {
        return Err(AppError::BadRequest(
            "Leave start date must not be after the end date".into(),
        ));
    }
    if days <= Decimal::ZERO {
        return Err(AppError::BadRequest(
            "Leave days must be greater than zero".into(),
        ));
    }

    let expected = Decimal::from(expected_days);
    if expected.is_zero() {
        return Err(AppError::BadRequest(
            "The selected dates contain no working days (company rest days and public holidays are excluded). For a 7-day hotel or shift operation, set Saturday and Sunday as working days under Attendance → Settings or Calendar → Working Days.".into(),
        ));
    }
    let unit = if count_mode == "calendar_days" {
        "calendar day(s)"
    } else {
        "working day(s)"
    };
    let half = Decimal::new(5, 1);
    if days > expected {
        return Err(AppError::BadRequest(format!(
            "Leave days ({days}) cannot exceed the {expected} {unit} in the selected dates"
        )));
    }
    if days < expected - half {
        return Err(AppError::BadRequest(format!(
            "Leave days ({days}) is less than the {expected} {unit} covered by the selected dates; shorten the date range"
        )));
    }
    Ok(())
}

/// Validates a leave period against the company calendar (working days mode).
pub fn validate_period(
    start_date: Date,
    end_date: Date,
    days: Decimal,
    working_days: i32,
) -> AppResult<()> {
    validate_period_with_mode(start_date, end_date, days, working_days, "working_days")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        crate::core::datetime::ymd(y, m, day).unwrap()
    }

    #[test]
    fn rejects_a_month_long_range_claimed_as_a_half_day() {
        let err = validate_period(d(2026, 7, 1), d(2026, 7, 31), Decimal::new(5, 1), 23);
        assert!(matches!(err, Err(AppError::BadRequest(_))));
    }

    #[test]
    fn rejects_days_exceeding_the_working_days_in_range() {
        let err = validate_period(d(2026, 7, 1), d(2026, 7, 3), Decimal::from(10), 3);
        assert!(matches!(err, Err(AppError::BadRequest(_))));
    }

    #[test]
    fn accepts_a_full_range_and_a_single_half_day() {
        assert!(validate_period(d(2026, 7, 1), d(2026, 7, 3), Decimal::from(3), 3).is_ok());
        assert!(validate_period(d(2026, 7, 1), d(2026, 7, 1), Decimal::new(5, 1), 1).is_ok());
        assert!(validate_period(d(2026, 7, 6), d(2026, 7, 10), Decimal::from(4), 4).is_ok());
        assert!(validate_period(d(2026, 7, 1), d(2026, 7, 3), Decimal::new(25, 1), 3).is_ok());
    }

    #[test]
    fn rejects_a_range_with_no_working_days() {
        let err = validate_period(d(2026, 7, 4), d(2026, 7, 5), Decimal::from(1), 0);
        match err {
            Err(AppError::BadRequest(msg)) => {
                assert!(msg.contains("no working days"), "{msg}");
                assert!(msg.contains("Saturday and Sunday"), "{msg}");
            }
            other => panic!("expected BadRequest, got {other:?}"),
        }
    }

    #[test]
    fn saturday_sunday_leave_is_two_days_on_a_seven_day_calendar() {
        assert!(validate_period(d(2026, 12, 12), d(2026, 12, 13), Decimal::from(2), 2).is_ok());
        let err = validate_period(d(2026, 12, 12), d(2026, 12, 13), Decimal::from(1), 0);
        assert!(matches!(err, Err(AppError::BadRequest(_))));
    }

    #[test]
    fn still_rejects_inverted_ranges_and_non_positive_days() {
        assert!(validate_period(d(2026, 7, 5), d(2026, 7, 1), Decimal::from(1), 1).is_err());
        assert!(validate_period(d(2026, 7, 1), d(2026, 7, 5), Decimal::ZERO, 5).is_err());
    }

    #[test]
    fn rejects_the_widest_expressible_range() {
        let err = validate_range(d(1, 1, 1), d(9999, 12, 31));
        assert!(matches!(err, Err(AppError::BadRequest(_))));
    }

    #[test]
    fn the_span_bound_is_inclusive_of_both_ends() {
        let start = d(2026, 1, 1);
        assert!(validate_range(start, start + time::Duration::days(365)).is_ok());
        assert!(validate_range(start, start + time::Duration::days(366)).is_err());
    }

    #[test]
    fn accepts_ordinary_ranges_and_a_single_day() {
        assert!(validate_range(d(2026, 7, 1), d(2026, 7, 1)).is_ok());
        assert!(validate_range(d(2026, 7, 1), d(2026, 7, 14)).is_ok());
    }

    #[test]
    fn rejects_an_inverted_range_before_the_calendar_is_touched() {
        assert!(validate_range(d(2026, 7, 5), d(2026, 7, 1)).is_err());
    }

    #[test]
    fn carry_forward_expiry_computes_month_end_dates() {
        assert_eq!(compute_carry_forward_expiry(2026, 0), None);
        assert_eq!(compute_carry_forward_expiry(2026, 3), Some(d(2026, 3, 31)));
        assert_eq!(compute_carry_forward_expiry(2026, 6), Some(d(2026, 6, 30)));
        assert_eq!(
            compute_carry_forward_expiry(2026, 12),
            Some(d(2026, 12, 31))
        );
    }

    #[test]
    fn tenure_tier_and_mid_year_proration_follow_ea1955() {
        let tiers = serde_json::json!([
            {"min_years": 0, "max_years": 2, "days": "8"},
            {"min_years": 2, "max_years": 5, "days": "12"},
            {"min_years": 5, "max_years": null, "days": "16"}
        ]);
        let annual = LeaveType {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            name: "Annual Leave".into(),
            description: None,
            default_days: Decimal::from(14),
            is_paid: true,
            is_active: true,
            max_carry_forward: Decimal::ZERO,
            carry_forward_expiry_months: 3,
            is_system: true,
            count_mode: "working_days".into(),
            prorate_mid_year: true,
            requires_attachment: false,
            tenure_tiers: Some(tiers),
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            updated_at: time::OffsetDateTime::UNIX_EPOCH,
        };
        assert_eq!(
            resolve_entitled_days(&annual, d(2025, 1, 1), 2026),
            Decimal::from(8)
        );
        assert_eq!(
            resolve_entitled_days(&annual, d(2024, 1, 1), 2026),
            Decimal::from(12)
        );
        assert_eq!(
            resolve_entitled_days(&annual, d(2020, 1, 1), 2026),
            Decimal::from(16)
        );
        // Mid-year joiner in Jul 2026 (6/12 of 8 days = 4)
        assert_eq!(
            resolve_entitled_days(&annual, d(2026, 7, 1), 2026),
            Decimal::from(4)
        );

        let maternity = LeaveType {
            name: "Maternity Leave".into(),
            default_days: Decimal::from(98),
            count_mode: "calendar_days".into(),
            prorate_mid_year: false,
            tenure_tiers: None,
            ..annual
        };
        assert_eq!(
            resolve_entitled_days(&maternity, d(2026, 7, 1), 2026),
            Decimal::from(98)
        );
    }

    #[test]
    fn half_day_session_validates_fraction_and_values() {
        assert_eq!(
            normalize_half_day_session(Decimal::new(5, 1), Some("AM")).unwrap(),
            Some("am".to_string())
        );
        assert!(normalize_half_day_session(Decimal::from(1), Some("am")).is_err());
        assert!(normalize_half_day_session(Decimal::new(5, 1), Some("night")).is_err());
    }
}
