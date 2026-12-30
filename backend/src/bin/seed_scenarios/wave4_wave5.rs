use payroll_system::core::datetime::ymd;
use rust_decimal_macros::dec;
use serde_json::json;
use sqlx::PgPool;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::helpers::det_id;
use super::shifts_attendance::HotelScenarioIds;

#[allow(clippy::too_many_arguments)]
pub(super) async fn seed_wave4_and_wave5(
    pool: &PgPool,
    c_kl: Uuid,
    kl_admin_id: Uuid,
    kl_manager_id: Uuid,
    kl_hr_manager_id: Uuid,
    kl_employee_user_id: Uuid,
    emp_std: Uuid,
    emp_married_zakat: Uuid,
    kl_cin: OffsetDateTime,
    hotel: &HotelScenarioIds,
) -> Result<(), Box<dyn std::error::Error>> {
    // 1. holiday_exceptions (1057)
    sqlx::query(
        r#"
        INSERT INTO holiday_exceptions (
            id, company_id, holiday_id, occurrence_year, override_date,
            override_name, override_holiday_type, override_description, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        ON CONFLICT (holiday_id, occurrence_year) DO NOTHING
        "#,
    )
    .bind(det_id("hex:kl-merdeka-2026"))
    .bind(c_kl)
    .bind(det_id("hol:kl-merdeka"))
    .bind(2026_i32)
    .bind(ymd(2026, 9, 1).unwrap())
    .bind("Hari Kebangsaan Replacement")
    .bind("replacement_leave")
    .bind("Observed replacement day")
    .bind(kl_admin_id)
    .execute(pool)
    .await?;

    // 2. user_notification_preferences (1057)
    sqlx::query(
        r#"
        INSERT INTO user_notification_preferences (
            id, user_id, company_id, category, in_app_enabled, push_enabled, email_enabled
        )
        VALUES ($1, $2, $3, 'payroll', true, true, true)
        ON CONFLICT (user_id, company_id, category) DO NOTHING
        "#,
    )
    .bind(det_id("npref:kl-emp-payroll"))
    .bind(kl_employee_user_id)
    .bind(c_kl)
    .execute(pool)
    .await?;

    // 3. approval_rules (1058)
    sqlx::query(
        r#"
        INSERT INTO approval_rules (
            id, company_id, entity_type, min_amount_sen, min_days,
            required_levels, escalate_role, is_active, created_by
        )
        VALUES ($1, $2, 'claim', $3, $4, 2, 'finance', true, $5)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("arule:kl-claim-l2"))
    .bind(c_kl)
    .bind(50_000_i64)
    .bind(dec!(0))
    .bind(kl_admin_id)
    .execute(pool)
    .await?;

    // 4. approval_delegations (1058)
    sqlx::query(
        r#"
        INSERT INTO approval_delegations (
            id, company_id, delegator_user_id, delegate_user_id, scope,
            starts_at, ends_at, reason, is_active, created_by
        )
        VALUES ($1, $2, $3, $4, 'all', $5, $6, $7, true, $3)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("adel:kl-mgr-hr"))
    .bind(c_kl)
    .bind(kl_manager_id)
    .bind(kl_hr_manager_id)
    .bind(ymd(2026, 12, 20).unwrap())
    .bind(ymd(2026, 12, 26).unwrap())
    .bind("Year-end leave coverage")
    .execute(pool)
    .await?;

    // 5. employee_change_requests (1058)
    sqlx::query(
        r#"
        INSERT INTO employee_change_requests (
            id, company_id, employee_id, requested_by, request_type, payload, reason, status
        )
        VALUES ($1, $2, $3, $4, 'contact_details', $5, $6, 'pending')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("ecr:kl-emp-contact"))
    .bind(c_kl)
    .bind(emp_std)
    .bind(kl_employee_user_id)
    .bind(json!({"phone": "+60123456789"}))
    .bind("Updated mobile contact number")
    .execute(pool)
    .await?;

    // 6. shift_swaps (1058)
    sqlx::query(
        r#"
        INSERT INTO shift_swaps (
            id, company_id, requester_employee_id, target_employee_id,
            requester_work_date, target_work_date, reason, status, peer_responded_at, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending_manager', $8, $9)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("sswap:hotel-01"))
    .bind(hotel.company_id)
    .bind(hotel.employees[0])
    .bind(hotel.employees[1])
    .bind(ymd(2026, 12, 15).unwrap())
    .bind(ymd(2026, 12, 16).unwrap())
    .bind("Family appointment")
    .bind(kl_cin)
    .bind(hotel.manager_id)
    .execute(pool)
    .await?;

    // 7. attendance_breaks (1058)
    sqlx::query(
        r#"
        INSERT INTO attendance_breaks (
            id, company_id, attendance_record_id, employee_id,
            started_at, ended_at, break_type, notes
        )
        VALUES ($1, $2, $3, $4, $5, $6, 'lunch', 'Lunch break')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("abrk:kl-std-lunch"))
    .bind(c_kl)
    .bind(det_id("att:kl-present"))
    .bind(emp_std)
    .bind(kl_cin + TimeDuration::hours(4))
    .bind(kl_cin + TimeDuration::hours(5))
    .execute(pool)
    .await?;

    // 7b. attendance_job_runs (1065): one auto-absent and one closer run.
    for (key, job, affected) in [
        ("ajr:kl-auto-absent", "auto_absent", 1_i32),
        ("ajr:kl-auto-close", "auto_close_stale", 0_i32),
    ] {
        sqlx::query(
            r#"
            INSERT INTO attendance_job_runs (
                id, job, company_id, target_date, started_at, finished_at, affected, succeeded
            )
            VALUES ($1, $2, $3, $4, $5, $5 + INTERVAL '2 seconds', $6, TRUE)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(key))
        .bind(job)
        .bind(c_kl)
        .bind(ymd(2026, 12, 1).unwrap())
        .bind(kl_cin)
        .bind(affected)
        .execute(pool)
        .await?;
    }

    // 7c. roster_name_aliases (1066)
    sqlx::query(
        r#"
        INSERT INTO roster_name_aliases (company_id, alias, employee_id, created_by)
        SELECT company_id, 'roster alias example', id, $2
        FROM employees
        WHERE id = $1
        ON CONFLICT (company_id, alias) DO NOTHING
        "#,
    )
    .bind(hotel.employees[0])
    .bind(hotel.manager_id)
    .execute(pool)
    .await?;

    // 8. attendance_anomaly_dismissals (1058)
    let (pair_a, pair_b) = if emp_std < emp_married_zakat {
        (emp_std, emp_married_zakat)
    } else {
        (emp_married_zakat, emp_std)
    };
    sqlx::query(
        r#"
        INSERT INTO attendance_anomaly_dismissals (
            id, company_id, employee_a_id, employee_b_id, reason, dismissed_by, expires_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (company_id, employee_a_id, employee_b_id) DO NOTHING
        "#,
    )
    .bind(det_id("adis:kl-carpool"))
    .bind(c_kl)
    .bind(pair_a)
    .bind(pair_b)
    .bind("Verified household carpool partners")
    .bind(kl_admin_id)
    .bind(kl_cin + TimeDuration::days(180))
    .execute(pool)
    .await?;

    Ok(())
}
