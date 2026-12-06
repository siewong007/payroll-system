//! Read models for the admin dashboard: the most-recent payroll run, this
//! year's employer-cost totals, and the active head-count per department.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use time::Date;

use crate::core::error::AppResult;
use crate::models::dashboard::{
    AttendanceExceptionTotals, DepartmentCountRow, EndingProbationAlertRow,
    ExpiringDocumentAlertRow, LastPayrollRow, PendingApprovalCounts, YtdEmployerTotals,
};

/// Combined last committed payroll run + YTD employer-cost totals in one table scan.
pub async fn payroll_summary_for_dashboard(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<(Option<LastPayrollRow>, YtdEmployerTotals)> {
    let row = sqlx::query!(
        r#"WITH runs AS (
               SELECT period_year, period_month, total_net, total_gross,
                      total_epf_employer, total_socso_employer, total_eis_employer,
                      employee_count
               FROM payroll_runs
               WHERE company_id = $1 AND status IN ('approved', 'paid')
           ),
           latest AS (
               SELECT
                   period_year::text || '-' || LPAD(period_month::text, 2, '0') AS period,
                   COALESCE(SUM(total_net), 0)::BIGINT AS total_net,
                   COALESCE(SUM(total_gross), 0)::BIGINT AS total_gross,
                   COALESCE(SUM(employee_count), 0)::INT4 AS employee_count
               FROM runs
               GROUP BY period_year, period_month
               ORDER BY period_year DESC, period_month DESC
               LIMIT 1
           ),
           ytd AS (
               SELECT
                   COALESCE(SUM(total_gross), 0)::BIGINT AS ytd_total_gross,
                   COALESCE(SUM(total_epf_employer), 0)::BIGINT AS ytd_total_epf_employer,
                   COALESCE(SUM(total_socso_employer), 0)::BIGINT AS ytd_total_socso_employer,
                   COALESCE(SUM(total_eis_employer), 0)::BIGINT AS ytd_total_eis_employer
               FROM runs
               WHERE period_year = $2
           )
           SELECT l.period AS "period?",
                  l.total_net AS "last_total_net?",
                  l.total_gross AS "last_total_gross?",
                  l.employee_count AS "last_employee_count?",
                  y.ytd_total_gross AS "ytd_total_gross!",
                  y.ytd_total_epf_employer AS "ytd_total_epf_employer!",
                  y.ytd_total_socso_employer AS "ytd_total_socso_employer!",
                  y.ytd_total_eis_employer AS "ytd_total_eis_employer!"
           FROM ytd y
           LEFT JOIN latest l ON TRUE"#,
        company_id,
        year,
    )
    .fetch_one(executor)
    .await?;

    let last = row.period.map(|period| LastPayrollRow {
        period,
        total_net: row.last_total_net.unwrap_or(0),
        total_gross: row.last_total_gross.unwrap_or(0),
        employee_count: row.last_employee_count.unwrap_or(0),
    });
    let ytd = YtdEmployerTotals {
        total_gross: row.ytd_total_gross,
        total_epf_employer: row.ytd_total_epf_employer,
        total_socso_employer: row.ytd_total_socso_employer,
        total_eis_employer: row.ytd_total_eis_employer,
    };
    Ok((last, ytd))
}

/// Attendance exceptions for one company over a local-date window, as a single
/// pass of `FILTER` aggregates.
///
/// `date_from`/`date_to` are inclusive local dates in `tz`. The bounds are
/// applied to the raw `check_in_at timestamptz` rather than wrapping the column
/// in `AT TIME ZONE`, so the `(company_id, check_in_at)` index still serves the
/// query — the same sargability rule the attendance reads follow.
pub async fn attendance_exception_totals(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tz: &str,
    date_from: Date,
    date_to: Date,
) -> AppResult<AttendanceExceptionTotals> {
    let totals = sqlx::query_as!(
        AttendanceExceptionTotals,
        r#"SELECT
            COUNT(*) FILTER (WHERE ar.status = 'late')             AS "late_count!",
            COUNT(*) FILTER (WHERE ar.status = 'absent')           AS "absent_count!",
            COUNT(*) FILTER (WHERE ar.check_out_at IS NULL
                             AND ar.status <> 'absent')            AS "open_session_count!",
            COUNT(*) FILTER (WHERE ar.is_outside_geofence)         AS "outside_geofence_count!",
            COUNT(*) FILTER (WHERE ar.method = 'manual')           AS "manual_entry_count!"
        FROM attendance_records ar
        WHERE ar.company_id = $1
          AND ar.check_in_at >= ($2::date)::timestamp AT TIME ZONE $4
          AND ar.check_in_at <  ($3::date + 1)::timestamp AT TIME ZONE $4"#,
        company_id,
        date_from,
        date_to,
        tz,
    )
    .fetch_one(executor)
    .await?;
    Ok(totals)
}

