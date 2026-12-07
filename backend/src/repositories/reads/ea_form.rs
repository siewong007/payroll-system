//! Read model for EA-form (annual remuneration statement) generation: YTD
//! aggregations over payroll_items plus employee/company details.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::ea_form::{
    EaBoxTotals, EaCompanyRow, EaEmployeeBatchRow, EaEmployeeRow, EaEmployeeSummary, EaYtdTotals,
    EaYtdTotalsBatchRow,
};

/// Per-employee YTD gross + months-worked for the EA employee picker.
/// Combines reconciled Jan-Nov opening balances with approved/paid payroll runs
/// in the same `tax_year`, so mid-year leavers and full-year migrated staff both
/// appear with full 12-month totals.
pub async fn list_employee_summaries(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<EaEmployeeSummary>> {
    let rows = sqlx::query_as!(
        EaEmployeeSummary,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'
           ),
           payroll_agg AS (
               SELECT
                   pi.employee_id,
                   SUM(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)))::bigint AS ytd_gross,
                   COUNT(DISTINCT (pr.period_year, pr.period_month))::bigint AS months_worked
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
                   eob.taxable_gross_ytd::bigint AS ytd_gross,
                   eob.months_worked::bigint AS months_worked
               FROM employee_opening_balances eob
               JOIN active_opening ao ON ao.id = eob.batch_id
               WHERE eob.company_id = $1 AND eob.tax_year = $2
           ),
           combined AS (
               SELECT employee_id, ytd_gross, months_worked FROM payroll_agg
               UNION ALL
               SELECT employee_id, ytd_gross, months_worked FROM opening_agg
           )
           SELECT
               c.employee_id AS "employee_id!",
               e.full_name AS "employee_name!",
               e.employee_number AS "employee_number!",
               e.ic_number,
               COALESCE(SUM(c.ytd_gross), 0)::bigint AS "ytd_gross!",
               LEAST(12, COALESCE(SUM(c.months_worked), 0))::bigint AS "months_worked!"
           FROM combined c
           JOIN employees e ON c.employee_id = e.id
           WHERE e.company_id = $1
           GROUP BY c.employee_id, e.full_name, e.employee_number, e.ic_number
           ORDER BY e.employee_number"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Distinct tax years (descending) where an employee has approved/paid payroll
