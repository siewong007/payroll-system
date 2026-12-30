use payroll_system::repositories::companies;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::helpers::{SEEDED_COMPANY_NAMES, SEEDED_EMAIL_DOMAINS};

pub(super) async fn delete_users_safely(
    tx: &mut Transaction<'_, Postgres>,
    user_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    if user_ids.is_empty() {
        return Ok(());
    }
    // Null optional NO ACTION / user references before deleting orphan global users.
    sqlx::query("UPDATE platform_settings SET updated_by = NULL WHERE updated_by = ANY($1)")
        .bind(user_ids)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE password_reset_requests SET reviewed_by = NULL WHERE reviewed_by = ANY($1)",
    )
    .bind(user_ids)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(user_ids)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(super) async fn purge_company_children_batch(
    tx: &mut Transaction<'_, Postgres>,
    cids: &[Uuid],
) -> Result<(), sqlx::Error> {
    if cids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        r#"
        DELETE FROM payroll_item_details
        WHERE payroll_item_id IN (
            SELECT id FROM payroll_items
            WHERE payroll_run_id IN (SELECT id FROM payroll_runs WHERE company_id = ANY($1))
               OR employee_id IN (SELECT id FROM employees WHERE company_id = ANY($1))
        )
        "#,
    )
    .bind(cids)
    .execute(&mut **tx)
    .await?;

    for sql in [
        "DELETE FROM payroll_entries WHERE company_id = ANY($1)",
        "DELETE FROM claims WHERE company_id = ANY($1)",
        "DELETE FROM payroll_items WHERE payroll_run_id IN (SELECT id FROM payroll_runs WHERE company_id = ANY($1)) OR employee_id IN (SELECT id FROM employees WHERE company_id = ANY($1))",
        "DELETE FROM payroll_runs WHERE company_id = ANY($1)",
        "DELETE FROM leave_requests WHERE company_id = ANY($1)",
        "DELETE FROM overtime_applications WHERE company_id = ANY($1)",
        "DELETE FROM leave_balances WHERE employee_id IN (SELECT id FROM employees WHERE company_id = ANY($1)) OR leave_type_id IN (SELECT id FROM leave_types WHERE company_id = ANY($1))",
        "DELETE FROM leave_types WHERE company_id = ANY($1)",
        "DELETE FROM employee_allowances WHERE company_id = ANY($1)",
        "DELETE FROM salary_history WHERE company_id = ANY($1)",
        "DELETE FROM tp3_records WHERE company_id = ANY($1)",
        "DELETE FROM employee_opening_balances WHERE company_id = ANY($1)",
        "DELETE FROM payroll_opening_balance_batches WHERE company_id = ANY($1)",
        "DELETE FROM employee_tp1_claims WHERE company_id = ANY($1)",
        "DELETE FROM employee_cp38_directives WHERE company_id = ANY($1)",
        "DELETE FROM merit_entries WHERE company_id = ANY($1)",
        "DELETE FROM merit_items WHERE company_id = ANY($1)",
        "DELETE FROM documents WHERE company_id = ANY($1)",
        "DELETE FROM document_categories WHERE company_id = ANY($1)",
        "DELETE FROM email_logs WHERE company_id = ANY($1)",
        "DELETE FROM email_templates WHERE company_id = ANY($1)",
        "DELETE FROM notifications WHERE company_id = ANY($1)",
        "DELETE FROM user_notification_preferences WHERE company_id = ANY($1)",
        "DELETE FROM team_members WHERE team_id IN (SELECT id FROM teams WHERE company_id = ANY($1))",
        "DELETE FROM teams WHERE company_id = ANY($1)",
        "DELETE FROM holiday_exceptions WHERE company_id = ANY($1)",
        "DELETE FROM holidays WHERE company_id = ANY($1)",
        "DELETE FROM working_day_config WHERE company_id = ANY($1)",
        "DELETE FROM company_settings WHERE company_id = ANY($1)",
        "DELETE FROM bulk_import_sessions WHERE company_id = ANY($1)",
        "DELETE FROM background_jobs WHERE company_id = ANY($1)",
        "DELETE FROM attendance_qr_token_claims WHERE company_id = ANY($1)",
        "DELETE FROM attendance_device_challenges WHERE company_id = ANY($1)",
        "DELETE FROM attendance_personal_qr_tokens WHERE company_id = ANY($1)",
        "DELETE FROM employee_attendance_devices WHERE company_id = ANY($1)",
        "DELETE FROM attendance_anomaly_dismissals WHERE company_id = ANY($1)",
        "DELETE FROM attendance_job_runs WHERE company_id = ANY($1)",
        "DELETE FROM attendance_breaks WHERE company_id = ANY($1)",
        "DELETE FROM attendance_records WHERE company_id = ANY($1)",
        "DELETE FROM attendance_qr_tokens WHERE company_id = ANY($1)",
        "DELETE FROM attendance_kiosk_credentials WHERE company_id = ANY($1)",
        "DELETE FROM attendance_network_observations WHERE company_id = ANY($1)",
        "DELETE FROM attendance_network_dismissals WHERE company_id = ANY($1)",
        "DELETE FROM company_networks WHERE company_id = ANY($1)",
        "DELETE FROM company_locations WHERE company_id = ANY($1)",
        "DELETE FROM employee_dated_shifts WHERE company_id = ANY($1)",
        "DELETE FROM employee_shift_off_days WHERE company_id = ANY($1)",
        "DELETE FROM employee_work_schedules WHERE company_id = ANY($1)",
        "DELETE FROM shift_templates WHERE company_id = ANY($1)",
        "DELETE FROM company_work_schedules WHERE company_id = ANY($1)",
        "DELETE FROM audit_logs WHERE company_id = ANY($1)",
        "DELETE FROM push_outbox WHERE company_id = ANY($1)",
        "DELETE FROM uploaded_files WHERE company_id = ANY($1)",
        "DELETE FROM approval_rules WHERE company_id = ANY($1)",
        "DELETE FROM approval_delegations WHERE company_id = ANY($1)",
        "DELETE FROM employee_change_requests WHERE company_id = ANY($1)",
        "DELETE FROM roster_name_aliases WHERE company_id = ANY($1)",
        "DELETE FROM shift_swaps WHERE company_id = ANY($1)",
        "DELETE FROM employees WHERE company_id = ANY($1)",
        "DELETE FROM payroll_groups WHERE company_id = ANY($1)",
        "DELETE FROM user_companies WHERE company_id = ANY($1)",
        "DELETE FROM user_groups WHERE company_id = ANY($1)",
    ] {
        sqlx::query(sql).bind(cids).execute(&mut **tx).await?;
    }
    for (tbl, sql) in [
        (
            "public.pay_components",
            "DELETE FROM pay_components WHERE company_id = ANY($1)",
        ),
        (
            "public.code_items",
            "DELETE FROM code_items WHERE company_id = ANY($1)",
        ),
    ] {
        let exists: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
            .bind(tbl)
            .fetch_one(&mut **tx)
            .await?;
        if exists.is_some() {
            sqlx::query(sql).bind(cids).execute(&mut **tx).await?;
        }
    }
    Ok(())
}