/// Depth of each approval queue. Deliberately unbounded by date: a request left
/// pending for months is exactly what a rolling window would hide.
pub async fn pending_approval_counts(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<PendingApprovalCounts> {
    let counts = sqlx::query_as!(
        PendingApprovalCounts,
        r#"SELECT
            (SELECT COUNT(*) FROM leave_requests lr
              JOIN employees e ON e.id = lr.employee_id AND e.archived_at IS NULL
              WHERE lr.company_id = $1 AND lr.status = 'pending')   AS "pending_leave!",
            (SELECT COUNT(*) FROM claims c
              JOIN employees e ON e.id = c.employee_id AND e.archived_at IS NULL
              WHERE c.company_id = $1 AND c.status = 'pending')     AS "pending_claims!",
            (SELECT COUNT(*) FROM overtime_applications oa
              JOIN employees e ON e.id = oa.employee_id AND e.archived_at IS NULL
              WHERE oa.company_id = $1 AND oa.status = 'pending')   AS "pending_overtime!""#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(counts)
}

/// Active (non-deleted) head-count per department, busiest first.
pub async fn department_counts(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<DepartmentCountRow>> {
    let rows = sqlx::query_as!(
        DepartmentCountRow,
        r#"SELECT department, COUNT(*) AS "count!"
        FROM employees
        WHERE company_id = $1 AND is_active = TRUE AND deleted_at IS NULL
          AND archived_at IS NULL
        GROUP BY department ORDER BY COUNT(*) DESC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Total (non-deleted) and active employee headcounts in a single scan.
pub async fn employee_headcount(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<(i64, i64)> {
    let counts = sqlx::query_as::<_, (i64, i64)>(
        r#"SELECT
            COUNT(*),
            COUNT(*) FILTER (WHERE is_active = TRUE)
        FROM employees
        WHERE company_id = $1 AND deleted_at IS NULL AND archived_at IS NULL"#,
    )
    .bind(company_id)
    .fetch_one(executor)
    .await?;
    Ok(counts)
}

/// Single-pass employee headcounts and active department breakdown.
pub async fn employee_department_summary(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<(i64, i64, Vec<DepartmentCountRow>)> {
    let rows = sqlx::query!(
        r#"WITH base AS (
            SELECT department, is_active
            FROM employees
            WHERE company_id = $1 AND deleted_at IS NULL AND archived_at IS NULL
        ),
        totals AS (
            SELECT COUNT(*) AS total_employees,
                   COUNT(*) FILTER (WHERE is_active IS TRUE) AS active_employees
            FROM base
        ),
        depts AS (
            SELECT department, COUNT(*) AS dept_count
            FROM base
            WHERE is_active IS TRUE
            GROUP BY department
        )
        SELECT t.total_employees AS "total_employees!",
               t.active_employees AS "active_employees!",
               d.department AS "department?",
               d.dept_count AS "dept_count?"
        FROM totals t
        LEFT JOIN depts d ON TRUE
        ORDER BY d.dept_count DESC NULLS LAST"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;

    let total = rows.first().map_or(0, |r| r.total_employees);
    let active = rows.first().map_or(0, |r| r.active_employees);
    let depts = rows
        .into_iter()
        .filter_map(|r| {
            r.dept_count.map(|count| DepartmentCountRow {
                department: r.department,
                count,
            })
        })
        .collect();
    Ok((total, active, depts))
}

/// Active unconfirmed employees whose probation ends on or before `cutoff_date`.
pub async fn ending_probations(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    cutoff_date: Date,
    hide_archived: bool,
) -> AppResult<Vec<EndingProbationAlertRow>> {
    let rows = sqlx::query_as!(
        EndingProbationAlertRow,
        r#"SELECT
            id AS "employee_id!",
            employee_number,
            full_name,
            department,
            designation,
            date_joined,
            probation_end AS "probation_end!"
        FROM employees
        WHERE company_id = $1
          AND deleted_at IS NULL
          AND is_active IS TRUE
          AND confirmation_date IS NULL
          AND date_resigned IS NULL
          AND probation_end IS NOT NULL
          AND probation_end <= $2
          AND ($3::bool IS NOT TRUE OR archived_at IS NULL)
        ORDER BY probation_end ASC, full_name ASC
        LIMIT 25"#,
        company_id,
        cutoff_date,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Non-archived, non-deleted documents with an expiry date on or before `cutoff_date`.
pub async fn expiring_document_alerts(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    cutoff_date: Date,
    include_confidential: bool,
    hide_archived: bool,
) -> AppResult<Vec<ExpiringDocumentAlertRow>> {
    let rows = sqlx::query_as!(
        ExpiringDocumentAlertRow,
        r#"SELECT
            d.id,
            d.employee_id,
            CASE WHEN e.id IS NOT NULL THEN e.full_name END AS "employee_name?",
            d.title,
            dc.name AS "category?",
            d.expiry_date AS "expiry_date!"
        FROM documents d
        LEFT JOIN employees e ON e.id = d.employee_id
        LEFT JOIN document_categories dc ON dc.id = d.category_id
        WHERE d.company_id = $1
          AND d.deleted_at IS NULL
          AND d.expiry_date IS NOT NULL
          AND d.expiry_date <= $2
          AND d.status::text <> 'archived'
          AND ($3::bool OR d.is_confidential IS NOT TRUE)
          AND (e.id IS NULL OR (e.deleted_at IS NULL AND e.is_active = TRUE))
          AND ($4::bool IS NOT TRUE OR e.id IS NULL OR e.archived_at IS NULL)
        ORDER BY d.expiry_date ASC, d.title ASC
        LIMIT 25"#,
        company_id,
        cutoff_date,
        include_confidential,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
