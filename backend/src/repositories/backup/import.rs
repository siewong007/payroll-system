use std::collections::HashSet;

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::backup::*;

// ─── Import writes ───
//
// A restored row is a faithful copy of the archived row, so it carries the
// archived row's own `created_at`/`updated_at` (and `joined_at`). Stamping the
// restore instant on every row instead — which is what these used to do — made
// each `ORDER BY created_at … LIMIT n` list return an arbitrary subset of a
// fully tied set, and left every restored claim `submitted_at` years before its
// own `created_at`. The one exception is the live `companies` row on an
// overwrite: that row genuinely is being modified now, so `update_company`
// still takes the restore instant.
//
// The service owns ID remapping, file restore, and the import transaction.

/// Lock and return the import target company's name inside the restore transaction
/// so concurrent overwrite restores serialize cleanly.
pub async fn lock_company_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<String>> {
    let name = sqlx::query_scalar!(
        "SELECT name FROM companies WHERE id = $1 FOR UPDATE",
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(name)
}

/// Return the explicit import target's name. Restore callers must choose this
/// target rather than deriving one from untrusted backup metadata.
pub async fn company_name(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<String>> {
    let name = sqlx::query_scalar::<_, String>("SELECT name FROM companies WHERE id = $1")
        .bind(company_id)
        .fetch_optional(executor)
        .await?;
    Ok(name)
}

/// Whether a company name is already in use, case-insensitively. A new-company
/// restore must not silently turn into an overwrite just because names match.
pub async fn company_name_exists(
    executor: impl Executor<'_, Database = Postgres>,
    name: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM companies WHERE LOWER(name) = LOWER($1))",
    )
    .bind(name)
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Overwrite the target company's own row from the archive.
///
/// The three attendance columns are COALESCEd rather than assigned: `NULL` here
/// means the archive predates their capture, and a restore that cannot speak to
/// a setting must not overwrite it. Assigning them unconditionally would move a
/// live Jakarta tenant onto MYT the moment an old archive was restored over it.
pub async fn update_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    c: &CompanyExport,
    now: OffsetDateTime,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE companies SET registration_number=$2, tax_number=$3, epf_number=$4, socso_code=$5,
               eis_code=$6, hrdf_number=$7, address_line1=$8, address_line2=$9, city=$10, state=$11,
               postcode=$12, country=$13, phone=$14, email=$15, logo_url=$16, hrdf_enabled=$17,
               unpaid_leave_divisor=$18, is_active=COALESCE($19, is_active), updated_at=$20,
               attendance_method=COALESCE($21, attendance_method),
               timezone=COALESCE($22, timezone),
               geofence_mode=COALESCE($23, geofence_mode),
               attendance_network_mode=COALESCE($24, attendance_network_mode),
               auto_absent_last_run_date=COALESCE($25, auto_absent_last_run_date),
               attendance_device_mode=COALESCE($26, attendance_device_mode),
               attendance_device_auto_approve_first=COALESCE($27, attendance_device_auto_approve_first),
               attendance_photo_mode=COALESCE($28, attendance_photo_mode),
               attendance_photo_retention_days=COALESCE($29, attendance_photo_retention_days),
               bank_originator_code=COALESCE($30, bank_originator_code),
               payslip_mask_sensitive=COALESCE($31, payslip_mask_sensitive),
               payslip_pdf_password_mode=COALESCE($32, payslip_pdf_password_mode),
               allow_split_shifts=COALESCE($33, allow_split_shifts)
               WHERE id = $1"#,
        id,
        c.registration_number,
        c.tax_number,
        c.epf_number,
        c.socso_code,
        c.eis_code,
        c.hrdf_number,
        c.address_line1,
        c.address_line2,
        c.city,
        c.state,
        c.postcode,
        c.country,
        c.phone,
        c.email,
        c.logo_url,
        c.hrdf_enabled,
        c.unpaid_leave_divisor,
        c.is_active,
        now,
        c.attendance_method,
        c.timezone,
        c.geofence_mode,
        c.attendance_network_mode,
        c.auto_absent_last_run_date,
        c.attendance_device_mode,
        c.attendance_device_auto_approve_first,
        c.attendance_photo_mode,
        c.attendance_photo_retention_days,
        c.bank_originator_code,
        c.payslip_mask_sensitive,
        c.payslip_pdf_password_mode,
        c.allow_split_shifts,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Create the restored company. `timezone`/`geofence_mode` are NOT NULL, so an
/// archive that predates their capture falls back to the same values
/// `provision_company_defaults` would have used.
pub async fn insert_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    c: &CompanyExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO companies (id, name, registration_number, tax_number, epf_number, socso_code,
               eis_code, hrdf_number, address_line1, address_line2, city, state, postcode, country,
               phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, is_active, created_at, updated_at,
               attendance_method, timezone, geofence_mode, attendance_network_mode, auto_absent_last_run_date,
               attendance_device_mode, attendance_device_auto_approve_first,
               attendance_photo_mode, attendance_photo_retention_days,
               bank_originator_code, payslip_mask_sensitive, payslip_pdf_password_mode,
               allow_split_shifts)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,COALESCE($20, TRUE),$21,$22,
                       $23, COALESCE($24::varchar, 'Asia/Kuala_Lumpur'), COALESCE($25::varchar, 'none'),
                       COALESCE($26::varchar, 'none'), $27,
                       COALESCE($28::varchar, 'none'), COALESCE($29::boolean, TRUE),
                       COALESCE($30::varchar, 'none'), COALESCE($31::integer, 30),
                       $32, COALESCE($33::boolean, FALSE), COALESCE($34::varchar, 'none'),
                       COALESCE($35::boolean, FALSE))"#,
        id,
        c.name,
        c.registration_number,
        c.tax_number,
        c.epf_number,
        c.socso_code,
        c.eis_code,
        c.hrdf_number,
        c.address_line1,
        c.address_line2,
        c.city,
        c.state,
        c.postcode,
        c.country,
        c.phone,
        c.email,
        c.logo_url,
        c.hrdf_enabled,
        c.unpaid_leave_divisor,
        c.is_active,
        c.created_at,
        c.updated_at,
        c.attendance_method,
        c.timezone,
        c.geofence_mode,
        c.attendance_network_mode,
        c.auto_absent_last_run_date,
        c.attendance_device_mode,
        c.attendance_device_auto_approve_first,
        c.attendance_photo_mode,
        c.attendance_photo_retention_days,
        c.bank_originator_code,
        c.payslip_mask_sensitive,
        c.payslip_pdf_password_mode,
        c.allow_split_shifts,
    )
    .execute(executor)
    .await?;
    Ok(())
}