/// runs or a reconciled opening balance batch in the company.
pub async fn list_years_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<i32>> {
    let years = sqlx::query_scalar!(
        r#"SELECT DISTINCT tax_year AS "tax_year!"
           FROM (
               SELECT pr.tax_year
               FROM payroll_items pi
               JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
               WHERE pi.employee_id = $1
                 AND pr.company_id = $2
                 AND pr.status IN ('approved', 'paid')
               UNION
               SELECT eob.tax_year
               FROM employee_opening_balances eob
               JOIN payroll_opening_balance_batches pob ON pob.id = eob.batch_id
               WHERE eob.employee_id = $1
                 AND eob.company_id = $2
                 AND pob.company_id = $2
                 AND pob.status = 'reconciled'
           ) years
           ORDER BY tax_year DESC"#,
        employee_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(years)
}

pub async fn company_for_ea(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<EaCompanyRow> {
    let company = sqlx::query_as!(
        EaCompanyRow,
        "SELECT name, registration_number, tax_number, epf_number, address_line1, address_line2, city, state, postcode FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(company)
}

pub async fn employee_for_ea(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<EaEmployeeRow>> {
    let emp = sqlx::query_as!(
        EaEmployeeRow,
        r#"SELECT full_name, employee_number, ic_number, tax_identification_number,
            epf_number, socso_number, address_line1, address_line2, city, state, postcode,
            date_joined, date_resigned, designation, num_children, bik_monthly_sen, vola_monthly_sen
        FROM employees WHERE id = $1 AND company_id = $2"#,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(emp)
}

/// YTD employment-income and statutory totals for one employee in a tax year.
pub async fn ytd_totals(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    year: i32,
) -> AppResult<EaYtdTotals> {
    let agg = sqlx::query_as!(
        EaYtdTotals,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $2 AND tax_year = $3 AND status = 'reconciled'
           ),
           payroll_agg AS (
               SELECT
                   COALESCE(SUM(pi.basic_salary), 0)::bigint AS ytd_basic,
                   COALESCE(SUM(pi.total_allowances), 0)::bigint AS ytd_allowances,
                   COALESCE(SUM(pi.total_bonus), 0)::bigint AS ytd_bonus,
                   COALESCE(SUM(pi.total_commission), 0)::bigint AS ytd_commission,
                   COALESCE(SUM(pi.total_overtime), 0)::bigint AS ytd_overtime,
                   COALESCE(SUM(pi.unpaid_leave_deduction), 0)::bigint AS ytd_unpaid_leave,
                   COALESCE(SUM(GREATEST(pi.gross_salary - pi.unpaid_leave_deduction - GREATEST(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)) - CASE WHEN pr.run_type IN ('regular', 'final_settlement') THEN COALESCE(e.bik_monthly_sen, 0) + COALESCE(e.vola_monthly_sen, 0) ELSE 0 END, 0), 0)), 0)::bigint AS ytd_non_taxable,
                   COALESCE(SUM(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0))), 0)::bigint AS ytd_gross,
                   COALESCE(SUM(pi.epf_employee), 0)::bigint AS ytd_epf_employee,
                   COALESCE(SUM(pi.socso_employee), 0)::bigint AS ytd_socso_employee,
                   COALESCE(SUM(pi.eis_employee), 0)::bigint AS ytd_eis_employee,
                   COALESCE(SUM(pi.lindung_24h_employee), 0)::bigint AS ytd_lindung_24h_employee,
                   COALESCE(SUM(pi.pcb_amount), 0)::bigint AS ytd_pcb,
                   COALESCE(SUM(pi.cp38_amount), 0)::bigint AS ytd_cp38,
                   COALESCE(SUM(pi.zakat_amount), 0)::bigint AS ytd_zakat,
                   COUNT(DISTINCT (pr.period_year, pr.period_month))::bigint AS months_worked,
                   COUNT(DISTINCT (pr.period_year, pr.period_month)) FILTER (WHERE pr.run_type IN ('regular', 'final_settlement'))::bigint AS regular_months_worked
               FROM payroll_items pi
               JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
               JOIN employees e ON e.id = pi.employee_id
               LEFT JOIN active_opening ao ON TRUE
               WHERE pi.employee_id = $1
                 AND pr.company_id = $2
                 AND pr.tax_year = $3
                 AND pr.status IN ('approved', 'paid')
                 AND (ao.as_of_month IS NULL OR pr.period_year > $3 OR (pr.period_year = $3 AND pr.period_month > ao.as_of_month))
           ),
           opening_agg AS (
               SELECT
                   COALESCE(SUM(eob.basic_ytd), 0)::bigint AS ytd_basic,
                   COALESCE(SUM(eob.allowances_ytd), 0)::bigint AS ytd_allowances,
                   COALESCE(SUM(eob.bonus_ytd), 0)::bigint AS ytd_bonus,
                   COALESCE(SUM(eob.commission_ytd), 0)::bigint AS ytd_commission,
                   COALESCE(SUM(eob.overtime_ytd), 0)::bigint AS ytd_overtime,
                   COALESCE(SUM(eob.unpaid_leave_ytd), 0)::bigint AS ytd_unpaid_leave,
                   COALESCE(SUM(eob.non_taxable_ytd), 0)::bigint AS ytd_non_taxable,
                   COALESCE(SUM(eob.taxable_gross_ytd), 0)::bigint AS ytd_gross,
                   COALESCE(SUM(eob.epf_employee_ytd), 0)::bigint AS ytd_epf_employee,
                   COALESCE(SUM(eob.socso_employee_ytd), 0)::bigint AS ytd_socso_employee,
                   COALESCE(SUM(eob.eis_employee_ytd), 0)::bigint AS ytd_eis_employee,
                   COALESCE(SUM(eob.lindung_24h_employee_ytd), 0)::bigint AS ytd_lindung_24h_employee,
                   COALESCE(SUM(eob.pcb_ytd), 0)::bigint AS ytd_pcb,
                   COALESCE(SUM(eob.cp38_ytd), 0)::bigint AS ytd_cp38,
                   COALESCE(SUM(eob.zakat_ytd), 0)::bigint AS ytd_zakat,
                   COALESCE(SUM(eob.months_worked), 0)::bigint AS months_worked,
                   COALESCE(SUM(eob.months_worked), 0)::bigint AS regular_months_worked
               FROM employee_opening_balances eob
               JOIN active_opening ao ON ao.id = eob.batch_id
               WHERE eob.employee_id = $1 AND eob.company_id = $2 AND eob.tax_year = $3
           ),
           combined AS (
               SELECT * FROM payroll_agg
               UNION ALL
               SELECT * FROM opening_agg
           )
           SELECT
               COALESCE(SUM(ytd_basic), 0)::bigint AS "ytd_basic!",
               COALESCE(SUM(ytd_allowances), 0)::bigint AS "ytd_allowances!",
               COALESCE(SUM(ytd_bonus), 0)::bigint AS "ytd_bonus!",
               COALESCE(SUM(ytd_commission), 0)::bigint AS "ytd_commission!",
               COALESCE(SUM(ytd_overtime), 0)::bigint AS "ytd_overtime!",
               COALESCE(SUM(ytd_unpaid_leave), 0)::bigint AS "ytd_unpaid_leave!",
               COALESCE(SUM(ytd_non_taxable), 0)::bigint AS "ytd_non_taxable!",
               COALESCE(SUM(ytd_gross), 0)::bigint AS "ytd_gross!",
               COALESCE(SUM(ytd_epf_employee), 0)::bigint AS "ytd_epf_employee!",
               COALESCE(SUM(ytd_socso_employee), 0)::bigint AS "ytd_socso_employee!",
               COALESCE(SUM(ytd_eis_employee), 0)::bigint AS "ytd_eis_employee!",
               COALESCE(SUM(ytd_lindung_24h_employee), 0)::bigint AS "ytd_lindung_24h_employee!",
               COALESCE(SUM(ytd_pcb), 0)::bigint AS "ytd_pcb!",
               COALESCE(SUM(ytd_cp38), 0)::bigint AS "ytd_cp38!",
               COALESCE(SUM(ytd_zakat), 0)::bigint AS "ytd_zakat!",
               LEAST(12, COALESCE(SUM(months_worked), 0))::bigint AS "months_worked!",
               LEAST(12, COALESCE(SUM(regular_months_worked), 0))::bigint AS "regular_months_worked!"
           FROM combined"#,
        employee_id,
        company_id,
        year,
    )
    .fetch_one(executor)
    .await?;
    Ok(agg)
}

