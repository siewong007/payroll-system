use std::collections::HashSet;

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::backup::CompanyExport;

// ─── Import writes ───
//
// A restored row is a faithful copy of the archived row, so it carries the
// archived row's own `created_at`/`updated_at` (and `joined_at`). The one
// exception is the live `companies` row on an overwrite: that row genuinely is
// being modified now, so `update_company` stamps the restore instant.
//
// Bulk table loads route through `bulk_insert_jsonb`, which accepts compile-time
// allowlisted `(table, columns)` descriptors and executes
// `INSERT INTO {table} ({columns}) SELECT {columns} FROM jsonb_populate_recordset(NULL::{table}, $1::jsonb)`
// in chunks of 1,500 rows.

/// Bulk-insert rows for an allowlisted backup table using `jsonb_populate_recordset`.
/// `table` and `columns` MUST come strictly from compile-time static constants.
pub async fn bulk_insert_jsonb(
    conn: &mut sqlx::PgConnection,
    table: &'static str,
    columns: &'static str,
    rows: &[serde_json::Value],
) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "INSERT INTO {table} ({columns}) SELECT {columns} FROM jsonb_populate_recordset(NULL::{table}, $1::jsonb)"
    );
    for chunk in rows.chunks(1500) {
        sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .bind(serde_json::Value::Array(chunk.to_vec()))
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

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
               allow_split_shifts=COALESCE($33, allow_split_shifts),
               festive_theme=COALESCE($34, festive_theme),
               festive_motion_enabled=COALESCE($35, festive_motion_enabled)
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
        c.festive_theme,
        c.festive_motion_enabled,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Create the restored company with pre-v1.1/v1.2 column fallbacks.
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
               allow_split_shifts, festive_theme, festive_motion_enabled)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,COALESCE($20, TRUE),$21,$22,
                       $23, COALESCE($24::varchar, 'Asia/Kuala_Lumpur'), COALESCE($25::varchar, 'none'),
                       COALESCE($26::varchar, 'none'), $27,
                       COALESCE($28::varchar, 'none'), COALESCE($29::boolean, TRUE),
                       COALESCE($30::varchar, 'none'), COALESCE($31::integer, 30),
                       $32, COALESCE($33::boolean, FALSE), COALESCE($34::varchar, 'none'),
                       COALESCE($35::boolean, FALSE),
                       COALESCE($36::varchar, 'inherit'), COALESCE($37::boolean, TRUE))"#,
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
        c.festive_theme,
        c.festive_motion_enabled,
    )
    .execute(executor)
    .await?;
    Ok(())
}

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

pub async fn existing_user_ids(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    ids: &[Uuid],
) -> AppResult<HashSet<Uuid>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let found = sqlx::query_scalar!(
        r#"SELECT id FROM users
           WHERE id = ANY($1)
             AND is_active = TRUE
             AND deleted_at IS NULL
             AND archived_at IS NULL
             AND (
                 company_id = $2
                 OR 'super_admin' = ANY(roles)
                 OR EXISTS (
                     SELECT 1 FROM user_companies uc
                     WHERE uc.user_id = users.id AND uc.company_id = $2
                 )
             )"#,
        ids,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(found.into_iter().collect())
}

pub async fn update_employee_managers(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    pairs: &[(Uuid, Uuid)],
) -> AppResult<()> {
    if pairs.is_empty() {
        return Ok(());
    }
    let emp_ids: Vec<Uuid> = pairs.iter().map(|(e, _)| *e).collect();
    let mgr_ids: Vec<Uuid> = pairs.iter().map(|(_, m)| *m).collect();
    sqlx::query!(
        r#"UPDATE employees
           SET manager_id = v.manager_id
           FROM UNNEST($2::uuid[], $3::uuid[]) AS v(id, manager_id)
           WHERE employees.id = v.id
             AND employees.company_id = $1"#,
        company_id,
        &emp_ids,
        &mgr_ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_merit_items_inactive(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE merit_items SET is_active = FALSE WHERE id = ANY($1)",
        ids,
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
