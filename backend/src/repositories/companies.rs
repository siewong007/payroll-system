//! Data access for the `companies` table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::company::{Company, CreateCompanyRequest, UpdateCompanyRequest};

/// Create the idempotent payroll, leave, schedule, and settings baseline that
/// makes a new tenant usable without demo seed data.
pub async fn provision_defaults(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    actor_id: Option<Uuid>,
) -> AppResult<()> {
    sqlx::query("SELECT public.provision_company_defaults($1, $2)")
        .bind(company_id)
        .bind(actor_id)
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<Company>> {
    let company = sqlx::query_as!(
        Company,
        "SELECT id, name, registration_number, tax_number, epf_number, socso_code, eis_code, hrdf_number, address_line1, address_line2, city, state, postcode, country, phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, bank_originator_code, payslip_mask_sensitive, payslip_pdf_password_mode, festive_theme, festive_motion_enabled, is_active, created_at, updated_at, created_by, updated_by FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(company)
}

pub async fn list(executor: impl Executor<'_, Database = Postgres>) -> AppResult<Vec<Company>> {
    let companies = sqlx::query_as!(
        Company,
        "SELECT id, name, registration_number, tax_number, epf_number, socso_code, eis_code, hrdf_number, address_line1, address_line2, city, state, postcode, country, phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, bank_originator_code, payslip_mask_sensitive, payslip_pdf_password_mode, festive_theme, festive_motion_enabled, is_active, created_at, updated_at, created_by, updated_by FROM companies ORDER BY name ASC"
    )
    .fetch_all(executor)
    .await?;
    Ok(companies)
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    req: &CreateCompanyRequest,
    created_by: Uuid,
) -> AppResult<Company> {
    let company = sqlx::query_as!(
        Company,
        r#"INSERT INTO companies (name, registration_number, tax_number, email, phone, created_by, updated_by)
        VALUES ($1, $2, $3, $4, $5, $6, $6)
        RETURNING id, name, registration_number, tax_number, epf_number, socso_code, eis_code, hrdf_number, address_line1, address_line2, city, state, postcode, country, phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, bank_originator_code, payslip_mask_sensitive, payslip_pdf_password_mode, festive_theme, festive_motion_enabled, is_active, created_at, updated_at, created_by, updated_by"#,
        req.name,
        req.registration_number,
        req.tax_number,
        req.email,
        req.phone,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(company)
}

pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    req: &UpdateCompanyRequest,
    updated_by: Uuid,
) -> AppResult<Option<Company>> {
    let company = sqlx::query_as!(
        Company,
        r#"UPDATE companies SET
            name = COALESCE($2, name),
            registration_number = CASE WHEN $3::text IS NULL THEN registration_number ELSE NULLIF(BTRIM($3), '') END,
            tax_number = CASE WHEN $4::text IS NULL THEN tax_number ELSE NULLIF(BTRIM($4), '') END,
            epf_number = CASE WHEN $5::text IS NULL THEN epf_number ELSE NULLIF(BTRIM($5), '') END,
            socso_code = CASE WHEN $6::text IS NULL THEN socso_code ELSE NULLIF(BTRIM($6), '') END,
            eis_code = CASE WHEN $7::text IS NULL THEN eis_code ELSE NULLIF(BTRIM($7), '') END,
            hrdf_number = CASE WHEN $8::text IS NULL THEN hrdf_number ELSE NULLIF(BTRIM($8), '') END,
            address_line1 = CASE WHEN $9::text IS NULL THEN address_line1 ELSE NULLIF(BTRIM($9), '') END,
            address_line2 = CASE WHEN $10::text IS NULL THEN address_line2 ELSE NULLIF(BTRIM($10), '') END,
            city = CASE WHEN $11::text IS NULL THEN city ELSE NULLIF(BTRIM($11), '') END,
            state = CASE WHEN $12::text IS NULL THEN state ELSE NULLIF(BTRIM($12), '') END,
            postcode = CASE WHEN $13::text IS NULL THEN postcode ELSE NULLIF(BTRIM($13), '') END,
            country = CASE WHEN $14::text IS NULL THEN country ELSE NULLIF(BTRIM($14), '') END,
            phone = CASE WHEN $15::text IS NULL THEN phone ELSE NULLIF(BTRIM($15), '') END,
            email = CASE WHEN $16::text IS NULL THEN email ELSE NULLIF(BTRIM($16), '') END,
            logo_url = CASE WHEN $17::text IS NULL THEN logo_url ELSE NULLIF(BTRIM($17), '') END,
            hrdf_enabled = COALESCE($18, hrdf_enabled),
            unpaid_leave_divisor = CASE WHEN COALESCE($21, FALSE) THEN NULL ELSE COALESCE($19, unpaid_leave_divisor) END,
            bank_originator_code = CASE WHEN $22::text IS NULL THEN bank_originator_code ELSE NULLIF(BTRIM($22), '') END,
            payslip_mask_sensitive = COALESCE($23, payslip_mask_sensitive),
            payslip_pdf_password_mode = COALESCE($24, payslip_pdf_password_mode),
            festive_theme = COALESCE($25, festive_theme),
            festive_motion_enabled = COALESCE($26, festive_motion_enabled),
            updated_by = $20,
            updated_at = NOW()
        WHERE id = $1
        RETURNING id, name, registration_number, tax_number, epf_number, socso_code, eis_code, hrdf_number, address_line1, address_line2, city, state, postcode, country, phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, bank_originator_code, payslip_mask_sensitive, payslip_pdf_password_mode, festive_theme, festive_motion_enabled, is_active, created_at, updated_at, created_by, updated_by"#,
        company_id,
        req.name,
        req.registration_number,
        req.tax_number,
        req.epf_number,
        req.socso_code,
        req.eis_code,
        req.hrdf_number,
        req.address_line1,
        req.address_line2,
        req.city,
        req.state,
        req.postcode,
        req.country,
        req.phone,
        req.email,
        req.logo_url,
        req.hrdf_enabled,
        req.unpaid_leave_divisor,
        updated_by,
        req.clear_unpaid_leave_divisor,
        req.bank_originator_code,
        req.payslip_mask_sensitive,
        req.payslip_pdf_password_mode,
        req.festive_theme,
        req.festive_motion_enabled,
    )
    .fetch_optional(executor)
    .await?;
    Ok(company)
}

/// The contractual paid days per month an unpaid-leave deduction divides by.
///
/// `NULL` means the company has not set one, and the caller falls back to the
/// calendar's working-day count for the leave month. The column carried a
/// default of 26 and was read by nothing at all, so wiring it in without
/// clearing it first would have silently changed every tenant's deduction;
/// migration 1017 blanks it for that reason.
pub async fn get_unpaid_leave_divisor(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<i32>> {
    let divisor = sqlx::query_scalar!(
        "SELECT unpaid_leave_divisor FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_optional(executor)
    .await?
    .flatten();
    Ok(divisor)
}

/// The company's attendance-method override, if any (flattened from the nullable column).
pub async fn get_attendance_method(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<String>> {
    let method = sqlx::query_scalar!(
        "SELECT attendance_method FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_optional(executor)
    .await?
    .flatten();
    Ok(method)
}

pub async fn set_attendance_method(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    method: Option<&str>,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE companies SET attendance_method = $1 WHERE id = $2",
        method,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The company's geofence mode (`none`/`warn`/`enforce`); `None` if the company is absent.
pub async fn get_geofence_mode(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<String>> {
    let mode = sqlx::query_scalar!(
        "SELECT geofence_mode FROM companies WHERE id = $1",
        company_id
    )
    .fetch_optional(executor)
    .await?;
    Ok(mode)
}

pub async fn set_geofence_mode(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    mode: &str,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE companies SET geofence_mode = $1 WHERE id = $2",
        mode,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Company-scoped seasonal theme & ambient motion flag.
pub async fn get_theme(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<(String, bool)>> {
    let row = sqlx::query!(
        "SELECT festive_theme, festive_motion_enabled FROM companies WHERE id = $1",
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| (r.festive_theme, r.festive_motion_enabled)))
}

pub async fn set_theme(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    festive_theme: Option<&str>,
    festive_motion_enabled: Option<bool>,
    updated_by: Uuid,
) -> AppResult<Option<(String, bool)>> {
    let row = sqlx::query!(
        r#"UPDATE companies SET
            festive_theme = COALESCE($2, festive_theme),
            festive_motion_enabled = COALESCE($3, festive_motion_enabled),
            updated_by = $4,
            updated_at = NOW()
        WHERE id = $1
        RETURNING festive_theme, festive_motion_enabled"#,
        company_id,
        festive_theme,
        festive_motion_enabled,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| (r.festive_theme, r.festive_motion_enabled)))
}

/// The company's attendance network mode (`none`/`learn`/`warn`/`enforce`);
/// `None` if the company is absent.
pub async fn lock_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let row = sqlx::query_scalar!(
        "SELECT id FROM companies WHERE id = $1 FOR UPDATE",
        company_id
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn get_attendance_network_mode(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<String>> {
    let mode = sqlx::query_scalar!(
        "SELECT attendance_network_mode FROM companies WHERE id = $1",
        company_id
    )
    .fetch_optional(executor)
    .await?;
    Ok(mode)
}

pub async fn set_attendance_network_mode(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    mode: &str,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE companies SET attendance_network_mode = $1 WHERE id = $2",
        mode,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn get_attendance_security_settings(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<crate::models::attendance::AttendanceSecuritySettings>> {
    let row = sqlx::query_as!(
        crate::models::attendance::AttendanceSecuritySettings,
        r#"SELECT attendance_device_mode AS device_mode,
                  attendance_device_auto_approve_first AS device_auto_approve_first,
                  attendance_photo_mode AS photo_mode,
                  attendance_photo_retention_days AS photo_retention_days,
                  allow_split_shifts
           FROM companies
           WHERE id = $1"#,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn update_attendance_security_settings(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    device_mode: &str,
    device_auto_approve_first: bool,
    photo_mode: &str,
    photo_retention_days: i32,
    allow_split_shifts: bool,
) -> AppResult<crate::models::attendance::AttendanceSecuritySettings> {
    let row = sqlx::query_as!(
        crate::models::attendance::AttendanceSecuritySettings,
        r#"UPDATE companies
           SET attendance_device_mode = $2,
               attendance_device_auto_approve_first = $3,
               attendance_photo_mode = $4,
               attendance_photo_retention_days = $5,
               allow_split_shifts = $6,
               updated_at = NOW()
           WHERE id = $1
           RETURNING attendance_device_mode AS device_mode,
                     attendance_device_auto_approve_first AS device_auto_approve_first,
                     attendance_photo_mode AS photo_mode,
                     attendance_photo_retention_days AS photo_retention_days,
                     allow_split_shifts"#,
        company_id,
        device_mode,
        device_auto_approve_first,
        photo_mode,
        photo_retention_days,
        allow_split_shifts,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

/// Wipe every company-scoped row *except* the `companies` row itself and the
/// user linkage, children before parents.
///
/// This is the single wipe order for the platform. It previously existed twice
/// — here and in `repositories/backup.rs` — as two hand-maintained lists of the
/// same graph, and neither was right: this copy omitted `payroll_item_details`
/// and `tp3_records`, so deleting any tenant that had ever run payroll raised
/// 23503; the other omitted `email_logs`, which has NO ACTION foreign keys into
/// both `email_templates` and `employees`, so an overwrite restore failed on
/// its second statement for any tenant that had sent a templated letter.
///
/// Tables whose foreign key to `companies(id)` is ON DELETE CASCADE are
/// deliberately absent — `attendance_records`, `attendance_qr_tokens`,
/// `attendance_kiosk_credentials`, `company_locations`,
/// `company_work_schedules`, `employee_work_schedules`, `user_groups`,
/// `user_companies`, and `audit_logs` since migration 1008. They follow the
/// `companies` row. Everything listed here is a NO ACTION foreign key that has
/// to be removed by hand, and 1010's `claims_run_tenant_fkey` is NO ACTION on
/// purpose, so `claims` must precede `payroll_runs`.
///
/// Two consequences worth knowing before calling it. `DELETE FROM employees`
/// cascades `attendance_records` and `employee_work_schedules`, so an overwrite
/// restore destroys the target company's attendance history — pre-existing
/// behaviour, stated here now that it is shared. And `email_logs` are destroyed
/// and not restored: they are not part of `CompanyBackup`, and they reference
/// the templates and employees being replaced wholesale.
///
/// Runs many statements, so it takes the caller's transaction connection. Never
/// call it outside a transaction: a mis-ordered statement must roll the whole
/// wipe back rather than half-delete a tenant.
pub async fn delete_company_data(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
) -> AppResult<Vec<String>> {
    delete_company_data_excluding_job(conn, company_id, None).await
}

pub async fn delete_company_data_excluding_job(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    exclude_job_id: Option<Uuid>,
) -> AppResult<Vec<String>> {
    // Payroll money rows. `payroll_item_details` carries no company_id of its
    // own (1009 explains why it was left out of the tenant anchoring), so it is
    // reached through its parent.
    sqlx::query!(
        "DELETE FROM payroll_item_details WHERE payroll_item_id IN (SELECT pi.id FROM payroll_items pi JOIN payroll_runs pr ON pi.payroll_run_id = pr.id WHERE pr.company_id = $1)",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM payroll_items WHERE payroll_run_id IN (SELECT id FROM payroll_runs WHERE company_id = $1)",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM payroll_entries WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    // Must precede both `email_templates` and `employees`.
    sqlx::query!("DELETE FROM push_outbox WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    let deleted_uploads = sqlx::query_scalar!(
        "DELETE FROM uploaded_files WHERE company_id = $1 RETURNING stored_name",
        company_id
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM email_logs WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM notifications WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM bulk_import_sessions WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM background_jobs WHERE (company_id = $1 OR target_company_id = $1) AND ($2::uuid IS NULL OR id <> $2)",
        company_id,
        exclude_job_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        "DELETE FROM team_members WHERE team_id IN (SELECT id FROM teams WHERE company_id = $1)",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM teams WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    sqlx::query!(
        "DELETE FROM leave_balances WHERE employee_id IN (SELECT id FROM employees WHERE company_id = $1)",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM leave_requests WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM leave_types WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    // 1010 left `claims_run_tenant_fkey` NO ACTION on purpose so a forgotten
    // revert fails loudly; that makes this line ordering-critical, not tidy.
    sqlx::query!("DELETE FROM claims WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM overtime_applications WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!("DELETE FROM documents WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM document_categories WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    // Anchored to the tenant by 1009, each with its own index, so these are
    // three indexed deletes rather than three subquery scans over `employees`.
    sqlx::query!("DELETE FROM tp3_records WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM salary_history WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM employee_allowances WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM pay_components WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM code_items WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    sqlx::query!(
        "DELETE FROM email_templates WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM company_settings WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM working_day_config WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM holiday_exceptions WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM holidays WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    // Remove tenant-scoped opening balances, TP1 claims, and CP38 directives
    // before deleting employees (`employee_id` carries ON DELETE RESTRICT).
    sqlx::query!(
        "DELETE FROM employee_opening_balances WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM payroll_opening_balance_batches WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM employee_tp1_claims WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM employee_cp38_directives WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        "DELETE FROM employee_dated_shifts WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM employee_shift_off_days WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM employee_work_schedules WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM shift_templates WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM merit_entries WHERE company_id = $1",
        company_id
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM merit_items WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM company_networks WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM user_group_permissions WHERE group_id IN (SELECT id FROM user_groups WHERE company_id = $1)",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM user_groups WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM user_notification_preferences WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM attendance_anomaly_dismissals WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM shift_swaps WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM employee_change_requests WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM employees WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    // Clear ephemeral attendance QR secrets and network dismissals anchored directly
    // to `companies` (ON DELETE CASCADE skips them during an overwrite restore where
    // the parent `companies` row stays intact). Run after `employees` deletion so
    // cascaded `attendance_records` no longer hold `qr_token_id` foreign keys.
    sqlx::query!(
        "DELETE FROM approval_delegations WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM approval_rules WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM attendance_qr_tokens WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM attendance_kiosk_credentials WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM attendance_network_dismissals WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM attendance_network_observations WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!("DELETE FROM payroll_runs WHERE company_id = $1", company_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "DELETE FROM payroll_groups WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    Ok(deleted_uploads)
}

/// Hard-delete a company and everything under it. Runs many statements, so it
/// takes the caller's transaction connection. Returns the number of company
/// rows removed (0 = the company did not exist).
///
/// The order lives in [`delete_company_data`]; this adds only what a tenant
/// teardown does beyond a data wipe. It used to end in a runtime
/// `format!("DELETE FROM {table} …")` loop — the one piece of dynamic SQL in the
/// repository layer, and precisely what let two tables go missing from the list
/// without the compiler noticing.
pub async fn delete_cascade(conn: &mut sqlx::PgConnection, company_id: Uuid) -> AppResult<u64> {
    let (deleted, _) = delete_cascade_for_actor(conn, company_id, None).await?;
    Ok(deleted)
}

pub async fn delete_cascade_for_actor(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    exclude_actor_id: Option<Uuid>,
) -> AppResult<(u64, Vec<String>)> {
    let deleted_uploads = delete_company_data(&mut *conn, company_id).await?;

    // Revoke active sessions and refresh tokens for users currently scoped to
    // this company or losing their sole remaining company membership (except
    // the acting super_admin, whose session is updated immediately below).
    sqlx::query!(
        r#"UPDATE user_sessions SET revoked_at = NOW()
           WHERE revoked_at IS NULL
             AND ($2::uuid IS NULL OR user_id <> $2)
             AND user_id IN (
                 SELECT id FROM users WHERE company_id = $1
                 UNION
                 SELECT uc.user_id FROM user_companies uc
                 WHERE uc.company_id = $1
                   AND NOT EXISTS (
                       SELECT 1 FROM user_companies uc2
                       WHERE uc2.user_id = uc.user_id AND uc2.company_id <> $1
                   )
             )"#,
        company_id,
        exclude_actor_id,
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        r#"UPDATE refresh_tokens SET revoked = TRUE
           WHERE revoked = FALSE
             AND ($2::uuid IS NULL OR user_id <> $2)
             AND user_id IN (
                 SELECT id FROM users WHERE company_id = $1
                 UNION
                 SELECT uc.user_id FROM user_companies uc
                 WHERE uc.company_id = $1
                   AND NOT EXISTS (
                       SELECT 1 FROM user_companies uc2
                       WHERE uc2.user_id = uc.user_id AND uc2.company_id <> $1
                   )
             )"#,
        company_id,
        exclude_actor_id,
    )
    .execute(&mut *conn)
    .await?;

    // Deactivate non-super_admin users who belong solely to this company before
    // dropping memberships so orphaned tenant accounts cannot sign back in.
    sqlx::query!(
        r#"UPDATE users SET company_id = NULL, is_active = FALSE, updated_at = NOW()
           WHERE (
                 users.company_id = $1
                 OR EXISTS (
                     SELECT 1 FROM user_companies uc
                     WHERE uc.user_id = users.id AND uc.company_id = $1
                 )
             )
             AND NOT (users.roles @> ARRAY['super_admin']::varchar(50)[])
             AND NOT EXISTS (
                 SELECT 1 FROM user_companies uc2
                 WHERE uc2.user_id = users.id AND uc2.company_id <> $1
             )"#,
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    // Redundant — the FK is ON DELETE CASCADE — but kept because it states that
    // membership is company-scoped data rather than something the wipe forgot.
    sqlx::query!(
        "DELETE FROM user_companies WHERE company_id = $1",
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    // Point remaining users whose active company was deleted at one of their
    // surviving memberships (or NULL when no company remains).
    sqlx::query!(
        r#"UPDATE users u
           SET company_id = (
               SELECT uc.company_id
               FROM user_companies uc
               WHERE uc.user_id = u.id
               ORDER BY uc.company_id
               LIMIT 1
           ),
           updated_at = NOW()
           WHERE u.company_id = $1"#,
        company_id,
    )
    .execute(&mut *conn)
    .await?;

    let result = sqlx::query!("DELETE FROM companies WHERE id = $1", company_id)
        .execute(&mut *conn)
        .await?;

    Ok((result.rows_affected(), deleted_uploads))
}

/// Advance this company's auto-absent bookmark to `date`.
///
/// Per company, not platform-wide: one shared key could not express "A is done
/// through the 9th, B through the 10th", so a tenant on another calendar — or
/// one whose run failed — dragged every other tenant's backfill window with it.
pub async fn set_auto_absent_last_run_date(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    date: time::Date,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE companies SET auto_absent_last_run_date = $2 WHERE id = $1",
        company_id,
        date,
    )
    .execute(executor)
    .await?;
    Ok(())
}