pub(super) async fn purge_test_junk(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let test_company_ids: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM companies
        WHERE name LIKE 'TestCo-%'
           OR name LIKE 'Restored-%'
           OR name = 'Golden Sdn Bhd'
        ORDER BY created_at
        "#,
    )
    .fetch_all(pool)
    .await?;

    // Pass 1: Delete all child tables across all test-company chunks first to avoid cross-chunk FKs.
    for chunk in test_company_ids.chunks(500) {
        let mut tx = pool.begin().await?;
        purge_company_children_batch(&mut tx, chunk).await?;
        tx.commit().await?;
    }

    // Pass 2: Delete test users (belonging to test companies or synthetic test email domains).
    let test_users: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM users
        WHERE company_id = ANY($1)
           OR email LIKE '%@example.invalid'
           OR email LIKE '%@example.test'
        "#,
    )
    .bind(&test_company_ids)
    .fetch_all(pool)
    .await?;
    for chunk in test_users.chunks(1000) {
        let mut tx = pool.begin().await?;
        delete_users_safely(&mut tx, chunk).await?;
        tx.commit().await?;
    }

    // Pass 3: Delete the companies themselves.
    for chunk in test_company_ids.chunks(1000) {
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM companies WHERE id = ANY($1)")
            .bind(chunk)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }

    println!(
        "Purged {} TestCo-* companies and {} test users.",
        test_company_ids.len(),
        test_users.len()
    );
    Ok(())
}

pub(super) async fn reset_seeded_data(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let mut tx = pool.begin().await?;

    let seeded_company_ids: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM companies
        WHERE lower(name) = ANY($1)
        ORDER BY CASE lower(name)
            WHEN 'merlion digital pte ltd' THEN 1
            WHEN 'selatan manufacturing sdn bhd' THEN 2
            WHEN 'salim inn hospitality sdn bhd' THEN 3
            ELSE 4
        END
        "#,
    )
    .bind(
        SEEDED_COMPANY_NAMES
            .iter()
            .map(|n| n.to_ascii_lowercase())
            .collect::<Vec<_>>(),
    )
    .fetch_all(&mut *tx)
    .await?;

    let seeded_user_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE lower(email) LIKE ANY($1)")
            .bind(
                SEEDED_EMAIL_DOMAINS
                    .iter()
                    .map(|d| d.to_string())
                    .collect::<Vec<_>>(),
            )
            .fetch_all(&mut *tx)
            .await?;

    for cid in &seeded_company_ids {
        companies::delete_cascade(&mut tx, *cid).await?;
    }

    sqlx::query("DELETE FROM oauth2_states WHERE state LIKE 'dev-seed-%'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM passkey_challenges WHERE lower(COALESCE(email, '')) LIKE ANY($1)")
        .bind(
            SEEDED_EMAIL_DOMAINS
                .iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>(),
        )
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM audit_logs WHERE description LIKE '[dev-seed]%'")
        .execute(&mut *tx)
        .await?;

    delete_users_safely(&mut tx, &seeded_user_ids).await?;

    // Remove dev-seed 2026 statutory rows respecting ON DELETE RESTRICT on statutory_rule_sets.
    let seed_rule_set_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM statutory_rule_sets WHERE dataset_key LIKE 'dev-seed-%'",
    )
    .fetch_all(&mut *tx)
    .await?;
    if !seed_rule_set_ids.is_empty() {
        for sql in [
            "DELETE FROM epf_rates WHERE rule_set_id = ANY($1)",
            "DELETE FROM socso_rates WHERE rule_set_id = ANY($1)",
            "DELETE FROM eis_rates WHERE rule_set_id = ANY($1)",
            "DELETE FROM lindung_24h_rates WHERE rule_set_id = ANY($1)",
            "DELETE FROM pcb_brackets WHERE rule_set_id = ANY($1)",
            "DELETE FROM pcb_reliefs WHERE rule_set_id = ANY($1)",
        ] {
            sqlx::query(sql)
                .bind(&seed_rule_set_ids)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM statutory_rule_sets WHERE id = ANY($1)")
            .bind(&seed_rule_set_ids)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    println!(
        "Reset cleared {} seeded companies, {} seeded users, and {} dev-seed statutory rule sets.",
        seeded_company_ids.len(),
        seeded_user_ids.len(),
        seed_rule_set_ids.len()
    );
    Ok(())
}
