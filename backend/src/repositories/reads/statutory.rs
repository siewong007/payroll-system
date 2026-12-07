//! Read model for statutory exports (EPF/SOCSO/EIS/PCB files): per-employee
//! contribution rows for an approved/paid period, plus the employer's statutory codes.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::statutory::{CompanyStatutoryInfo, FormERow, StatutoryRow};

pub async fn company_statutory_info(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<CompanyStatutoryInfo> {
    let company = sqlx::query_as!(
        CompanyStatutoryInfo,
        "SELECT name, epf_number, socso_code, eis_code, tax_number FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(company)
}

/// Per-employee statutory contribution rows for an approved/paid statutory
/// contribution month (`contribution_year`, `contribution_month`).
pub async fn statutory_rows(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    contribution_year: i32,
    contribution_month: i32,
) -> AppResult<Vec<StatutoryRow>> {
    let rows = sqlx::query_as!(
        StatutoryRow,
        r#"SELECT
            e.id AS employee_id, e.employee_number, e.full_name AS employee_name,
            e.residency_status::text AS "residency_status!",
            e.ic_number, e.passport_number,
            e.tax_identification_number, e.epf_number, e.socso_number, e.eis_number,
            COALESCE(SUM(pi.gross_salary), 0)::bigint AS "gross_salary!",
            COALESCE(SUM(pi.total_overtime), 0)::bigint AS "total_overtime!",
            COALESCE(SUM(pi.unpaid_leave_deduction), 0)::bigint AS "unpaid_leave_deduction!",
            SUM(COALESCE(pi.epf_wage, GREATEST(pi.gross_salary - pi.total_overtime - pi.unpaid_leave_deduction, 0)))::bigint AS epf_wage,
            SUM(COALESCE(pi.socso_wage, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)))::bigint AS socso_wage,
            SUM(COALESCE(pi.eis_wage, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)))::bigint AS eis_wage,
            SUM(COALESCE(pi.hrdf_wage, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)))::bigint AS hrdf_wage,
            COALESCE(SUM(pi.hrdf_levy), 0)::bigint AS "hrdf_levy!",
            COALESCE(SUM(pi.epf_employee), 0)::bigint AS "epf_employee!",
            COALESCE(SUM(pi.epf_employer), 0)::bigint AS "epf_employer!",
            COALESCE(SUM(pi.socso_employee), 0)::bigint AS "socso_employee!",
            COALESCE(SUM(pi.socso_employer), 0)::bigint AS "socso_employer!",
            COALESCE(SUM(pi.eis_employee), 0)::bigint AS "eis_employee!",
            COALESCE(SUM(pi.eis_employer), 0)::bigint AS "eis_employer!",
            COALESCE(SUM(pi.lindung_24h_employee), 0)::bigint AS "lindung_24h_employee!",
            COALESCE(SUM(pi.pcb_amount), 0)::bigint AS "pcb_amount!",
            COALESCE(SUM(pi.cp38_amount), 0)::bigint AS "cp38_amount!"
        FROM payroll_items pi
        JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
        JOIN employees e ON pi.employee_id = e.id
        WHERE pr.company_id = $1
          AND pr.contribution_year = $2
          AND pr.contribution_month = $3
          AND pr.status IN ('approved', 'paid')
        GROUP BY e.id, e.employee_number, e.full_name, e.residency_status,
                 e.ic_number, e.passport_number, e.tax_identification_number,
                 e.epf_number, e.socso_number, e.eis_number
        ORDER BY e.employee_number"#,
        company_id,
        contribution_year,
        contribution_month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Combined Form E / CP8D annual remuneration rows for `tax_year` merging
/// reconciled opening balances with committed (`approved`/`paid`) runs.
pub async fn form_e_rows(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tax_year: i32,
) -> AppResult<Vec<FormERow>> {
    let rows = sqlx::query_as!(
        FormERow,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'
           ),
           payroll_agg AS (
               SELECT
                   pi.employee_id,
                   SUM(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)))::bigint AS gross_remuneration,
                   SUM(pi.epf_employee)::bigint AS epf_employee,
                   SUM(pi.pcb_amount)::bigint AS pcb_amount,
                   SUM(pi.cp38_amount)::bigint AS cp38_amount,
                   SUM(pi.zakat_amount)::bigint AS zakat_amount,
                   COUNT(DISTINCT (pr.period_year, pr.period_month))::int AS months_worked
               FROM payroll_items pi
               JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
               LEFT JOIN active_opening ao ON TRUE
               WHERE pr.company_id = $1
                 AND pr.tax_year = $2
                 AND pr.status IN ('approved', 'paid')
                 AND (ao.as_of_month IS NULL OR pr.period_year > $2 OR (pr.period_year = $2 AND pr.period_month > ao.as_of_month))
               GROUP BY pi.employee_id
           ),
           opening_agg AS (
               SELECT
                   eob.employee_id,
                   eob.taxable_gross_ytd::bigint AS gross_remuneration,
                   eob.epf_employee_ytd::bigint AS epf_employee,
                   eob.pcb_ytd::bigint AS pcb_amount,
                   eob.cp38_ytd::bigint AS cp38_amount,
                   eob.zakat_ytd::bigint AS zakat_amount,
                   eob.months_worked::int AS months_worked
               FROM employee_opening_balances eob
               JOIN active_opening ao ON ao.id = eob.batch_id
               WHERE eob.company_id = $1 AND eob.tax_year = $2
           ),
           combined AS (
               SELECT * FROM payroll_agg
               UNION ALL
               SELECT * FROM opening_agg
           )
           SELECT
               c.employee_id AS "employee_id!",
               e.employee_number AS "employee_number!",
               e.full_name AS "employee_name!",
               e.ic_number,
               e.passport_number,
               e.tax_identification_number,
               COALESCE(SUM(c.gross_remuneration), 0)::bigint AS "gross_remuneration!",
               COALESCE(SUM(c.epf_employee), 0)::bigint AS "epf_employee!",
               COALESCE(SUM(c.pcb_amount), 0)::bigint AS "pcb_amount!",
               COALESCE(SUM(c.cp38_amount), 0)::bigint AS "cp38_amount!",
               COALESCE(SUM(c.zakat_amount), 0)::bigint AS "zakat_amount!",
               LEAST(12, COALESCE(SUM(c.months_worked), 0))::int AS "months_worked!"
           FROM combined c
           JOIN employees e ON e.id = c.employee_id
           WHERE e.company_id = $1
           GROUP BY c.employee_id, e.employee_number, e.full_name, e.ic_number, e.passport_number, e.tax_identification_number
           ORDER BY e.employee_number"#,
        company_id,
        tax_year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub struct CompanyHrdfInfo {
    pub hrdf_enabled: Option<bool>,
    pub hrdf_number: Option<String>,
}