// ─── Attendance configuration (restore-specific replace) ───
//
// `company_work_schedules` and `company_locations` are ON DELETE CASCADE from
// `companies`, so an overwrite restore — which keeps the `companies` row — does
// not reach them through `companies::delete_company_data`, and they are
// deliberately absent from that list (adding every cascade table there would
// also destroy the target's `audit_logs`). Replacing them is restore-specific
// behaviour, so these two deletes live here with the rest of the restore SQL.

pub async fn delete_company_work_schedules(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM company_work_schedules WHERE company_id = $1",
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_company_locations(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM company_locations WHERE company_id = $1",
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_company_work_schedule(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    ws: &CompanyWorkScheduleExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO company_work_schedules (id, company_id, name, start_time, end_time,
               grace_minutes, unpaid_break_minutes, half_day_hours, timezone, is_default, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)"#,
        id,
        company_id,
        ws.name,
        ws.start_time,
        ws.end_time,
        ws.grace_minutes,
        ws.unpaid_break_minutes,
        ws.half_day_hours,
        ws.timezone,
        ws.is_default,
        ws.created_at,
        ws.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_company_location(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    cl: &CompanyLocationExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO company_locations (id, company_id, name, latitude, longitude,
               radius_meters, is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"#,
        id,
        company_id,
        cl.name,
        cl.latitude,
        cl.longitude,
        cl.radius_meters,
        cl.is_active,
        cl.created_at,
        cl.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

// ─── Orphaned employee logins (overwrite restore) ───
//
// An overwrite hard-deletes `employees`, and `users_employee_tenant_fkey` is a
// column-scoped ON DELETE SET NULL: it nulls `users.employee_id` and leaves
// `company_id`, `roles` and `is_active` alone. `auth_service::linked_employee_active`
// treats a NULL link as "no employee to check", so anyone hired after the backup
// was taken keeps a working login with no employee record — and a leaver whose
// only block was `employees.is_active = false` becomes *unblocked*, because the
// row that made the guard fire is gone.
//
// The sweep is capture-then-deactivate rather than one blanket UPDATE:
// `update_user` can legitimately demote an administrator to `roles=['employee']`
// with no employee link at all, and a blanket sweep would lock that account out.
// Capturing first means only rows that held a link when the restore began can
// ever be named.

/// Every `employee`-role login this company's employees are linked to, captured
/// before the wipe.
///
/// `roles <@ ARRAY['employee']` is the same backstop `users::soft_delete_by_employee`
/// uses: an account holding an administrative role is never retired by employee
/// lifecycle, however its `employee_id` came to be set.
pub async fn employee_linked_login_ids(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id FROM users
        WHERE company_id = $1
          AND employee_id IS NOT NULL
          AND deleted_at IS NULL
          AND roles <@ ARRAY['employee']::VARCHAR(50)[]"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}

/// Deactivate the captured logins the restore did not re-link, returning the
/// ids actually deactivated so the caller can revoke their live access.
///
/// `is_active = FALSE` and deliberately not `deleted_at`: a tombstone is what
/// `provision_imported_employee_account` refuses to resurrect, so it would
/// permanently block a later restore of a *newer* backup from handing the
/// employee their account back. An inactive account is re-activatable from
/// Users.
pub async fn deactivate_unlinked_logins(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
) -> AppResult<Vec<Uuid>> {
    let deactivated = sqlx::query_scalar!(
        r#"UPDATE users SET is_active = FALSE, updated_at = NOW()
        WHERE id = ANY($1)
          AND employee_id IS NULL
          AND is_active = TRUE
          AND deleted_at IS NULL
        RETURNING id"#,
        ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(deactivated)
}

pub async fn insert_payroll_group(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    pg: &PayrollGroupExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_groups (id, company_id, name, description, cutoff_day, payment_day,
               is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"#,
        id,
        company_id,
        pg.name,
        pg.description,
        pg.cutoff_day,
        pg.payment_day,
        pg.is_active,
        pg.created_at,
        pg.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    payroll_group_id: Option<Uuid>,
    e: &EmployeeExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employees (id, company_id, employee_number, full_name, ic_number, passport_number,
               date_of_birth, gender, nationality, race, residency_status, marital_status,
               email, phone, address_line1, address_line2, city, state, postcode,
               department, designation, cost_centre, branch, employment_type,
               date_joined, probation_start, probation_end, confirmation_date,
               date_resigned, resignation_reason,
               basic_salary, hourly_rate, daily_rate,
               bank_name, bank_account_number, bank_account_type,
               tax_identification_number, epf_number, socso_number, eis_number,
               working_spouse, num_children, epf_category,
               is_muslim, zakat_eligible, zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
               hrdf_contribution, payroll_group_id, salary_group,
               is_active, deleted_at, created_at, updated_at, archived_at,
               lindung_24h_opted_out, socso_prior_contributor, eis_prior_contributor, is_tax_resident,
               is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu,
               bik_monthly_sen, vola_monthly_sen)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8::text::gender_type,$9,$10::text::race_type,$11::text::residency_status,$12::text::marital_status,$13,$14,$15,$16,$17,$18,$19,$20,
                       $21,$22,$23,$24::text::employment_type,$25,$26,$27,$28,$29,$30,$31,$32,$33,$34,$35,$36,$37,$38,
                       $39,$40,$41,$42,$43,$44,$45,$46,$47,$48,$49,$50,$51,COALESCE($52, TRUE),$53,$54,$55,$56,
                       COALESCE($57, FALSE), COALESCE($58, FALSE), COALESCE($59, FALSE), COALESCE($60, TRUE),
                       COALESCE($61, FALSE), COALESCE($62, FALSE), COALESCE($63, 0), COALESCE($64, 0),
                       COALESCE($65, 0::bigint), COALESCE($66, 0::bigint))"#,
        id,
        company_id,
        e.employee_number,
        e.full_name,
        e.ic_number,
        e.passport_number,
        e.date_of_birth,
        e.gender,
        e.nationality,
        e.race,
        e.residency_status,
        e.marital_status,
        e.email,
        e.phone,
        e.address_line1,
        e.address_line2,
        e.city,
        e.state,
        e.postcode,
        e.department,
        e.designation,
        e.cost_centre,
        e.branch,
        e.employment_type,
        e.date_joined,
        e.probation_start,
        e.probation_end,
        e.confirmation_date,
        e.date_resigned,
        e.resignation_reason,
        e.basic_salary,
        e.hourly_rate,
        e.daily_rate,
        e.bank_name,
        e.bank_account_number,
        e.bank_account_type,
        e.tax_identification_number,
        e.epf_number,
        e.socso_number,
        e.eis_number,
        e.working_spouse,
        e.num_children,
        e.epf_category,
        e.is_muslim,
        e.zakat_eligible,
        e.zakat_monthly_amount,
        e.ptptn_monthly_amount,
        e.tabung_haji_amount,
        e.hrdf_contribution,
        payroll_group_id,
        e.salary_group,
        e.is_active,
        e.deleted_at,
        e.created_at,
        e.updated_at,
        e.archived_at,
        e.lindung_24h_opted_out,
        e.socso_prior_contributor,
        e.eis_prior_contributor,
        e.is_tax_resident,
        e.is_disabled,
        e.spouse_disabled,
        e.num_disabled_children,
        e.num_children_18_plus_edu,
        e.bik_monthly_sen,
        e.vola_monthly_sen,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee_allowance(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    pay_component_id: Option<Uuid>,
    a: &EmployeeAllowanceExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_allowances (id, employee_id, company_id, pay_component_id, category, name, description, amount,
               is_taxable, is_recurring, effective_from, effective_to, is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,COALESCE($13, TRUE),$14,$15)"#,
        id,
        employee_id,
        company_id,
        pay_component_id,
        a.category,
        a.name,
        a.description,
        a.amount,
        a.is_taxable,
        a.is_recurring,
        a.effective_from,
        a.effective_to,
        a.is_active,
        a.created_at,
        a.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_salary_history(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    s: &SalaryHistoryExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO salary_history (id, employee_id, company_id, old_salary, new_salary, effective_date, reason, change_type, notes, approved_by, approved_at, created_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,COALESCE($8, 'adjustment'),$9,$10,$11,$12)"#,
        id,
        employee_id,
        company_id,
        s.old_salary,
        s.new_salary,
        s.effective_date,
        s.reason,
        s.change_type,
        s.notes,
        None::<Uuid>,
        s.approved_at,
        s.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_tp3_record(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    t: &Tp3RecordExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO tp3_records (id, employee_id, company_id, tax_year, previous_employer_name,
               previous_income_ytd, previous_epf_ytd, previous_pcb_ytd, previous_socso_ytd,
               previous_zakat_ytd, created_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"#,
        id,
        employee_id,
        company_id,
        t.tax_year,
        t.previous_employer_name,
        t.previous_income_ytd,
        t.previous_epf_ytd,
        t.previous_pcb_ytd,
        t.previous_socso_ytd,
        t.previous_zakat_ytd,
        t.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_leave_type(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    lt: &LeaveTypeExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_types (id, company_id, name, description, default_days, is_paid, is_active,
               max_carry_forward, carry_forward_expiry_months, is_system,
               count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
               created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)"#,
        id,
        company_id,
        lt.name,
        lt.description,
        lt.default_days,
        lt.is_paid,
        lt.is_active,
        lt.max_carry_forward,
        lt.carry_forward_expiry_months,
        lt.is_system,
        lt.count_mode,
        lt.prorate_mid_year,
        lt.requires_attachment,
        lt.tenure_tiers,
        lt.created_at,
        lt.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_leave_balance(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    leave_type_id: Uuid,
    lb: &LeaveBalanceExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_balances (id, employee_id, leave_type_id, year,
               entitled_days, taken_days, pending_days, carried_forward, carry_forward_expires_at,
               created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"#,
        id,
        employee_id,
        leave_type_id,
        lb.year,
        lb.entitled_days,
        lb.taken_days,
        lb.pending_days,
        lb.carried_forward,
        lb.carry_forward_expires_at,
        lb.created_at,
        lb.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_leave_request(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    leave_type_id: Uuid,
    lr: &LeaveRequestExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_requests (id, employee_id, company_id, leave_type_id,
               start_date, end_date, days, half_day_session, year_allocations, reason, status, review_notes,
               attachment_url, attachment_name, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)"#,
        id,
        employee_id,
        company_id,
        leave_type_id,
        lr.start_date,
        lr.end_date,
        lr.days,
        lr.half_day_session,
        lr.year_allocations,
        lr.reason,
        lr.status,
        lr.review_notes,
        lr.attachment_url,
        lr.attachment_name,
        lr.created_at,
        lr.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_claim(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    payroll_run_id: Option<Uuid>,
    cl: &ClaimExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO claims (id, employee_id, company_id, title, description, amount, category,
               receipt_url, receipt_file_name, expense_date, status, submitted_at, payroll_run_id,
               review_notes, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)"#,
        id,
        employee_id,
        company_id,
        cl.title,
        cl.description,
        cl.amount,
        cl.category,
        cl.receipt_url,
        cl.receipt_file_name,
        cl.expense_date,
        cl.status,
        cl.submitted_at,
        payroll_run_id,
        cl.review_notes,
        cl.created_at,
        cl.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    payroll_run_id: Option<Uuid>,
    ot: &OvertimeExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO overtime_applications (id, employee_id, company_id, ot_date, start_time,
               end_time, hours, ot_type, reason, status, payroll_run_id, review_notes, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)"#,
        id,
        employee_id,
        company_id,
        ot.ot_date,
        ot.start_time,
        ot.end_time,
        ot.hours,
        ot.ot_type,
        ot.reason,
        ot.status,
        payroll_run_id,
        ot.review_notes,
        ot.created_at,
        ot.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Backfill historical paid overtime applications imported from pre-1038 archives
/// (`status = 'approved'`, `payroll_run_id IS NULL`) using exact `payroll_entries`
/// linkage first and payroll run date-window coverage as legacy fallback.
pub async fn backfill_restored_overtime_runs(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE overtime_applications oa
           SET status = 'processed',
               payroll_run_id = pe.payroll_run_id
           FROM payroll_entries pe
           WHERE oa.company_id = $1
             AND pe.company_id = oa.company_id
             AND pe.overtime_application_id = oa.id
             AND pe.is_processed = TRUE
             AND pe.payroll_run_id IS NOT NULL
             AND oa.status = 'approved'
             AND oa.payroll_run_id IS NULL"#,
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        r#"UPDATE overtime_applications oa
           SET status = 'processed',
               payroll_run_id = match_run.payroll_run_id
           FROM (
               SELECT DISTINCT ON (oa2.id)
                      oa2.id AS ot_id,
                      pr.id AS payroll_run_id
               FROM overtime_applications oa2
               JOIN payroll_items pi ON pi.employee_id = oa2.employee_id
               JOIN payroll_runs pr ON pr.id = pi.payroll_run_id
               WHERE oa2.company_id = $1
                 AND oa2.status = 'approved'
                 AND oa2.payroll_run_id IS NULL
                 AND pr.company_id = $1
                 AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
                 AND oa2.ot_date BETWEEN pr.period_start AND pr.period_end
               ORDER BY oa2.id, pr.period_start DESC, pr.created_at DESC
           ) AS match_run
           WHERE oa.id = match_run.ot_id
             AND oa.company_id = $1"#,
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn insert_payroll_run(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    payroll_group_id: Uuid,
    status: &str,
    processed_by: Option<Uuid>,
    pr: &PayrollRunExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_runs (id, company_id, payroll_group_id, period_year, period_month,
               period_start, period_end, pay_date, status,
               total_gross, total_net, total_employer_cost,
               total_epf_employee, total_epf_employer,
               total_socso_employee, total_socso_employer,
               total_eis_employee, total_eis_employer,
               total_pcb, total_zakat, employee_count, version, notes,
               created_at, updated_at, cancelled_at, cancel_reason, calculation_snapshot,
               tax_year, contribution_year, contribution_month,
               total_lindung_24h_employee, total_cp38,
               calculation_mode, external_source_system, external_source_sha256,
               external_review_notes, processed_by)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9::text::payroll_status,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25::timestamptz,
                       CASE WHEN $9 = 'cancelled' THEN COALESCE($26::timestamptz, $25::timestamptz) ELSE $26::timestamptz END, $27, $28,
                       COALESCE($29::integer, EXTRACT(YEAR FROM $8::date)::integer),
                       COALESCE($30::integer, $4),
                       COALESCE($31::integer, $5),
                       $32, $33,
                       COALESCE($34::text, 'engine'),
                       $35, $36, $37, $38)"#,
        id,
        company_id,
        payroll_group_id,
        pr.period_year,
        pr.period_month,
        pr.period_start,
        pr.period_end,
        pr.pay_date,
        status,
        pr.total_gross,
        pr.total_net,
        pr.total_employer_cost,
        pr.total_epf_employee,
        pr.total_epf_employer,
        pr.total_socso_employee,
        pr.total_socso_employer,
        pr.total_eis_employee,
        pr.total_eis_employer,
        pr.total_pcb,
        pr.total_zakat,
        pr.employee_count,
        pr.version,
        pr.notes,
        pr.created_at,
        pr.updated_at,
        pr.cancelled_at,
        pr.cancel_reason,
        pr.calculation_snapshot,
        pr.tax_year,
        pr.contribution_year,
        pr.contribution_month,
        pr.total_lindung_24h_employee,
        pr.total_cp38,
        pr.calculation_mode.as_deref(),
        pr.external_source_system.as_deref(),
        pr.external_source_sha256.as_deref(),
        pr.external_review_notes.as_deref(),
        processed_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_payroll_item(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    payroll_run_id: Uuid,
    employee_id: Uuid,
    bank_name: Option<&str>,
    bank_account_number: Option<&str>,
    bank_account_type: Option<&str>,
    pi: &PayrollItemExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_items (id, payroll_run_id, employee_id,
               basic_salary, gross_salary, taxable_gross, total_allowances, total_overtime,
               total_bonus, total_commission, total_claims,
               epf_employee, epf_employer, socso_employee, socso_employer,
               eis_employee, eis_employer, lindung_24h_employee, pcb_amount, cp38_amount, zakat_amount,
               ptptn_amount, tabung_haji_amount,
               total_loan_deductions, total_other_deductions,
               unpaid_leave_deduction, unpaid_leave_days,
               total_deductions, net_salary, employer_cost,
               ytd_gross, ytd_epf_employee, ytd_pcb, ytd_cp38,
               ytd_socso_employee, ytd_eis_employee, ytd_lindung_24h_employee, ytd_zakat, ytd_net,
               working_days, days_worked, is_prorated,
               bank_name, bank_account_number, bank_account_type,
               created_at, updated_at,
               epf_wage, socso_wage, eis_wage, hrdf_wage, hrdf_levy)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,
                       $21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32,$33,$34,$35,$36,$37,$38,$39,$40,$41,$42,$43,$44,$45,$46,$47,
                       $48,$49,$50,$51,COALESCE($52, 0::bigint))"#,
        id,
        payroll_run_id,
        employee_id,
        pi.basic_salary,
        pi.gross_salary,
        pi.taxable_gross,
        pi.total_allowances,
        pi.total_overtime,
        pi.total_bonus,
        pi.total_commission,
        pi.total_claims,
        pi.epf_employee,
        pi.epf_employer,
        pi.socso_employee,
        pi.socso_employer,
        pi.eis_employee,
        pi.eis_employer,
        pi.lindung_24h_employee,
        pi.pcb_amount,
        pi.cp38_amount,
        pi.zakat_amount,
        pi.ptptn_amount,
        pi.tabung_haji_amount,
        pi.total_loan_deductions,
        pi.total_other_deductions,
        pi.unpaid_leave_deduction,
        pi.unpaid_leave_days,
        pi.total_deductions,
        pi.net_salary,
        pi.employer_cost,
        pi.ytd_gross,
        pi.ytd_epf_employee,
        pi.ytd_pcb,
        pi.ytd_cp38,
        pi.ytd_socso_employee,
        pi.ytd_eis_employee,
        pi.ytd_lindung_24h_employee,
        pi.ytd_zakat,
        pi.ytd_net,
        pi.working_days,
        pi.days_worked,
        pi.is_prorated,
        bank_name,
        bank_account_number,
        bank_account_type,
        pi.created_at,
        pi.updated_at,
        pi.epf_wage,
        pi.socso_wage,
        pi.eis_wage,
        pi.hrdf_wage,
        pi.hrdf_levy,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_payroll_item_detail(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    payroll_item_id: Uuid,
    pay_component_id: Option<Uuid>,
    pid: &PayrollItemDetailExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_item_details (id, payroll_item_id, pay_component_id, category, item_type,
               description, amount, is_taxable, is_statutory, created_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        id,
        payroll_item_id,
        pay_component_id,
        pid.category,
        pid.item_type,
        pid.description,
        pid.amount,
        pid.is_taxable,
        pid.is_statutory,
        pid.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_payroll_entry(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    pay_component_id: Option<Uuid>,
    payroll_run_id: Option<Uuid>,
    overtime_application_id: Option<Uuid>,
    leave_request_id: Option<Uuid>,
    pe: &PayrollEntryExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_entries (id, employee_id, company_id, pay_component_id, period_year, period_month,
               category, item_type, description, amount, quantity, rate,
               is_taxable, is_processed, payroll_run_id,
               overtime_application_id, leave_request_id, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,COALESCE($13, TRUE),COALESCE($14, FALSE),$15,$16,$17,$18,$19)"#,
        id,
        employee_id,
        company_id,
        pay_component_id,
        pe.period_year,
        pe.period_month,
        pe.category,
        pe.item_type,
        pe.description,
        pe.amount,
        pe.quantity,
        pe.rate,
        pe.is_taxable,
        pe.is_processed,
        payroll_run_id,
        overtime_application_id,
        leave_request_id,
        pe.created_at,
        pe.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_document_category(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    dc: &DocumentCategoryExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO document_categories (id, company_id, name, description, is_active, created_at)
               VALUES ($1,$2,$3,$4,$5,$6)"#,
        id,
        company_id,
        dc.name,
        dc.description,
        dc.is_active,
        dc.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_document(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    category_id: Option<Uuid>,
    d: &DocumentExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO documents (id, company_id, employee_id, category_id, title, description,
               file_name, file_url, file_size, mime_type, status,
               issue_date, expiry_date, is_confidential, tags,
               deleted_at, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11::text::document_status,$12,$13,COALESCE($14, FALSE),$15,$16,$17,$18)"#,
        id,
        company_id,
        employee_id,
        category_id,
        d.title,
        d.description,
        d.file_name,
        d.file_url,
        d.file_size,
        d.mime_type,
        d.status,
        d.issue_date,
        d.expiry_date,
        d.is_confidential,
        d.tags,
        d.deleted_at,
        d.created_at,
        d.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_team(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    t: &TeamExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO teams (id, company_id, name, description, tag, is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"#,
        id,
        company_id,
        t.name,
        t.description,
        t.tag,
        t.is_active,
        t.created_at,
        t.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_team_member(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    team_id: Uuid,
    employee_id: Uuid,
    tm: &TeamMemberExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO team_members (id, team_id, employee_id, role, joined_at)
               VALUES ($1,$2,$3,$4,$5)"#,
        id,
        team_id,
        employee_id,
        tm.role,
        tm.joined_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_holiday(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    h: &HolidayExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO holidays (id, company_id, name, date, holiday_type, description,
               is_recurring, state, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        id,
        company_id,
        h.name,
        h.date,
        h.holiday_type,
        h.description,
        h.is_recurring,
        h.state,
        h.created_at,
        h.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_working_day_config(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    w: &WorkingDayConfigExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO working_day_config (id, company_id, day_of_week, is_working_day, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6)"#,
        id,
        company_id,
        w.day_of_week,
        w.is_working_day,
        w.created_at,
        w.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_email_template(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    et: &EmailTemplateExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO email_templates (id, company_id, name, letter_type, subject, body_html,
               is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"#,
        id,
        company_id,
        et.name,
        et.letter_type,
        et.subject,
        et.body_html,
        et.is_active,
        et.created_at,
        et.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_company_setting(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    cs: &CompanySettingExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO company_settings (id, company_id, category, key, value, label, description, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"#,
        id,
        company_id,
        cs.category,
        cs.key,
        cs.value,
        cs.label,
        cs.description,
        cs.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_code_item(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    ci: &CodeItemExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO code_items (id, company_id, group_code, code, label, labels_i18n, metadata,
               sort_order, is_system, is_active, effective_from, effective_to, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)"#,
        id,
        company_id,
        ci.group_code,
        ci.code,
        ci.label,
        ci.labels_i18n,
        ci.metadata,
        ci.sort_order,
        ci.is_system,
        ci.is_active,
        ci.effective_from,
        ci.effective_to,
        ci.created_at,
        ci.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_pay_component(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    pc: &PayComponentExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO pay_components (id, company_id, code, name, description, category, item_type,
               subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
               tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
               sort_order, is_system, is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)"#,
        id,
        company_id,
        pc.code,
        pc.name,
        pc.description,
        pc.category,
        pc.item_type,
        pc.subject_to_epf,
        pc.subject_to_socso,
        pc.subject_to_eis,
        pc.subject_to_pcb,
        pc.subject_to_hrdf,
        pc.tax_exempt_cap_sen,
        pc.proration_mode,
        pc.ea_form_box,
        pc.gl_account_code,
        pc.sort_order,
        pc.is_system,
        pc.is_active,
        pc.created_at,
        pc.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn existing_user_ids(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
) -> AppResult<HashSet<Uuid>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let found = sqlx::query_scalar!("SELECT id FROM users WHERE id = ANY($1)", ids)
        .fetch_all(executor)
        .await?;
    Ok(found.into_iter().collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_employee_tp1_claim(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    created_by: Option<Uuid>,
    c: &EmployeeTp1ClaimExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_tp1_claims (id, company_id, employee_id, tax_year, claim_month,
               relief_code, amount_sen, description, source_reference, created_by, created_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"#,
        id,
        company_id,
        employee_id,
        c.tax_year,
        c.claim_month,
        c.relief_code,
        c.amount_sen,
        c.description,
        c.source_reference,
        created_by,
        c.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee_cp38_directive(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    created_by: Option<Uuid>,
    d: &EmployeeCp38DirectiveExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_cp38_directives (id, company_id, employee_id, tax_year,
               directive_reference, monthly_amount, start_month, end_month, is_active, notes,
               created_by, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)"#,
        id,
        company_id,
        employee_id,
        d.tax_year,
        d.directive_reference,
        d.monthly_amount,
        d.start_month,
        d.end_month,
        d.is_active,
        d.notes,
        created_by,
        d.created_at,
        d.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_opening_balance_batch(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    status: &str,
    imported_by: Uuid,
    reconciled_by: Option<Uuid>,
    reconciled_at: Option<OffsetDateTime>,
    b: &OpeningBalanceBatchExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_opening_balance_batches (id, company_id, tax_year, as_of_month,
               source_system, source_filename, source_sha256, status, employee_count,
               control_total_gross, control_total_taxable_gross, control_total_pcb,
               control_total_epf_employee, control_total_epf_employer,
               control_total_socso_employee, control_total_socso_employer,
               control_total_eis_employee, control_total_eis_employer,
               control_total_lindung_24h_employee, control_total_cp38, control_total_zakat,
               notes, imported_by, imported_at, reconciled_by, reconciled_at,
               reconciliation_notes, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29)"#,
        id,
        company_id,
        b.tax_year,
        b.as_of_month,
        b.source_system,
        b.source_filename,
        b.source_sha256,
        status,
        b.employee_count,
        b.control_total_gross,
        b.control_total_taxable_gross,
        b.control_total_pcb,
        b.control_total_epf_employee,
        b.control_total_epf_employer,
        b.control_total_socso_employee,
        b.control_total_socso_employer,
        b.control_total_eis_employee,
        b.control_total_eis_employer,
        b.control_total_lindung_24h_employee,
        b.control_total_cp38,
        b.control_total_zakat,
        b.notes,
        imported_by,
        b.imported_at,
        reconciled_by,
        reconciled_at,
        b.reconciliation_notes,
        b.created_at,
        b.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee_opening_balance(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    batch_id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    ob: &EmployeeOpeningBalanceExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_opening_balances (id, batch_id, company_id, employee_id, tax_year,
               as_of_month, months_worked, basic_ytd, allowances_ytd, bonus_ytd, commission_ytd,
               overtime_ytd, unpaid_leave_ytd, non_taxable_ytd, gross_ytd, taxable_gross_ytd,
               epf_employee_ytd, epf_employer_ytd, socso_employee_ytd, socso_employer_ytd,
               eis_employee_ytd, eis_employer_ytd, lindung_24h_employee_ytd,
               pcb_ytd, cp38_ytd, zakat_ytd, net_ytd, tp1_relief_ytd,
               source_reference, raw_source_json, created_at, staged_side_effects)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32)"#,
        id,
        batch_id,
        company_id,
        employee_id,
        ob.tax_year,
        ob.as_of_month,
        ob.months_worked,
        ob.basic_ytd,
        ob.allowances_ytd,
        ob.bonus_ytd,
        ob.commission_ytd,
        ob.overtime_ytd,
        ob.unpaid_leave_ytd,
        ob.non_taxable_ytd,
        ob.gross_ytd,
        ob.taxable_gross_ytd,
        ob.epf_employee_ytd,
        ob.epf_employer_ytd,
        ob.socso_employee_ytd,
        ob.socso_employer_ytd,
        ob.eis_employee_ytd,
        ob.eis_employer_ytd,
        ob.lindung_24h_employee_ytd,
        ob.pcb_ytd,
        ob.cp38_ytd,
        ob.zakat_ytd,
        ob.net_ytd,
        ob.tp1_relief_ytd,
        ob.source_reference,
        ob.raw_source_json,
        ob.created_at,
        ob.staged_side_effects,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_shift_template(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    st: &ShiftTemplateExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO shift_templates (id, company_id, name, start_time, end_time, grace_minutes,
               unpaid_break_minutes, is_open, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        id,
        company_id,
        st.name,
        st.start_time,
        st.end_time,
        st.grace_minutes,
        st.unpaid_break_minutes,
        st.is_open,
        st.created_at,
        st.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_employee_work_schedule(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    shift_template_id: Option<Uuid>,
    created_by: Option<Uuid>,
    ws: &EmployeeWorkScheduleExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_work_schedules (id, employee_id, company_id, day_of_week, start_time,
               end_time, grace_minutes, is_active, effective_from, is_day_off, shift_template_id,
               created_by, is_open, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)"#,
        id,
        employee_id,
        company_id,
        ws.day_of_week,
        ws.start_time,
        ws.end_time,
        ws.grace_minutes,
        ws.is_active,
        ws.effective_from,
        ws.is_day_off,
        shift_template_id,
        created_by,
        ws.is_open,
        ws.created_at,
        ws.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee_shift_off_day(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    created_by: Option<Uuid>,
    sd: &EmployeeShiftOffDayExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_shift_off_days (id, company_id, employee_id, work_date, created_by, created_at)
               VALUES ($1,$2,$3,$4,$5,$6)"#,
        id,
        company_id,
        employee_id,
        sd.work_date,
        created_by,
        sd.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_employee_dated_shift(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    shift_template_id: Option<Uuid>,
    created_by: Option<Uuid>,
    ds: &EmployeeDatedShiftExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_dated_shifts (company_id, employee_id, work_date, is_active, is_open,
               start_time, end_time, grace_minutes, shift_template_id, created_by)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        company_id,
        employee_id,
        ds.work_date,
        ds.is_active,
        ds.is_open,
        ds.start_time,
        ds.end_time,
        ds.grace_minutes,
        shift_template_id,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_holiday_exception(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    holiday_id: Uuid,
    created_by: Option<Uuid>,
    he: &HolidayExceptionExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO holiday_exceptions (id, company_id, holiday_id, occurrence_year,
               override_date, override_name, override_holiday_type, override_description,
               created_at, created_by)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        id,
        company_id,
        holiday_id,
        he.occurrence_year,
        he.override_date,
        he.override_name,
        he.override_holiday_type,
        he.override_description,
        he.created_at,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_merit_item(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    is_active: bool,
    mi: &MeritItemExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO merit_items (id, company_id, department, polarity, name, score_mode,
               points, guidance, template_key, sort_order, is_active, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)"#,
        id,
        company_id,
        mi.department,
        mi.polarity,
        mi.name,
        mi.score_mode,
        mi.points,
        mi.guidance,
        mi.template_key,
        mi.sort_order,
        is_active,
        mi.created_at,
        mi.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_merit_item_active(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    is_active: bool,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE merit_items SET is_active = $2 WHERE id = $1",
        id,
        is_active,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_merit_entry(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    item_id: Uuid,
    recorded_by: Option<Uuid>,
    me: &MeritEntryExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO merit_entries (id, company_id, employee_id, item_id, occurred_on,
               quantity, points_applied, note, recorded_by, created_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        id,
        company_id,
        employee_id,
        item_id,
        me.occurred_on,
        me.quantity,
        me.points_applied,
        me.note,
        recorded_by,
        me.created_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_company_network(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    approved_by: Option<Uuid>,
    cn: &CompanyNetworkExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO company_networks (id, company_id, label, network, prefix_len, is_active,
               approved_by, approved_at, learned_from_observation, created_at, updated_at)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"#,
        id,
        company_id,
        cn.label,
        cn.network,
        cn.prefix_len,
        cn.is_active,
        approved_by,
        cn.approved_at,
        cn.learned_from_observation,
        cn.created_at,
        cn.updated_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_user_group(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    created_by: Option<Uuid>,
    updated_by: Option<Uuid>,
    ug: &UserGroupExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO user_groups (id, company_id, name, description, is_active,
               created_at, updated_at, created_by, updated_by)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"#,
        id,
        company_id,
        ug.name,
        ug.description,
        ug.is_active,
        ug.created_at,
        ug.updated_at,
        created_by,
        updated_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_user_group_permission(
    executor: impl Executor<'_, Database = Postgres>,
    group_id: Uuid,
    granted_by: Option<Uuid>,
    ugp: &UserGroupPermissionExport,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO user_group_permissions (group_id, permission, granted_at, granted_by)
               VALUES ($1,$2,$3,$4)"#,
        group_id,
        ugp.permission,
        ugp.granted_at,
        granted_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}
