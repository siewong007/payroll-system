//! Per-employee monthly attendance: one row per calendar day of a month.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use time::{Date, Duration, Month, OffsetDateTime, Time};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::attendance::{AttendanceSummaryItem, AttendanceSummaryQuery};
use crate::repositories::holidays;
use crate::services::attendance_service::{get_attendance_summary, get_company_timezone};

#[derive(Debug, Deserialize)]
pub struct MonthlyAttendanceQuery {
    pub employee_id: Option<Uuid>,
    /// `YYYY-MM`. Defaults to the current month in the company timezone.
    pub month: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MonthlyDay {
    pub date: Date,
    /// 0 = Sunday … 6 = Saturday.
    pub weekday: u8,
    /// `dated` | `weekly` | `rest` | `open` | `company_default` | `company_rest`
    pub shift_source: String,
    pub shift_start: Option<String>,
    pub shift_end: Option<String>,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub hours_worked: Option<Decimal>,
    pub overtime_hours: Option<Decimal>,
    pub early_leave_minutes: Option<i32>,
    /// Subset of present, late, half_day, early_leave, absent, rest, leave, holiday, auto_closed, open.
    pub statuses: Vec<String>,
    pub leave_type: Option<String>,
    pub holiday_name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MonthlyTotals {
    pub days_worked: i64,
    pub present_days: i64,
    pub late_days: i64,
    pub half_days: i64,
    pub absent_days: i64,
    pub early_leave_days: i64,
    pub unchecked_out_days: i64,
    pub auto_closed_days: i64,
    pub total_hours: Decimal,
    pub overtime_hours: Decimal,
}

#[derive(Debug, Serialize)]
pub struct MonthlyAttendance {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub month: String,
    pub timezone: String,
    pub days: Vec<MonthlyDay>,
    pub totals: MonthlyTotals,
}

#[derive(FromRow)]
struct EmployeeRow {
    employee_number: String,
    full_name: String,
    department: Option<String>,
}

#[derive(FromRow)]
struct ShiftRow {
    day: Date,
    is_active: Option<bool>,
    is_day_off: Option<bool>,
    is_open: Option<bool>,
    start_time: Option<Time>,
    end_time: Option<Time>,
    off_once: Option<bool>,
    has_date_override: Option<bool>,
}

#[derive(FromRow)]
struct RecordDay {
    day: Date,
    first_in: OffsetDateTime,
    last_out: Option<OffsetDateTime>,
    hours: Option<Decimal>,
    ot: Option<Decimal>,
    is_late: bool,
    is_half: bool,
    is_present: bool,
    is_absent: bool,
    has_open: bool,
    has_early: bool,
    early_minutes: Option<i32>,
    has_auto: bool,
}

#[derive(FromRow)]
struct LeaveRow {
    start_date: Date,
    end_date: Date,
    name: String,
}

fn hm(t: Time) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn parse_month(month: Option<&str>, today: Date) -> AppResult<(Date, Date, String)> {
    let (year, m) = match month.map(str::trim).filter(|s| !s.is_empty()) {
        None => (today.year(), today.month()),
        Some(s) => {
            let bad = || AppError::BadRequest("Month must be YYYY-MM".into());
            let (y, mm) = s.split_once('-').ok_or_else(bad)?;
            if y.len() != 4 || mm.len() != 2 {
                return Err(bad());
            }
            let year: i32 = y.parse().map_err(|_| bad())?;
            let n: u8 = mm.parse().map_err(|_| bad())?;
            if !(2000..=2100).contains(&year) {
                return Err(bad());
            }
            (year, Month::try_from(n).map_err(|_| bad())?)
        }
    };
    let start = Date::from_calendar_date(year, m, 1)
        .map_err(|_| AppError::BadRequest("Month must be YYYY-MM".into()))?;
    let end = start
        .replace_day(m.length(year))
        .map_err(|_| AppError::Internal("month end".into()))?;
    Ok((start, end, format!("{year:04}-{:02}", u8::from(m))))
}

pub async fn monthly_attendance(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    month: Option<&str>,
) -> AppResult<MonthlyAttendance> {
    let tz = get_company_timezone(pool, company_id).await;
    let zone =
        crate::core::timezone::parse(&tz).unwrap_or_else(crate::core::timezone::default_zone);
    let today = crate::core::timezone::local_date(OffsetDateTime::now_utc(), &zone);
    let (start, end, month_label) = parse_month(month, today)?;

    let emp = sqlx::query_as::<_, EmployeeRow>(
        "SELECT employee_number, full_name, department FROM employees
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
    )
    .bind(employee_id)
    .bind(company_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let shifts = sqlx::query_as::<_, ShiftRow>(
        "SELECT d::date AS day, s.is_active, s.is_day_off, s.is_open, s.start_time, s.end_time,
                s.off_once, s.has_date_override
         FROM generate_series($2::date, $3::date, interval '1 day') d
         LEFT JOIN LATERAL effective_employee_shift($1, d::date) s ON TRUE
         ORDER BY d",
    )
    .bind(employee_id)
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;

    let records = sqlx::query_as::<_, RecordDay>(
        "SELECT (ar.check_in_at AT TIME ZONE $4)::date AS day,
                MIN(ar.check_in_at) AS first_in,
                CASE WHEN BOOL_OR(ar.check_out_at IS NULL AND ar.status <> 'absent')
                     THEN NULL ELSE MAX(ar.check_out_at) END AS last_out,
                SUM(ar.hours_worked) AS hours,
                SUM(ar.overtime_hours) AS ot,
                COALESCE(BOOL_OR(ar.status = 'late'), FALSE) AS is_late,
                COALESCE(BOOL_OR(ar.status = 'half_day'), FALSE) AS is_half,
                COALESCE(BOOL_OR(ar.status = 'present'), FALSE) AS is_present,
                COALESCE(BOOL_OR(ar.status = 'absent'), FALSE) AS is_absent,
                COALESCE(BOOL_OR(ar.check_out_at IS NULL AND ar.status <> 'absent'), FALSE) AS has_open,
                COALESCE(BOOL_OR(ar.early_leave_minutes IS NOT NULL), FALSE) AS has_early,
                MAX(ar.early_leave_minutes) AS early_minutes,
                COALESCE(BOOL_OR(ar.auto_closed_at IS NOT NULL), FALSE) AS has_auto
         FROM attendance_records ar
         WHERE ar.company_id = $1 AND ar.employee_id = $2
           AND ar.check_in_at >= ($3::date)::timestamp AT TIME ZONE $4
           AND ar.check_in_at < ($5::date + 1)::timestamp AT TIME ZONE $4
         GROUP BY 1",
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(start)
    .bind(&tz)
    .bind(end)
    .fetch_all(pool)
    .await?;

    let leaves = sqlx::query_as::<_, LeaveRow>(
        "SELECT lr.start_date, lr.end_date, lt.name
         FROM leave_requests lr JOIN leave_types lt ON lt.id = lr.leave_type_id
         WHERE lr.employee_id = $1 AND lr.company_id = $2 AND lr.status = 'approved'
           AND lr.start_date <= $4 AND lr.end_date >= $3",
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let hols = holidays::list_for_range(pool, company_id, start, end)
        .await
        .unwrap_or_default();

    let company_default: Option<(Time, Time)> = sqlx::query_as(
        "SELECT start_time, end_time FROM company_work_schedules
         WHERE company_id = $1 ORDER BY is_default DESC, created_at LIMIT 1",
    )
    .bind(company_id)
    .fetch_optional(pool)
    .await?;
    let working: Vec<(i16, bool)> = sqlx::query_as(
        "SELECT day_of_week, is_working_day FROM working_day_config WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;

    let mut days = Vec::new();
    let mut d = start;
    while d <= end {
        let weekday = d.weekday().number_days_from_sunday();
        let shift = shifts.iter().find(|s| s.day == d);
        let mut is_rest = false;
        let (shift_source, shift_start, shift_end) = match shift {
            Some(s) if s.is_active.is_some() || s.is_day_off.is_some() => {
                if s.is_day_off.unwrap_or(false)
                    || s.off_once.unwrap_or(false)
                    || !s.is_active.unwrap_or(true)
                {
                    is_rest = true;
                    ("rest", None, None)
                } else if s.is_open.unwrap_or(false) {
                    ("open", None, None)
                } else if s.has_date_override.unwrap_or(false) {
                    ("dated", s.start_time.map(hm), s.end_time.map(hm))
                } else {
                    ("weekly", s.start_time.map(hm), s.end_time.map(hm))
                }
            }
            _ => {
                let company_off = working
                    .iter()
                    .any(|(dow, w)| *dow == i16::from(weekday) && !*w);
                if company_off {
                    is_rest = true;
                    ("company_rest", None, None)
                } else {
                    (
                        "company_default",
                        company_default.map(|c| hm(c.0)),
                        company_default.map(|c| hm(c.1)),
                    )
                }
            }
        };

        let rec = records.iter().find(|r| r.day == d);
        let leave = leaves.iter().find(|l| l.start_date <= d && d <= l.end_date);
        let holiday = hols.iter().find(|h| h.date == d);

        let mut statuses: Vec<String> = Vec::new();
        if let Some(r) = rec {
            if r.has_auto {
                statuses.push("auto_closed".into());
            }
            if r.is_absent && !r.is_late && !r.is_present && !r.is_half {
                statuses.push("absent".into());
            } else {
                if r.is_late {
                    statuses.push("late".into());
                } else if r.is_half {
                    statuses.push("half_day".into());
                } else if r.is_present {
                    statuses.push("present".into());
                }
                if r.has_early {
                    statuses.push("early_leave".into());
                }
                if r.has_open {
                    statuses.push("open".into());
                }
            }
        }
        if leave.is_some() && rec.is_none_or(|r| r.is_absent) {
            statuses.push("leave".into());
        }
        if holiday.is_some() {
            statuses.push("holiday".into());
        }
        if is_rest && !statuses.iter().any(|s| s == "leave") {
            statuses.push("rest".into());
        }

        let show_times =
            rec.is_some_and(|r| !(r.is_absent && !r.is_late && !r.is_present && !r.is_half));
        days.push(MonthlyDay {
            date: d,
            weekday,
            shift_source: shift_source.into(),
            shift_start,
            shift_end,
            check_in: rec
                .filter(|_| show_times)
                .map(|r| hm(crate::core::timezone::local_naive_date_time(r.first_in, &zone).1)),
            check_out: rec
                .filter(|_| show_times)
                .and_then(|r| r.last_out)
                .map(|t| hm(crate::core::timezone::local_naive_date_time(t, &zone).1)),
            hours_worked: rec.filter(|_| show_times).and_then(|r| r.hours),
            overtime_hours: rec.filter(|_| show_times).and_then(|r| r.ot),
            early_leave_minutes: rec.and_then(|r| r.early_minutes),
            statuses,
            leave_type: leave.map(|l| l.name.clone()),
            holiday_name: holiday.map(|h| h.name.clone()),
        });
        d += Duration::days(1);
    }

    let summary = get_attendance_summary(
        pool,
        company_id,
        &AttendanceSummaryQuery {
            date_from: start,
            date_to: end,
            employee_id: Some(employee_id),
            department: None,
        },
    )
    .await?;
    let s = summary.into_iter().find(|i| i.employee_id == employee_id);
    let totals = match s {
        Some(AttendanceSummaryItem {
            present_days,
            late_days,
            absent_days,
            half_days,
            total_hours,
            overtime_hours,
            unchecked_out_days,
            early_leave_days,
            auto_closed_days,
            ..
        }) => MonthlyTotals {
            days_worked: present_days + late_days + half_days,
            present_days,
            late_days,
            half_days,
            absent_days,
            early_leave_days,
            unchecked_out_days,
            auto_closed_days,
            total_hours,
            overtime_hours,
        },
        None => MonthlyTotals {
            days_worked: 0,
            present_days: 0,
            late_days: 0,
            half_days: 0,
            absent_days: 0,
            early_leave_days: 0,
            unchecked_out_days: 0,
            auto_closed_days: 0,
            total_hours: Decimal::ZERO,
            overtime_hours: Decimal::ZERO,
        },
    };

    Ok(MonthlyAttendance {
        employee_id,
        employee_number: emp.employee_number,
        full_name: emp.full_name,
        department: emp.department,
        month: month_label,
        timezone: tz,
        days,
        totals,
    })
}

pub async fn monthly_attendance_xlsx(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    month: Option<&str>,
) -> AppResult<(String, Vec<u8>)> {
    let m = monthly_attendance(pool, company_id, employee_id, month).await?;
    let bytes = write_xlsx(&m)?;
    let safe: String = m
        .employee_number
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok((format!("attendance-{safe}-{}.xlsx", m.month), bytes))
}

fn status_text(s: &str) -> &'static str {
    match s {
        "present" => "Present",
        "late" => "Late",
        "half_day" => "Half day",
        "early_leave" => "Early leave",
        "absent" => "Absent",
        "rest" => "Rest day",
        "leave" => "Leave",
        "holiday" => "Holiday",
        "auto_closed" => "Auto-closed (needs review)",
        "open" => "Not checked out",
        _ => "",
    }
}

fn shift_text(d: &MonthlyDay) -> String {
    let times = match (&d.shift_start, &d.shift_end) {
        (Some(a), Some(b)) => format!(" {a}-{b}"),
        _ => String::new(),
    };
    let src = match d.shift_source.as_str() {
        "dated" => "Dated shift",
        "weekly" => "Weekly shift",
        "rest" => "Rest day",
        "open" => "Open shift",
        "company_rest" => "Company rest day",
        _ => "Company default",
    };
    format!("{src}{times}")
}

fn write_xlsx(m: &MonthlyAttendance) -> AppResult<Vec<u8>> {
    use rust_xlsxwriter::{Format, Workbook};
    let err = |e: rust_xlsxwriter::XlsxError| AppError::Internal(format!("Excel error: {e}"));
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Monthly attendance").map_err(err)?;
    let bold = Format::new().set_bold();
    let title = format!("{} ({}) — {}", m.full_name, m.employee_number, m.month);
    ws.write_string_with_format(0, 0, &title, &bold)
        .map_err(err)?;
    let headers = [
        "Date",
        "Weekday",
        "Shift",
        "Check In",
        "Check Out",
        "Hours Worked",
        "Overtime Hours",
        "Status",
        "Notes",
    ];
    for (c, h) in headers.iter().enumerate() {
        ws.write_string_with_format(2, c as u16, *h, &bold)
            .map_err(err)?;
    }
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    for (i, d) in m.days.iter().enumerate() {
        let r = 3 + i as u32;
        ws.write_string(r, 0, d.date.to_string()).map_err(err)?;
        ws.write_string(r, 1, weekdays[usize::from(d.weekday)])
            .map_err(err)?;
        ws.write_string(r, 2, shift_text(d)).map_err(err)?;
        ws.write_string(r, 3, d.check_in.as_deref().unwrap_or(""))
            .map_err(err)?;
        ws.write_string(r, 4, d.check_out.as_deref().unwrap_or(""))
            .map_err(err)?;
        if let Some(h) = d.hours_worked {
            ws.write_number(r, 5, decimal_f64(h)).map_err(err)?;
        }
        if let Some(h) = d.overtime_hours {
            ws.write_number(r, 6, decimal_f64(h)).map_err(err)?;
        }
        let st = d
            .statuses
            .iter()
            .map(|s| status_text(s))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        ws.write_string(r, 7, &st).map_err(err)?;
        let mut notes = Vec::new();
        if let Some(l) = &d.leave_type {
            notes.push(l.clone());
        }
        if let Some(h) = &d.holiday_name {
            notes.push(h.clone());
        }
        ws.write_string(
            r,
            8,
            crate::services::csv_helpers::neutralize_formula(&notes.join("; ")),
        )
        .map_err(err)?;
    }
    let base = 4 + m.days.len() as u32;
    let t = &m.totals;
    let rows: [(&str, String); 7] = [
        ("Days worked", t.days_worked.to_string()),
        ("Total hours", t.total_hours.round_dp(2).to_string()),
        ("Overtime hours", t.overtime_hours.round_dp(2).to_string()),
        ("Late", t.late_days.to_string()),
        ("Early leave", t.early_leave_days.to_string()),
        ("Absent", t.absent_days.to_string()),
        ("Auto-closed (needs review)", t.auto_closed_days.to_string()),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        ws.write_string_with_format(base + i as u32, 0, *k, &bold)
            .map_err(err)?;
        ws.write_string(base + i as u32, 1, v).map_err(err)?;
    }
    for (c, w) in [12.0, 9.0, 26.0, 10.0, 10.0, 13.0, 15.0, 34.0, 24.0]
        .iter()
        .enumerate()
    {
        ws.set_column_width(c as u16, *w).map_err(err)?;
    }
    wb.save_to_buffer().map_err(err)
}

fn decimal_f64(d: Decimal) -> f64 {
    use std::str::FromStr;
    f64::from_str(&d.to_string()).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_month_and_defaults_to_current() {
        let today = Date::from_calendar_date(2027, Month::January, 1).unwrap();
        let (s, e, l) = parse_month(None, today).unwrap();
        assert_eq!(l, "2027-01");
        assert_eq!(s.day(), 1);
        assert_eq!(e.day(), 31);
        let (_, e, l) = parse_month(Some("2028-02"), today).unwrap();
        assert_eq!(l, "2028-02");
        assert_eq!(e.day(), 29);
        assert!(parse_month(Some("2027-13"), today).is_err());
        assert!(parse_month(Some("Jan"), today).is_err());
    }
}