pub async fn employees_for_ea_batch(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> AppResult<Vec<EaEmployeeBatchRow>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as!(
        EaEmployeeBatchRow,
        r#"SELECT id, full_name, employee_number, ic_number, tax_identification_number,
            epf_number, socso_number, address_line1, address_line2, city, state, postcode,
            date_joined, date_resigned, designation, num_children, bik_monthly_sen, vola_monthly_sen
        FROM employees
        WHERE company_id = $1 AND id = ANY($2)
        ORDER BY employee_number"#,
        company_id,
        employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Bulk YTD employment-income and statutory totals for every employee in a company for a tax year.
pub async fn ytd_totals_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<EaYtdTotalsBatchRow>> {
    let rows = sqlx::query_as!(
        EaYtdTotalsBatchRow,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'
           ),
           payroll_agg AS (
               SELECT
                   pi.employee_id,
                   COALESCE(SUM(pi.basic_salary), 0)::bigint AS ytd_basic,
                   COALESCE(SUM(pi.total_allowances), 0)::bigint AS ytd_allowances,
                   COALESCE(SUM(pi.total_bonus), 0)::bigint AS ytd_bonus,
                   COALESCE(SUM(pi.total_commission), 0)::bigint AS ytd_commission,
                   COALESCE(SUM(pi.total_overtime), 0)::bigint AS ytd_overtime,
                   COALESCE(SUM(pi.unpaid_leave_deduction), 0)::bigint AS ytd_unpaid_leave,
                   COALESCE(SUM(GREATEST(pi.gross_salary - pi.unpaid_leave_deduction - GREATEST(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0)) - CASE WHEN pr.run_type IN ('regular', 'final_settlement') THEN COALESCE(e.bik_monthly_sen, 0) + COALESCE(e.vola_monthly_sen, 0) ELSE 0 END, 0), 0)), 0)::bigint AS ytd_non_taxable,
                   COALESCE(SUM(COALESCE(pi.taxable_gross, GREATEST(pi.gross_salary - pi.unpaid_leave_deduction, 0))), 0)::bigint AS ytd_gross,
                   COALESCE(SUM(pi.epf_employee), 0)::bigint AS ytd_epf_employee,
                   COALESCE(SUM(pi.socso_employee), 0)::bigint AS ytd_socso_employee,
                   COALESCE(SUM(pi.eis_employee), 0)::bigint AS ytd_eis_employee,
                   COALESCE(SUM(pi.lindung_24h_employee), 0)::bigint AS ytd_lindung_24h_employee,
                   COALESCE(SUM(pi.pcb_amount), 0)::bigint AS ytd_pcb,
                   COALESCE(SUM(pi.cp38_amount), 0)::bigint AS ytd_cp38,
                   COALESCE(SUM(pi.zakat_amount), 0)::bigint AS ytd_zakat,
                   COUNT(DISTINCT (pr.period_year, pr.period_month))::bigint AS months_worked,
                   COUNT(DISTINCT (pr.period_year, pr.period_month)) FILTER (WHERE pr.run_type IN ('regular', 'final_settlement'))::bigint AS regular_months_worked
               FROM payroll_items pi
               JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
               JOIN employees e ON e.id = pi.employee_id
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
                   COALESCE(SUM(eob.basic_ytd), 0)::bigint AS ytd_basic,
                   COALESCE(SUM(eob.allowances_ytd), 0)::bigint AS ytd_allowances,
                   COALESCE(SUM(eob.bonus_ytd), 0)::bigint AS ytd_bonus,
                   COALESCE(SUM(eob.commission_ytd), 0)::bigint AS ytd_commission,
                   COALESCE(SUM(eob.overtime_ytd), 0)::bigint AS ytd_overtime,
                   COALESCE(SUM(eob.unpaid_leave_ytd), 0)::bigint AS ytd_unpaid_leave,
                   COALESCE(SUM(eob.non_taxable_ytd), 0)::bigint AS ytd_non_taxable,
                   COALESCE(SUM(eob.taxable_gross_ytd), 0)::bigint AS ytd_gross,
                   COALESCE(SUM(eob.epf_employee_ytd), 0)::bigint AS ytd_epf_employee,
                   COALESCE(SUM(eob.socso_employee_ytd), 0)::bigint AS ytd_socso_employee,
                   COALESCE(SUM(eob.eis_employee_ytd), 0)::bigint AS ytd_eis_employee,
                   COALESCE(SUM(eob.lindung_24h_employee_ytd), 0)::bigint AS ytd_lindung_24h_employee,
                   COALESCE(SUM(eob.pcb_ytd), 0)::bigint AS ytd_pcb,
                   COALESCE(SUM(eob.cp38_ytd), 0)::bigint AS ytd_cp38,
                   COALESCE(SUM(eob.zakat_ytd), 0)::bigint AS ytd_zakat,
                   COALESCE(SUM(eob.months_worked), 0)::bigint AS months_worked,
                   COALESCE(SUM(eob.months_worked), 0)::bigint AS regular_months_worked
               FROM employee_opening_balances eob
               JOIN active_opening ao ON ao.id = eob.batch_id
               WHERE eob.company_id = $1 AND eob.tax_year = $2
               GROUP BY eob.employee_id
           ),
           combined AS (
               SELECT * FROM payroll_agg
               UNION ALL
               SELECT * FROM opening_agg
           )
           SELECT
               employee_id AS "employee_id!",
               COALESCE(SUM(ytd_basic), 0)::bigint AS "ytd_basic!",
               COALESCE(SUM(ytd_allowances), 0)::bigint AS "ytd_allowances!",
               COALESCE(SUM(ytd_bonus), 0)::bigint AS "ytd_bonus!",
               COALESCE(SUM(ytd_commission), 0)::bigint AS "ytd_commission!",
               COALESCE(SUM(ytd_overtime), 0)::bigint AS "ytd_overtime!",
               COALESCE(SUM(ytd_unpaid_leave), 0)::bigint AS "ytd_unpaid_leave!",
               COALESCE(SUM(ytd_non_taxable), 0)::bigint AS "ytd_non_taxable!",
               COALESCE(SUM(ytd_gross), 0)::bigint AS "ytd_gross!",
               COALESCE(SUM(ytd_epf_employee), 0)::bigint AS "ytd_epf_employee!",
               COALESCE(SUM(ytd_socso_employee), 0)::bigint AS "ytd_socso_employee!",
               COALESCE(SUM(ytd_eis_employee), 0)::bigint AS "ytd_eis_employee!",
               COALESCE(SUM(ytd_lindung_24h_employee), 0)::bigint AS "ytd_lindung_24h_employee!",
               COALESCE(SUM(ytd_pcb), 0)::bigint AS "ytd_pcb!",
               COALESCE(SUM(ytd_cp38), 0)::bigint AS "ytd_cp38!",
               COALESCE(SUM(ytd_zakat), 0)::bigint AS "ytd_zakat!",
               LEAST(12, COALESCE(SUM(months_worked), 0))::bigint AS "months_worked!",
               LEAST(12, COALESCE(SUM(regular_months_worked), 0))::bigint AS "regular_months_worked!"
           FROM combined
           GROUP BY employee_id"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Aggregated Borang EA box totals mapped from `pay_components.ea_form_box`
/// for approved/paid runs in `tax_year`.
pub async fn ea_box_totals_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<EaBoxTotals>> {
    let rows = sqlx::query_as!(
        EaBoxTotals,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'
           )
           SELECT
               pi.employee_id AS "employee_id!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1A'), 0)::bigint AS "b1a_salary!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1B'), 0)::bigint AS "b1b_allowances!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1C'), 0)::bigint AS "b1c_bonus!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1D'), 0)::bigint AS "b1d_gratuity!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B2'), 0)::bigint AS "b2_bik!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B3'), 0)::bigint AS "b3_vola!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) IN ('F', 'G')), 0)::bigint AS "f_exempt!"
           FROM payroll_item_details pid
           JOIN payroll_items pi ON pid.payroll_item_id = pi.id
           JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
           JOIN pay_components pc ON pid.pay_component_id = pc.id
           LEFT JOIN active_opening ao ON TRUE
           WHERE pr.company_id = $1
             AND pr.tax_year = $2
             AND pr.status IN ('approved', 'paid')
             AND (ao.as_of_month IS NULL OR pr.period_year > $2 OR (pr.period_year = $2 AND pr.period_month > ao.as_of_month))
             AND pc.ea_form_box IS NOT NULL
           GROUP BY pi.employee_id"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn ea_box_totals_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
    employee_id: Uuid,
) -> AppResult<Option<EaBoxTotals>> {
    let row = sqlx::query_as!(
        EaBoxTotals,
        r#"WITH active_opening AS (
               SELECT id, as_of_month
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'
           )
           SELECT
               pi.employee_id AS "employee_id!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1A'), 0)::bigint AS "b1a_salary!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1B'), 0)::bigint AS "b1b_allowances!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1C'), 0)::bigint AS "b1c_bonus!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B1D'), 0)::bigint AS "b1d_gratuity!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B2'), 0)::bigint AS "b2_bik!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) = 'B3'), 0)::bigint AS "b3_vola!",
               COALESCE(SUM(pid.amount) FILTER (WHERE upper(btrim(pc.ea_form_box)) IN ('F', 'G')), 0)::bigint AS "f_exempt!"
           FROM payroll_item_details pid
           JOIN payroll_items pi ON pid.payroll_item_id = pi.id
           JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
           JOIN pay_components pc ON pid.pay_component_id = pc.id
           LEFT JOIN active_opening ao ON TRUE
           WHERE pr.company_id = $1
             AND pr.tax_year = $2
             AND pi.employee_id = $3
             AND pr.status IN ('approved', 'paid')
             AND (ao.as_of_month IS NULL OR pr.period_year > $2 OR (pr.period_year = $2 AND pr.period_month > ao.as_of_month))
             AND pc.ea_form_box IS NOT NULL
           GROUP BY pi.employee_id"#,
        company_id,
        year,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
