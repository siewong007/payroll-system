//! Read models for the admin reports (payroll summary, department breakdown,
//! leave, claims, statutory) and the report-period pickers. Each query is a
//! cross-table aggregation that belongs to no single table.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::report::{
    ClaimsReportRow, DepartmentPayrollRow, LeaveReportRow, PayrollPeriodRow, PayrollSummaryRow,
    StatutoryReportRow,
};

/// Per-period payroll totals for a year (approved/paid runs only), aggregated across payroll groups.
pub async fn payroll_summary(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<PayrollSummaryRow>> {
    let rows = sqlx::query_as!(
        PayrollSummaryRow,
        r#"SELECT
            period_year::text || '-' || LPAD(period_month::text, 2, '0') AS "period!",
            COALESCE(SUM(employee_count), 0)::int AS "employee_count!",
            COALESCE(SUM(total_gross), 0)::bigint AS "total_gross!",
            COALESCE(SUM(total_net), 0)::bigint AS "total_net!",
            COALESCE(SUM(total_epf_employee), 0)::bigint AS "total_epf_employee!",
            COALESCE(SUM(total_epf_employer), 0)::bigint AS "total_epf_employer!",
            COALESCE(SUM(total_socso_employee), 0)::bigint AS "total_socso_employee!",
            COALESCE(SUM(total_socso_employer), 0)::bigint AS "total_socso_employer!",
            COALESCE(SUM(total_eis_employee), 0)::bigint AS "total_eis_employee!",
            COALESCE(SUM(total_eis_employer), 0)::bigint AS "total_eis_employer!",
            COALESCE(SUM(total_lindung_24h_employee), 0)::bigint AS "total_lindung_24h_employee!",
            COALESCE(SUM(total_pcb), 0)::bigint AS "total_pcb!",
            COALESCE(SUM(total_cp38), 0)::bigint AS "total_cp38!",
            COALESCE(SUM(total_zakat), 0)::bigint AS "total_zakat!",
            COALESCE(SUM(total_employer_cost), 0)::bigint AS "total_employer_cost!"
        FROM payroll_runs
        WHERE company_id = $1 AND period_year = $2
          AND status IN ('approved', 'paid')
        GROUP BY period_year, period_month
        ORDER BY period_month ASC"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Payroll totals grouped by department for one period (approved/paid runs).
pub async fn payroll_by_department(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<DepartmentPayrollRow>> {
    let rows = sqlx::query_as!(
        DepartmentPayrollRow,
        r#"SELECT
            e.department,
            COUNT(DISTINCT pi.employee_id) AS "employee_count!",
            COALESCE(SUM(pi.gross_salary), 0)::bigint AS "total_gross!",
            COALESCE(SUM(pi.net_salary), 0)::bigint AS "total_net!",
            COALESCE(SUM(pi.employer_cost), 0)::bigint AS "total_employer_cost!"
        FROM payroll_items pi
        JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
        JOIN employees e ON pi.employee_id = e.id
        WHERE pr.company_id = $1 AND pr.period_year = $2 AND pr.period_month = $3
        AND pr.status IN ('approved', 'paid')
        GROUP BY e.department
        ORDER BY COALESCE(SUM(pi.gross_salary), 0) DESC"#,
        company_id,
        year,
        month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Per-employee, per-type leave balances for a year (active employees).
pub async fn leave_report(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<LeaveReportRow>> {
    let rows = sqlx::query_as!(
        LeaveReportRow,
        r#"SELECT
            e.full_name AS employee_name,
            e.employee_number,
            e.department,
            e.gender::text AS "gender?",
            e.marital_status::text AS "marital_status?",
            e.num_children,
            lt.name AS leave_type_name,
            (lb.entitled_days + lb.carried_forward) AS "entitled_days!",
            lb.taken_days,
            lb.pending_days,
            (lb.entitled_days + lb.carried_forward - lb.taken_days - lb.pending_days) AS "balance!"
        FROM leave_balances lb
        JOIN employees e ON lb.employee_id = e.id
        JOIN leave_types lt ON lb.leave_type_id = lt.id
        WHERE e.company_id = $1 AND lb.year = $2
          AND e.is_active = TRUE AND e.deleted_at IS NULL AND e.archived_at IS NULL
          AND lt.is_active = TRUE
        ORDER BY e.full_name, lt.name"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Per-employee claim counts/amounts within a date range, by status.
pub async fn claims_report(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start_date: Date,
    end_date: Date,
) -> AppResult<Vec<ClaimsReportRow>> {
    let rows = sqlx::query_as!(
        ClaimsReportRow,
        r#"SELECT
            e.full_name AS employee_name,
            e.employee_number,
            e.department,
            COUNT(*) AS "total_claims!",
            COALESCE(SUM(c.amount), 0)::bigint AS "total_amount!",
            COUNT(*) FILTER (WHERE c.status IN ('approved', 'processed')) AS "approved_count!",
            COALESCE(SUM(c.amount) FILTER (WHERE c.status IN ('approved', 'processed')), 0)::bigint AS "approved_amount!",
            COUNT(*) FILTER (WHERE c.status = 'pending') AS "pending_count!",
            COALESCE(SUM(c.amount) FILTER (WHERE c.status = 'pending'), 0)::bigint AS "pending_amount!",
            COUNT(*) FILTER (WHERE c.status = 'rejected') AS "rejected_count!"
        FROM claims c
        JOIN employees e ON c.employee_id = e.id
        WHERE c.company_id = $1 AND c.expense_date BETWEEN $2 AND $3
          AND c.status NOT IN ('draft', 'cancelled')
          AND e.archived_at IS NULL
        GROUP BY e.id, e.full_name, e.employee_number, e.department
        ORDER BY COALESCE(SUM(c.amount), 0) DESC"#,
        company_id,
        start_date,
        end_date,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Per-employee statutory contributions for one period (approved/paid runs).
pub async fn statutory_report(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<StatutoryReportRow>> {
    let rows = sqlx::query_as!(
        StatutoryReportRow,
        r#"SELECT
            e.full_name AS employee_name,
            e.employee_number,
            e.ic_number,
            e.epf_number,
            e.socso_number,
            pi.basic_salary,
            pi.gross_salary,
            pi.epf_employee, pi.epf_employer,
            pi.socso_employee, pi.socso_employer,
            pi.eis_employee, pi.eis_employer,
            pi.lindung_24h_employee, pi.pcb_amount, pi.cp38_amount, pi.zakat_amount
        FROM payroll_items pi
        JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
        JOIN employees e ON pi.employee_id = e.id
        WHERE pr.company_id = $1 AND pr.period_year = $2 AND pr.period_month = $3
        AND pr.status IN ('approved', 'paid')
        ORDER BY e.employee_number"#,
        company_id,
        year,
        month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Distinct (year, month) pairs that have an approved/paid run, ascending.
pub async fn distinct_payroll_periods(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollPeriodRow>> {
    let rows = sqlx::query_as!(
        PayrollPeriodRow,
        r#"SELECT DISTINCT period_year, period_month
        FROM payroll_runs
        WHERE company_id = $1
        AND status IN ('approved', 'paid')
        ORDER BY period_year ASC, period_month ASC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Distinct years that have any leave-balance row, ascending.
pub async fn distinct_leave_years(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<i32>> {
    let years = sqlx::query_scalar!(
        r#"SELECT DISTINCT lb.year
        FROM leave_balances lb
        JOIN employees e ON lb.employee_id = e.id
        WHERE e.company_id = $1
        ORDER BY lb.year ASC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(years)
}

/// Distinct years that have any claim, ascending.
pub async fn distinct_claims_years(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<i32>> {
    let years = sqlx::query_scalar!(
        r#"SELECT DISTINCT EXTRACT(YEAR FROM expense_date)::INT AS "year!"
        FROM claims
        WHERE company_id = $1
        ORDER BY EXTRACT(YEAR FROM expense_date)::INT ASC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(years)
}
