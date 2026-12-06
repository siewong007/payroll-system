//! Data access for the `employees` table.
//!
//! NOTE: the `Employee` projection (with `gender::text AS "gender?"`-style
//! enum casts) is repeated across `list`/`get`/`insert`/`update` because sqlx 0.8
//! requires a string literal in `query_as!` — a shared `const`/`concat!` will not
//! compile. Keep the four projections in sync until the enum-backed model cleanup
//! described in `docs/architecture.md` removes these casts.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::employee::{CreateEmployeeRequest, Employee, UpdateEmployeeRequest};

pub async fn count(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    search: Option<&str>,
    department: Option<&str>,
    is_active: Option<bool>,
    hide_archived: bool,
) -> AppResult<i64> {
    let escaped = search.map(crate::repositories::escape_like);
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM employees
        WHERE company_id = $1 AND deleted_at IS NULL
        AND ($2::bool IS NULL OR is_active = $2)
        AND ($3::text IS NULL OR lower(full_name::text || ' ' || employee_number::text) LIKE '%' || lower($3) || '%' ESCAPE '\')
        AND ($4::text IS NULL OR department = $4)
        AND ($5::bool IS NOT TRUE OR archived_at IS NULL)"#,
        company_id,
        is_active,
        escaped.as_deref(),
        department,
        hide_archived,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

#[allow(clippy::too_many_arguments)]
pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    search: Option<&str>,
    department: Option<&str>,
    is_active: Option<bool>,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<Employee>> {
    let escaped = search.map(crate::repositories::escape_like);
    let employees = sqlx::query_as!(
        Employee,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by
        FROM employees
        WHERE company_id = $1 AND deleted_at IS NULL
        AND ($2::bool IS NULL OR is_active = $2)
        AND ($3::text IS NULL OR lower(full_name::text || ' ' || employee_number::text) LIKE '%' || lower($3) || '%' ESCAPE '\')
        AND ($4::text IS NULL OR department = $4)
        AND ($5::bool IS NOT TRUE OR archived_at IS NULL)
        ORDER BY employee_number ASC
        LIMIT $6 OFFSET $7"#,
        company_id,
        is_active,
        escaped.as_deref(),
        department,
        hide_archived,
        limit,
        offset,
    )
    .fetch_all(executor)
    .await?;
    Ok(employees)
}

pub async fn get_locked(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Employee>> {
    let employee = sqlx::query_as!(
        Employee,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by
        FROM employees WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
        FOR UPDATE"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(employee)
}

pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Employee>> {
    let employee = sqlx::query_as!(
        Employee,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by
        FROM employees WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(employee)
}

/// An employee's own profile by id (no company filter), for the self-service portal.
pub async fn get_profile(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<Employee>> {
    let employee = sqlx::query_as!(
        Employee,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date, date_resigned,
            resignation_reason, basic_salary, hourly_rate, daily_rate, bank_name,
            bank_account_number, bank_account_type, tax_identification_number, epf_number,
            socso_number, eis_number, working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim,
            zakat_eligible, zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at, deleted_at,
            created_at, updated_at, created_by, updated_by
        FROM employees WHERE id = $1 AND deleted_at IS NULL"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(employee)
}

/// An employee's full name by id, if present (for notification messages).
pub async fn full_name(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<String>> {
    let name = sqlx::query_scalar!("SELECT full_name FROM employees WHERE id = $1", id)
        .fetch_optional(executor)
        .await?;
    Ok(name)
}

/// Display identity for an employee, scoped to a company.
pub async fn name_and_number(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<(String, String)>> {
    name_and_number_visible(executor, id, company_id, false).await
}

/// Display identity for an employee, optionally hiding archived leavers from
/// non-admin callers.
pub async fn name_and_number_visible(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    hide_archived: bool,
) -> AppResult<Option<(String, String)>> {
    let row = sqlx::query!(
        r#"SELECT full_name, employee_number
           FROM employees
           WHERE id = $1
             AND company_id = $2
             AND deleted_at IS NULL
             AND ($3::bool IS NOT TRUE OR archived_at IS NULL)"#,
        id,
        company_id,
        hide_archived,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| (r.full_name, r.employee_number)))
}

/// Active flag for an employee, used by auth to reject logins for deleted staff.
/// `None` means the row is absent (also treated as inactive by callers).
pub async fn get_active_status(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<bool>> {
    let status = sqlx::query_scalar!(
        r#"SELECT (COALESCE(is_active, FALSE) AND deleted_at IS NULL AND archived_at IS NULL) AS "is_active!" FROM employees WHERE id = $1"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(status)
}

/// Lock an employee row inside an open transaction to serialize concurrent
/// leave overlap checks and balance reservations.
pub async fn lock_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query_scalar!(
        "SELECT id FROM employees WHERE id = $1 AND company_id = $2 FOR UPDATE",
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(())
}

/// Lock a batch of employees in deterministic `id` order so concurrent
/// payroll runs and HR edits serialize without deadlocks.
pub async fn lock_many_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    employee_ids: &[Uuid],
    company_id: Uuid,
) -> AppResult<()> {
    if employee_ids.is_empty() {
        return Ok(());
    }
    sqlx::query_scalar!(
        "SELECT id FROM employees WHERE id = ANY($1) AND company_id = $2 ORDER BY id FOR UPDATE",
        employee_ids,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(())
}

/// Lock active, non-deleted, non-archived employees in deterministic `id` order
/// and return the locked IDs.
pub async fn lock_pair_in_order(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    ids: &[Uuid],
) -> AppResult<Vec<Uuid>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let locked = sqlx::query_scalar!(
        r#"SELECT id FROM employees
           WHERE company_id = $1
             AND id = ANY($2)
             AND is_active = TRUE
             AND deleted_at IS NULL
             AND archived_at IS NULL
           ORDER BY id
           FOR UPDATE"#,
        company_id,
        ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(locked)
}

/// Count of active, non-deleted employees and distinct non-null departments in one scan.
pub async fn count_active_and_departments(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<(i64, i64)> {
    let row = sqlx::query!(
        r#"SELECT
               COUNT(*) AS "total_employees!",
               COUNT(DISTINCT department) AS "total_departments!"
           FROM employees
           WHERE company_id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok((row.total_employees, row.total_departments))
}

/// Count of active, non-deleted employees for a company.
pub async fn count_active(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM employees WHERE company_id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Count of distinct non-null departments among active, non-deleted employees.
pub async fn count_distinct_departments(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(DISTINCT department) AS "count!" FROM employees WHERE company_id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL AND department IS NOT NULL"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Employees in a payroll group whose employment window overlaps the period.
///
/// Selection is the employment window, not the `is_active` flag. HR deactivates
/// a leaver the moment the resignation is recorded, but the month they left
/// still owes them a prorated payslip and the statutory contributions on it —
/// gating on the flag dropped that final payslip with no error and no preview
/// diagnostic. `is_active` survives only to exclude someone deactivated with no
/// resignation date to explain it; dropping it outright would silently start
/// paying every intentionally-deactivated record (a never-started hire, an
/// unpaid sabbatical) a full month's salary, trading a silent under-pay for a
/// silent over-pay. Those rows are reported by
/// `list_inactive_without_resignation_for_run` and block the run instead.
pub async fn list_for_payroll_run(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_group_id: Uuid,
    period_end: Date,
    period_start: Date,
) -> AppResult<Vec<Employee>> {
    list_for_payroll_run_filtered(
        executor,
        company_id,
        payroll_group_id,
        period_end,
        period_start,
        None,
        false,
    )
    .await
}

pub async fn list_for_payroll_run_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_group_id: Uuid,
    period_end: Date,
    period_start: Date,
    selected_employee_ids: Option<&[Uuid]>,
    only_resigned_in_period: bool,
) -> AppResult<Vec<Employee>> {
    let employees = sqlx::query_as!(
        Employee,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?",
            residency_status::text AS "residency_status!", marital_status::text AS "marital_status?",
            email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by
        FROM employees
        WHERE company_id = $1 AND payroll_group_id = $2
        AND deleted_at IS NULL
        AND (is_active = TRUE OR date_resigned IS NOT NULL)
        AND date_joined <= $3
        AND (date_resigned IS NULL OR date_resigned >= $4)
        AND ($5::uuid[] IS NULL OR id = ANY($5))
        AND ($6::bool = FALSE OR (date_resigned IS NOT NULL AND date_resigned >= $4 AND date_resigned <= $3))"#,
        company_id,
        payroll_group_id,
        period_end,
        period_start,
        selected_employee_ids,
        only_resigned_in_period,
    )
    .fetch_all(executor)
    .await?;
    Ok(employees)
}

/// Employees this run would otherwise pay, excluded solely because they are
/// inactive with no resignation date to justify it. Returns
/// `(id, employee_number, full_name)`.
///
/// The counterpart to the `is_active` half of `list_for_payroll_run`: nothing on
/// the row says whether a final payslip is owed, so the run reports them and
/// refuses rather than silently omitting them, which is the defect this replaced.
///
/// `period_start` is not a parameter — `date_resigned IS NULL` makes
/// `date_resigned >= period_start` vacuous.
///
/// `is_active IS NOT TRUE`, not `= FALSE`: the column is nullable, and a NULL
/// fails the population's `is_active = TRUE` the same way FALSE does. Matching
/// only FALSE here would leave that row dropped as silently as before.
pub async fn list_inactive_without_resignation_for_run(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_group_id: Uuid,
    period_end: Date,
) -> AppResult<Vec<(Uuid, String, String)>> {
    let rows = sqlx::query!(
        r#"SELECT id, employee_number, full_name
           FROM employees
           WHERE company_id = $1 AND payroll_group_id = $2
             AND deleted_at IS NULL
             AND is_active IS NOT TRUE
             AND date_resigned IS NULL
             AND date_joined <= $3
           ORDER BY employee_number"#,
        company_id,
        payroll_group_id,
        period_end,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.id, r.employee_number, r.full_name))
        .collect())
}

pub async fn exists_by_number(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_number: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM employees WHERE company_id = $1 AND employee_number = $2 AND deleted_at IS NULL) AS "exists!""#,
        company_id,
        employee_number,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn exists_by_normalized_email(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    email: &str,
    exclude_employee_id: Option<Uuid>,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM employees
            WHERE company_id = $1
              AND deleted_at IS NULL
              AND email IS NOT NULL
              AND btrim(email) <> ''
              AND lower(btrim(email)) = lower(btrim($2))
              AND ($3::uuid IS NULL OR id <> $3)
        ) AS "exists!""#,
        company_id,
        email,
        exclude_employee_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Whether an active (non-deleted) employee with this id exists in the company.
pub async fn exists_in_company(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM employees
            WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND archived_at IS NULL
        ) AS "exists!""#,
        employee_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// An employee's basic salary (sen) and owning company, by id. Used by leave
/// approval to compute the unpaid-leave daily-rate deduction.
pub async fn basic_salary_and_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<(i64, Uuid)>> {
    let row = sqlx::query!(
        "SELECT basic_salary, company_id FROM employees WHERE id = $1",
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| (r.basic_salary, r.company_id)))
}

/// An employee's optional hourly rate and basic salary (sen), by id. Used by OT
/// approval to derive the overtime hourly rate.
pub async fn overtime_rate_basis(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<(Option<i64>, i64)>> {
    let row = sqlx::query!(
        "SELECT hourly_rate, basic_salary FROM employees WHERE id = $1",
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| (r.hourly_rate, r.basic_salary)))
}

/// Existing `(employee_number, ic_number)` pairs for a company's non-deleted
/// employees, used to detect duplicates during bulk import.
pub async fn existing_numbers_and_ics(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<(String, Option<String>)>> {
    let rows = sqlx::query!(
        "SELECT employee_number, ic_number FROM employees WHERE company_id = $1 AND deleted_at IS NULL",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.employee_number, r.ic_number))
        .collect())
}

/// Existing normalized non-empty emails for a company's non-deleted employees.
pub async fn existing_normalized_emails(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<String>> {
    let rows = sqlx::query_scalar!(
        r#"SELECT lower(btrim(email)) AS "email!"
           FROM employees
           WHERE company_id = $1
             AND deleted_at IS NULL
             AND email IS NOT NULL
             AND btrim(email) <> ''"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Insert one employee from a bulk-import row (no RETURNING; the caller handles
/// per-row success/failure). Enum columns are cast from text; missing
/// residency/employment default to citizen/permanent.
//
// NOTE: indentation matches the byte-exact SQL in the offline `.sqlx` cache
// (this INSERT was nested inside the per-row import loop).
pub async fn insert_bulk_import(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    req: &CreateEmployeeRequest,
    created_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employees (
                id, company_id, employee_number, full_name, ic_number, passport_number,
                date_of_birth, gender, nationality, race, residency_status, marital_status,
                email, phone, address_line1, address_line2, city, state, postcode,
                department, designation, cost_centre, branch,
                employment_type, date_joined, probation_start, probation_end,
                basic_salary, hourly_rate, daily_rate,
                bank_name, bank_account_number, bank_account_type,
                tax_identification_number, epf_number, socso_number, eis_number,
                working_spouse, num_children, epf_category, lindung_24h_opted_out,
                socso_prior_contributor, eis_prior_contributor, is_tax_resident,
                is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
                bik_monthly_sen, vola_monthly_sen,
                is_muslim, zakat_eligible, zakat_monthly_amount,
                ptptn_monthly_amount, tabung_haji_amount,
                payroll_group_id, salary_group,
                created_by
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8::text::gender_type, $9, $10::text::race_type,
                $11::text::residency_status, $12::text::marital_status,
                $13, $14, $15, $16, $17, $18, $19,
                $20, $21, $22, $23, $24::text::employment_type, $25, $26, $27,
                $28, $29, $30, $31, $32, $33, $34, $35, $36, $37,
                $38, $39, $40, COALESCE($49, FALSE),
                COALESCE($50, FALSE), COALESCE($51, FALSE), COALESCE($52, TRUE),
                COALESCE($53, FALSE), COALESCE($54, FALSE), COALESCE($55, 0), COALESCE($56, 0),
                COALESCE($57, 0::bigint), COALESCE($58, 0::bigint),
                $41, $42, $43, $44, $45, $46, $47, $48
            )"#,
        id,
        company_id,
        req.employee_number,
        req.full_name,
        req.ic_number,
        req.passport_number,
        req.date_of_birth,
        req.gender,
        req.nationality,
        req.race,
        req.residency_status.as_deref().unwrap_or("citizen"),
        req.marital_status,
        req.email,
        req.phone,
        req.address_line1,
        req.address_line2,
        req.city,
        req.state,
        req.postcode,
        req.department,
        req.designation,
        req.cost_centre,
        req.branch,
        req.employment_type.as_deref().unwrap_or("permanent"),
        req.date_joined,
        req.probation_start,
        req.probation_end,
        req.basic_salary,
        req.hourly_rate,
        req.daily_rate,
        req.bank_name,
        req.bank_account_number,
        req.bank_account_type,
        req.tax_identification_number,
        req.epf_number,
        req.socso_number,
        req.eis_number,
        req.working_spouse,
        req.num_children,
        req.epf_category,
        req.is_muslim,
        req.zakat_eligible,
        req.zakat_monthly_amount,
        req.ptptn_monthly_amount,
        req.tabung_haji_amount,
        req.payroll_group_id,
        req.salary_group,
        created_by,
        req.lindung_24h_opted_out,
        req.socso_prior_contributor,
        req.eis_prior_contributor,
        req.is_tax_resident,
        req.is_disabled,
        req.spouse_disabled,
        req.num_disabled_children,
        req.num_children_18_plus_edu,
        req.bik_monthly_sen,
        req.vola_monthly_sen,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    req: &CreateEmployeeRequest,
    created_by: Uuid,
) -> AppResult<Employee> {
    let emp = sqlx::query_as!(
        Employee,
        r#"INSERT INTO employees (
            id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender, nationality, race, residency_status, marital_status,
            email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch,
            employment_type, date_joined, probation_start, probation_end,
            basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen,
            is_muslim, zakat_eligible, zakat_monthly_amount,
            ptptn_monthly_amount, tabung_haji_amount,
            payroll_group_id, manager_id, salary_group,
            created_by
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8::text::gender_type, $9, $10::text::race_type, $11::text::residency_status, $12::text::marital_status,
            $13, $14, $15, $16, $17, $18, $19,
            $20, $21, $22, $23, $24::text::employment_type, $25, $26, $27,
            $28, $29, $30, $31, $32, $33, $34, $35, $36, $37,
            $38, $39, $40, COALESCE($49, FALSE),
            COALESCE($50, FALSE), COALESCE($51, FALSE), COALESCE($52, TRUE),
            COALESCE($53, FALSE), COALESCE($54, FALSE), COALESCE($55, 0), COALESCE($56, 0),
            COALESCE($57, 0::bigint), COALESCE($58, 0::bigint),
            $41, $42, $43, $44, $45, $46, $59, $47, $48
        ) RETURNING id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by"#,
        id,
        company_id,
        req.employee_number,
        req.full_name,
        req.ic_number,
        req.passport_number,
        req.date_of_birth,
        req.gender,
        req.nationality,
        req.race,
        req.residency_status.as_deref().unwrap_or("citizen"),
        req.marital_status,
        req.email,
        req.phone,
        req.address_line1,
        req.address_line2,
        req.city,
        req.state,
        req.postcode,
        req.department,
        req.designation,
        req.cost_centre,
        req.branch,
        req.employment_type.as_deref().unwrap_or("permanent"),
        req.date_joined,
        req.probation_start,
        req.probation_end,
        req.basic_salary,
        req.hourly_rate,
        req.daily_rate,
        req.bank_name,
        req.bank_account_number,
        req.bank_account_type,
        req.tax_identification_number,
        req.epf_number,
        req.socso_number,
        req.eis_number,
        req.working_spouse,
        req.num_children,
        req.epf_category,
        req.is_muslim,
        req.zakat_eligible,
        req.zakat_monthly_amount,
        req.ptptn_monthly_amount,
        req.tabung_haji_amount,
        req.payroll_group_id,
        req.salary_group,
        created_by,
        req.lindung_24h_opted_out,
        req.socso_prior_contributor,
        req.eis_prior_contributor,
        req.is_tax_resident,
        req.is_disabled,
        req.spouse_disabled,
        req.num_disabled_children,
        req.num_children_18_plus_edu,
        req.bik_monthly_sen,
        req.vola_monthly_sen,
        req.manager_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(emp)
}

pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    req: &UpdateEmployeeRequest,
    updated_by: Uuid,
) -> AppResult<Employee> {
    let emp = sqlx::query_as!(
        Employee,
        r#"UPDATE employees SET
            full_name = COALESCE($3, full_name),
            ic_number = COALESCE($4, ic_number),
            passport_number = COALESCE($5, passport_number),
            date_of_birth = COALESCE($6, date_of_birth),
            gender = COALESCE($7::text::gender_type, gender),
            nationality = COALESCE($8, nationality),
            race = COALESCE($9::text::race_type, race),
            residency_status = COALESCE($10::text::residency_status, residency_status),
            marital_status = COALESCE($11::text::marital_status, marital_status),
            email = CASE WHEN $60::bool THEN NULL ELSE COALESCE($12, email) END,
            phone = CASE WHEN $59::bool THEN NULL ELSE COALESCE($13, phone) END,
            address_line1 = COALESCE($14, address_line1),
            address_line2 = COALESCE($15, address_line2),
            city = COALESCE($16, city),
            state = COALESCE($17, state),
            postcode = COALESCE($18, postcode),
            department = CASE WHEN $55::bool THEN NULL ELSE COALESCE($19, department) END,
            designation = CASE WHEN $56::bool THEN NULL ELSE COALESCE($20, designation) END,
            cost_centre = CASE WHEN $57::bool THEN NULL ELSE COALESCE($21, cost_centre) END,
            branch = CASE WHEN $58::bool THEN NULL ELSE COALESCE($22, branch) END,
            employment_type = COALESCE($23::text::employment_type, employment_type),
            probation_start = COALESCE($24, probation_start),
            probation_end = CASE WHEN $63::bool THEN NULL ELSE COALESCE($25, probation_end) END,
            confirmation_date = CASE WHEN $64::bool THEN NULL ELSE COALESCE($26, confirmation_date) END,
            -- Tri-state, same shape as `clear_check_out` on attendance: a value
            -- sets, `$52` clears, absent keeps. Under a bare COALESCE a
            -- resignation could be recorded but never undone, so an
            -- un-terminated employee stayed out of the payroll population
            -- forever. The reason clears with the date because it is meaningless
            -- without one. `$52` is referenced out of order so the existing
            -- bindings keep their numbers.
            date_resigned = CASE WHEN $52::bool THEN NULL ELSE COALESCE($27, date_resigned) END,
            resignation_reason = CASE WHEN $52::bool THEN NULL ELSE COALESCE($28, resignation_reason) END,
            basic_salary = COALESCE($29, basic_salary),
            hourly_rate = COALESCE($30, hourly_rate),
            daily_rate = COALESCE($31, daily_rate),
            bank_name = CASE WHEN $61::bool THEN NULL ELSE COALESCE($32, bank_name) END,
            bank_account_number = CASE WHEN $62::bool THEN NULL ELSE COALESCE($33, bank_account_number) END,
            bank_account_type = COALESCE($34, bank_account_type),
            tax_identification_number = COALESCE($35, tax_identification_number),
            epf_number = COALESCE($36, epf_number),
            socso_number = COALESCE($37, socso_number),
            eis_number = COALESCE($38, eis_number),
            working_spouse = COALESCE($39, working_spouse),
            num_children = COALESCE($40, num_children),
            epf_category = CASE WHEN $53::bool THEN NULL ELSE COALESCE($41, epf_category) END,
            lindung_24h_opted_out = COALESCE($66, lindung_24h_opted_out),
            socso_prior_contributor = COALESCE($67, socso_prior_contributor),
            eis_prior_contributor = COALESCE($68, eis_prior_contributor),
            is_tax_resident = COALESCE($69, is_tax_resident),
            is_disabled = COALESCE($70, is_disabled),
            spouse_disabled = COALESCE($71, spouse_disabled),
            num_disabled_children = COALESCE($72, num_disabled_children),
            num_children_18_plus_edu = COALESCE($73, num_children_18_plus_edu),
            bik_monthly_sen = COALESCE($74, bik_monthly_sen),
            vola_monthly_sen = COALESCE($75, vola_monthly_sen),
            is_muslim = COALESCE($42, is_muslim),
            zakat_eligible = COALESCE($43, zakat_eligible),
            zakat_monthly_amount = COALESCE($44, zakat_monthly_amount),
            ptptn_monthly_amount = COALESCE($45, ptptn_monthly_amount),
            tabung_haji_amount = COALESCE($46, tabung_haji_amount),
            hrdf_contribution = COALESCE($47, hrdf_contribution),
            payroll_group_id = CASE WHEN $54::bool THEN NULL ELSE COALESCE($48, payroll_group_id) END,
            manager_id = CASE WHEN $76::bool THEN NULL ELSE COALESCE($77, manager_id) END,
            salary_group = CASE WHEN $65::bool THEN NULL ELSE COALESCE($49, salary_group) END,
            is_active = COALESCE($50, is_active),
            updated_by = $51,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
        RETURNING id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by"#,
        id,
        company_id,
        req.full_name,
        req.ic_number,
        req.passport_number,
        req.date_of_birth,
        req.gender,
        req.nationality,
        req.race,
        req.residency_status,
        req.marital_status,
        req.email,
        req.phone,
        req.address_line1,
        req.address_line2,
        req.city,
        req.state,
        req.postcode,
        req.department,
        req.designation,
        req.cost_centre,
        req.branch,
        req.employment_type,
        req.probation_start,
        req.probation_end,
        req.confirmation_date,
        req.date_resigned,
        req.resignation_reason,
        req.basic_salary,
        req.hourly_rate,
        req.daily_rate,
        req.bank_name,
        req.bank_account_number,
        req.bank_account_type,
        req.tax_identification_number,
        req.epf_number,
        req.socso_number,
        req.eis_number,
        req.working_spouse,
        req.num_children,
        req.epf_category,
        req.is_muslim,
        req.zakat_eligible,
        req.zakat_monthly_amount,
        req.ptptn_monthly_amount,
        req.tabung_haji_amount,
        req.hrdf_contribution,
        req.payroll_group_id,
        req.salary_group,
        req.is_active,
        updated_by,
        req.clear_date_resigned.unwrap_or(false),
        req.clear_epf_category.unwrap_or(false),
        req.clear_payroll_group_id.unwrap_or(false),
        req.clear_department.unwrap_or(false),
        req.clear_designation.unwrap_or(false),
        req.clear_cost_centre.unwrap_or(false),
        req.clear_branch.unwrap_or(false),
        req.clear_phone.unwrap_or(false),
        req.clear_email.unwrap_or(false),
        req.clear_bank_name.unwrap_or(false),
        req.clear_bank_account_number.unwrap_or(false),
        req.clear_probation_end.unwrap_or(false),
        req.clear_confirmation_date.unwrap_or(false),
        req.clear_salary_group.unwrap_or(false),
        req.lindung_24h_opted_out,
        req.socso_prior_contributor,
        req.eis_prior_contributor,
        req.is_tax_resident,
        req.is_disabled,
        req.spouse_disabled,
        req.num_disabled_children,
        req.num_children_18_plus_edu,
        req.bik_monthly_sen,
        req.vola_monthly_sen,
        req.clear_manager_id.unwrap_or(false),
        req.manager_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(emp)
}

/// Fetch `manager_id` for an active/non-deleted employee in a company (hierarchy cycle detection).
pub async fn find_manager_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Option<Uuid>>> {
    let row = sqlx::query_scalar!(
        r#"SELECT manager_id FROM employees WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND archived_at IS NULL"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

/// List all non-deleted, non-archived employee IDs reporting directly to any manager in `manager_ids`.
pub async fn list_direct_report_ids_for_managers(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    manager_ids: &[Uuid],
) -> AppResult<Vec<Uuid>> {
    if manager_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = sqlx::query_scalar!(
        r#"SELECT id FROM employees WHERE company_id = $1 AND deleted_at IS NULL AND archived_at IS NULL AND manager_id = ANY($2)"#,
        company_id,
        manager_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}

/// Update `basic_salary` on an employee record inside a four-eyes salary approval transaction.
pub async fn set_basic_salary(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    basic_salary: i64,
    updated_by: Uuid,
) -> AppResult<Option<Employee>> {
    let emp = sqlx::query_as!(
        Employee,
        r#"UPDATE employees
        SET basic_salary = $3, updated_by = $4, updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
        RETURNING id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!",
            marital_status::text AS "marital_status?", email, phone, address_line1, address_line2, city, state, postcode,
            department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
            date_joined, probation_start, probation_end, confirmation_date,
            date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, lindung_24h_opted_out,
            socso_prior_contributor, eis_prior_contributor, is_tax_resident,
            is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
            bik_monthly_sen, vola_monthly_sen, is_muslim, zakat_eligible,
            zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, manager_id, salary_group, is_active, archived_at,
            deleted_at, created_at, updated_at, created_by, updated_by"#,
        id,
        company_id,
        basic_salary,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(emp)
}

/// Mark a leaver archived. Keeps `deleted_at` null so payroll history still joins.
pub async fn archive(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    updated_by: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        r#"UPDATE employees
           SET archived_at = COALESCE(archived_at, NOW()),
               is_active = FALSE,
               date_resigned = COALESCE(date_resigned, CURRENT_DATE),
               updated_by = $3,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL"#,
        id,
        company_id,
        updated_by,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

/// Clear the archive flag. Leaves `is_active` and `date_resigned` as they are,
/// so a restored person stays an inactive leaver until someone activates them.
pub async fn unarchive(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    updated_by: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        r#"UPDATE employees
           SET archived_at = NULL,
               updated_by = $3,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
             AND archived_at IS NOT NULL"#,
        id,
        company_id,
        updated_by,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

pub async fn soft_delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        "UPDATE employees SET deleted_at = NOW(), is_active = FALSE, updated_at = NOW() WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        id,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

pub async fn has_enrolled_attendance_device_once(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let flag = sqlx::query_scalar!(
        "SELECT attendance_device_enrolled_once FROM employees WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(flag.unwrap_or(false))
}

pub async fn mark_attendance_device_enrolled_once(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE employees SET attendance_device_enrolled_once = TRUE, updated_at = NOW() WHERE id = $1 AND company_id = $2",
        employee_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn list_active_ids_and_joined_dates(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<(Uuid, Date)>> {
    let rows = sqlx::query!(
        "SELECT id, date_joined FROM employees WHERE company_id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.date_joined)).collect())
}

/// Company-scoped employee identity & banking tuple for opening-balance and
/// external-verified payroll imports.
pub type CompanyEmployeeImportRef = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Non-deleted employees in `company_id` for import resolution & banking snapshot.
pub async fn list_company_import_refs(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CompanyEmployeeImportRef>> {
    let rows = sqlx::query!(
        r#"SELECT id, employee_number, full_name, bank_name, bank_account_number, bank_account_type
           FROM employees
           WHERE company_id = $1 AND deleted_at IS NULL"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.id,
                r.employee_number,
                r.full_name,
                r.bank_name,
                r.bank_account_number,
                r.bank_account_type,
            )
        })
        .collect())
}

/// Minimal PDPA-safe active colleague directory for an employee (excludes self and leavers).
pub async fn list_active_colleagues(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    exclude_employee_id: Uuid,
) -> AppResult<Vec<crate::models::portal::PortalColleague>> {
    let rows = sqlx::query_as!(
        crate::models::portal::PortalColleague,
        r#"
        SELECT id, employee_number, full_name, department
        FROM employees
        WHERE company_id = $1
          AND id <> $2
          AND deleted_at IS NULL
          AND archived_at IS NULL
          AND is_active = TRUE
          AND date_resigned IS NULL
        ORDER BY full_name ASC, employee_number ASC
        "#,
        company_id,
        exclude_employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn insert_bulk_import_batch(
    conn: &mut sqlx::PgConnection,
    rows: &[serde_json::Value],
) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    for chunk in rows.chunks(1500) {
        sqlx::query(
            r#"INSERT INTO employees (
                    id, company_id, employee_number, full_name, ic_number, passport_number,
                    date_of_birth, gender, nationality, race, residency_status, marital_status,
                    email, phone, address_line1, address_line2, city, state, postcode,
                    department, designation, cost_centre, branch,
                    employment_type, date_joined, probation_start, probation_end,
                    basic_salary, hourly_rate, daily_rate,
                    bank_name, bank_account_number, bank_account_type,
                    tax_identification_number, epf_number, socso_number, eis_number,
                    working_spouse, num_children, epf_category, lindung_24h_opted_out,
                    socso_prior_contributor, eis_prior_contributor, is_tax_resident,
                    is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
                    bik_monthly_sen, vola_monthly_sen,
                    is_muslim, zakat_eligible, zakat_monthly_amount,
                    ptptn_monthly_amount, tabung_haji_amount,
                    payroll_group_id, salary_group,
                    created_by
                )
                SELECT
                    id, company_id, employee_number, full_name, ic_number, passport_number,
                    date_of_birth, gender, nationality, race, residency_status, marital_status,
                    email, phone, address_line1, address_line2, city, state, postcode,
                    department, designation, cost_centre, branch,
                    employment_type, date_joined, probation_start, probation_end,
                    basic_salary, hourly_rate, daily_rate,
                    bank_name, bank_account_number, bank_account_type,
                    tax_identification_number, epf_number, socso_number, eis_number,
                    working_spouse, num_children, epf_category, lindung_24h_opted_out,
                    socso_prior_contributor, eis_prior_contributor, is_tax_resident,
                    is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
                    bik_monthly_sen, vola_monthly_sen,
                    is_muslim, zakat_eligible, zakat_monthly_amount,
                    ptptn_monthly_amount, tabung_haji_amount,
                    payroll_group_id, salary_group,
                    created_by
                FROM jsonb_populate_recordset(NULL::employees, $1::jsonb)"#,
        )
        .bind(serde_json::Value::Array(chunk.to_vec()))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