pub async fn company_hrdf_info(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<CompanyHrdfInfo> {
    let info = sqlx::query_as!(
        CompanyHrdfInfo,
        "SELECT hrdf_enabled, hrdf_number FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(info)
}

#[derive(Debug, sqlx::FromRow)]
pub struct HrdfWageRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub ic_number: Option<String>,
    pub gross_salary: i64,
    pub unpaid_leave_deduction: i64,
    pub hrdf_wage: Option<i64>,
    pub hrdf_levy: i64,
}

pub async fn hrdf_liable_rows(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    contribution_year: i32,
    contribution_month: i32,
) -> AppResult<Vec<HrdfWageRow>> {
    let rows = sqlx::query_as!(
        HrdfWageRow,
        r#"SELECT e.id AS employee_id,
                  e.employee_number,
                  e.full_name AS employee_name,
                  e.ic_number,
                  COALESCE(SUM(pi.gross_salary), 0)::bigint AS "gross_salary!",
                  COALESCE(SUM(pi.unpaid_leave_deduction), 0)::bigint AS "unpaid_leave_deduction!",
                  CASE WHEN BOOL_AND(pi.hrdf_wage IS NOT NULL) THEN SUM(pi.hrdf_wage)::bigint ELSE NULL END AS hrdf_wage,
                  COALESCE(SUM(pi.hrdf_levy), 0)::bigint AS "hrdf_levy!"
           FROM payroll_items pi
           JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
           JOIN employees e ON pi.employee_id = e.id
           WHERE pr.company_id = $1
             AND pr.contribution_year = $2
             AND pr.contribution_month = $3
             AND pr.status IN ('approved', 'paid')
             AND e.residency_status::text = 'citizen'
             AND COALESCE(e.hrdf_contribution, TRUE) = TRUE
           GROUP BY e.id, e.employee_number, e.full_name, e.ic_number
           ORDER BY e.employee_number"#,
        company_id,
        contribution_year,
        contribution_month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn hrdf_liable_rows_for_run(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
) -> AppResult<Vec<HrdfWageRow>> {
    let rows = sqlx::query_as!(
        HrdfWageRow,
        r#"SELECT e.id AS employee_id,
                  e.employee_number,
                  e.full_name AS employee_name,
                  e.ic_number,
                  pi.gross_salary,
                  pi.unpaid_leave_deduction,
                  pi.hrdf_wage,
                  pi.hrdf_levy
           FROM payroll_items pi
           JOIN employees e ON pi.employee_id = e.id
           WHERE pi.payroll_run_id = $1
             AND e.residency_status::text = 'citizen'
             AND COALESCE(e.hrdf_contribution, TRUE) = TRUE
           ORDER BY e.employee_number"#,
        run_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
