use payroll_system::services::{payroll_engine, payroll_lifecycle_service};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgPool;
use time::{Date, Duration as TimeDuration, Time};
use uuid::Uuid;

use super::helpers::{auth_for, det_id};

#[allow(clippy::too_many_arguments)]
pub(super) async fn insert_company_with_defaults(
    pool: &PgPool,
    key: &str,
    name: &str,
    reg_no: &str,
    city: &str,
    state: &str,
    country: &str,
    tz: &str,
    geofence_mode: &str,
    network_mode: &str,
    attendance_method: &str,
    hrdf_enabled: bool,
    unpaid_divisor: i32,
    auto_absent_last: Option<Date>,
    sched_start: Time,
    sched_end: Time,
    working_days: [bool; 7],
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM companies WHERE lower(name) = lower($1)")
            .bind(name)
            .fetch_optional(pool)
            .await?
    {
        return Ok(existing);
    }

    let id = det_id(&format!("company:{key}"));
    sqlx::query(
        r#"
        INSERT INTO companies (
            id, name, registration_number, tax_number, epf_number, socso_code, eis_code,
            hrdf_number, address_line1, city, state, postcode, country, phone, email,
            hrdf_enabled, unpaid_leave_divisor, is_active, attendance_method, timezone,
            geofence_mode, attendance_network_mode, auto_absent_last_run_date
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8,
            $9, $10, $11, '50088', $12, '+603-2188-9000', $13,
            $14, $15, TRUE, $16, $17, $18, $19, $20
        )
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(id)
    .bind(name)
    .bind(reg_no)
    .bind(format!("E-{}", &reg_no[..6.min(reg_no.len())]))
    .bind(format!("KWSP-{key}-01"))
    .bind(format!("PERKESO-{key}"))
    .bind(format!("SIP-{key}"))
    .bind(format!("HRDF-{key}"))
    .bind(format!("Level 18, Menara {key}"))
    .bind(city)
    .bind(state)
    .bind(country)
    .bind(format!("hr@{key}.test"))
    .bind(hrdf_enabled)
    .bind(unpaid_divisor)
    .bind(attendance_method)
    .bind(tz)
    .bind(geofence_mode)
    .bind(network_mode)
    .bind(auto_absent_last)
    .execute(pool)
    .await?;

    // Default company_work_schedules
    sqlx::query(
        r#"
        INSERT INTO company_work_schedules (
            id, company_id, name, start_time, end_time, grace_minutes,
            half_day_hours, timezone, is_default, unpaid_break_minutes
        ) VALUES ($1, $2, 'Default Shift', $3, $4, 15, 4.0, $5, TRUE, 60)
        ON CONFLICT (company_id) WHERE is_default = TRUE DO NOTHING
        "#,
    )
    .bind(det_id(&format!("sched:{key}")))
    .bind(id)
    .bind(sched_start)
    .bind(sched_end)
    .bind(tz)
    .execute(pool)
    .await?;

    // Working day config (0=Sun..6=Sat)
    for (dow, is_work) in working_days.iter().enumerate() {
        sqlx::query(
            r#"
            INSERT INTO working_day_config (id, company_id, day_of_week, is_working_day)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (company_id, day_of_week) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("wd:{key}:{dow}")))
        .bind(id)
        .bind(dow as i16)
        .bind(*is_work)
        .execute(pool)
        .await?;
    }

    // Company settings across all standard categories
    let settings = [
        (
            "email",
            "auto_welcome_email",
            json!(true),
            "Auto Welcome Email",
        ),
        (
            "notifications",
            "email_payslip",
            json!(true),
            "Email Payslip",
        ),
        (
            "notifications",
            "expiry_alert_days",
            json!("30"),
            "Expiry Alert Days",
        ),
        (
            "notifications",
            "probation_alert_days",
            json!("14"),
            "Probation Alert Days",
        ),
        ("payroll", "default_cutoff_day", json!("25"), "Cutoff Day"),
        ("payroll", "default_pay_day", json!("28"), "Pay Day"),
        (
            "payroll",
            "effective_hours_per_day",
            json!("8"),
            "Effective Hours",
        ),
        (
            "payroll",
            "overtime_multiplier_normal",
            json!("1.5"),
            "Normal OT",
        ),
        (
            "payroll",
            "overtime_multiplier_rest",
            json!("2.0"),
            "Rest OT",
        ),
        (
            "payroll",
            "overtime_multiplier_public",
            json!("3.0"),
            "Public Holiday OT",
        ),
        (
            "payroll",
            "working_days_per_month",
            json!("26"),
            "Working Days/Month",
        ),
        ("statutory", "eis_enabled", json!(true), "EIS Enabled"),
        ("statutory", "socso_enabled", json!(true), "SOCSO Enabled"),
        (
            "statutory",
            "hrdf_enabled",
            json!(hrdf_enabled),
            "HRDF Enabled",
        ),
        (
            "statutory",
            "minimum_wage_monthly",
            json!("1700"),
            "Minimum Wage",
        ),
        (
            "system",
            "currency",
            json!(if country == "Singapore" { "SGD" } else { "MYR" }),
            "Currency",
        ),
    ];
    for (cat, k, val, label) in settings {
        sqlx::query(
            r#"
            INSERT INTO company_settings (id, company_id, category, key, value, label)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (company_id, category, key) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("cset:{key}:{cat}:{k}")))
        .bind(id)
        .bind(cat)
        .bind(k)
        .bind(val)
        .bind(label)
        .execute(pool)
        .await?;
    }

    Ok(id)
}

pub(super) async fn configure_company_attendance_security(
    pool: &PgPool,
    company_id: Uuid,
    logo_url: Option<&str>,
    device_mode: &str,
    auto_approve_first: bool,
    photo_mode: &str,
    retention_days: i32,
) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::query(
        r#"
        UPDATE companies
        SET logo_url = COALESCE($2, logo_url),
            attendance_device_mode = $3,
            attendance_device_auto_approve_first = $4,
            attendance_photo_mode = $5,
            attendance_photo_retention_days = $6
        WHERE id = $1
        "#,
    )
    .bind(company_id)
    .bind(logo_url)
    .bind(device_mode)
    .bind(auto_approve_first)
    .bind(photo_mode)
    .bind(retention_days)
    .execute(pool)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn insert_user(
    pool: &PgPool,
    key: &str,
    email: &str,
    password_hash: &str,
    full_name: &str,
    primary_company_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    roles: &[&str],
    is_active: bool,
    must_change_password: bool,
    deleted: bool,
    linked_companies: &[Uuid],
) -> Result<Uuid, Box<dyn std::error::Error>> {
    let id = if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM users WHERE lower(btrim(email)) = lower(btrim($1))",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?
    {
        existing
    } else {
        let uid = det_id(&format!("user:{key}"));
        let roles_vec: Vec<String> = roles.iter().map(|r| (*r).to_string()).collect();
        let deleted_at = if deleted {
            Some(payroll_system::core::datetime::utc_ymd_hms(2026, 9, 1, 10, 0, 0).unwrap())
        } else {
            None
        };
        sqlx::query(
            r#"
            INSERT INTO users (
                id, email, password_hash, full_name, company_id, employee_id,
                is_active, must_change_password, roles, deleted_at, last_login
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::varchar(50)[], $10, NOW() - INTERVAL '2 days')
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(uid)
        .bind(email)
        .bind(password_hash)
        .bind(full_name)
        .bind(primary_company_id)
        .bind(employee_id)
        .bind(is_active)
        .bind(must_change_password)
        .bind(&roles_vec)
        .bind(deleted_at)
        .execute(pool)
        .await?;
        uid
    };

    for cid in linked_companies {
        sqlx::query(
            "INSERT INTO user_companies (user_id, company_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(*cid)
        .execute(pool)
        .await?;
    }

    Ok(id)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn insert_employee(
    pool: &PgPool,
    key: &str,
    company_id: Uuid,
    group_id: Option<Uuid>,
    emp_no: &str,
    full_name: &str,
    dob: Option<Date>,
    gender: &str,
    race: &str,
    nationality: &str,
    residency: &str,
    marital: &str,
    working_spouse: bool,
    num_children: i32,
    epf_cat: Option<&str>,
    is_muslim: bool,
    zakat_sen: i64,
    ptptn_sen: i64,
    th_sen: i64,
    dept: &str,
    designation: &str,
    emp_type: &str,
    date_joined: Date,
    probation_start: Option<Date>,
    probation_end: Option<Date>,
    date_resigned: Option<Date>,
    resignation_reason: Option<&str>,
    basic_sen: i64,
    hourly_rate: Option<i64>,
    daily_rate: Option<i64>,
    bank_acct: &str,
    is_active: bool,
    email: &str,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM employees WHERE company_id = $1 AND employee_number = $2",
    )
    .bind(company_id)
    .bind(emp_no)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }

    let id = det_id(&format!("emp:{key}"));
    let confirmation_date = if probation_end.is_none() && date_resigned.is_none() {
        Some(date_joined + TimeDuration::days(90))
    } else {
        None
    };

    sqlx::query(
        r#"
        INSERT INTO employees (
            id, company_id, employee_number, full_name, ic_number, passport_number,
            date_of_birth, gender, nationality, race, residency_status, marital_status,
            email, phone, address_line1, city, state, postcode, department, designation,
            cost_centre, branch, employment_type, date_joined, probation_start, probation_end,
            confirmation_date, date_resigned, resignation_reason,
            basic_salary, hourly_rate, daily_rate,
            bank_name, bank_account_number, bank_account_type,
            tax_identification_number, epf_number, socso_number, eis_number,
            working_spouse, num_children, epf_category, is_muslim,
            zakat_eligible, zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
            hrdf_contribution, payroll_group_id, is_active
        ) VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8::gender_type, $9, $10::race_type, $11::residency_status, $12::marital_status,
            $13, '+6012-3456789', 'No. 18 Jalan Ampang', 'Kuala Lumpur', 'WP Kuala Lumpur', '50450',
            $14, $15, 'CC-100', 'HQ', $16::employment_type, $17, $18, $19,
            $20, $21, $22,
            $23, $24, $25,
            'Maybank', $26, 'savings',
            $27, $28, $29, $30,
            $31, $32, $33::bpchar, $34,
            $35, $36, $37, $38,
            TRUE, $39, $40
        )
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(id)
    .bind(company_id)
    .bind(emp_no)
    .bind(full_name)
    .bind(if residency == "foreigner" {
        None
    } else {
        Some(format!(
            "900101-14-{}",
            &emp_no[emp_no.len().saturating_sub(4)..]
        ))
    })
    .bind(if residency == "foreigner" {
        Some(format!("P-{}", emp_no))
    } else {
        None
    })
    .bind(dob)
    .bind(gender)
    .bind(nationality)
    .bind(race)
    .bind(residency)
    .bind(marital)
    .bind(email)
    .bind(dept)
    .bind(designation)
    .bind(emp_type)
    .bind(date_joined)
    .bind(probation_start)
    .bind(probation_end)
    .bind(confirmation_date)
    .bind(date_resigned)
    .bind(resignation_reason)
    .bind(basic_sen)
    .bind(hourly_rate)
    .bind(daily_rate)
    .bind(bank_acct)
    .bind(format!("IG-{emp_no}"))
    .bind(format!("EPF-{emp_no}"))
    .bind(format!("SOC-{emp_no}"))
    .bind(format!("EIS-{emp_no}"))
    .bind(working_spouse)
    .bind(num_children)
    .bind(epf_cat)
    .bind(is_muslim)
    .bind(zakat_sen > 0)
    .bind(zakat_sen)
    .bind(ptptn_sen)
    .bind(th_sen)
    .bind(group_id)
    .bind(is_active)
    .execute(pool)
    .await?;

    Ok(id)
}

pub(super) async fn ensure_group(
    pool: &PgPool,
    key: &str,
    company_id: Uuid,
    name: &str,
    desc: &str,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM payroll_groups WHERE company_id = $1 AND lower(btrim(name)) = lower(btrim($2))",
    )
    .bind(company_id)
    .bind(name)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }
    let id = det_id(&format!("pgroup:{key}"));
    sqlx::query(
        r#"
        INSERT INTO payroll_groups (id, company_id, name, description, cutoff_day, payment_day)
        VALUES ($1, $2, $3, $4, 25, 28)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(desc)
    .execute(pool)
    .await?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn ensure_leave_type(
    pool: &PgPool,
    key: &str,
    company_id: Uuid,
    name: &str,
    default_days: Decimal,
    is_paid: bool,
    max_cf: Decimal,
    cf_expiry_months: i32,
    is_system: bool,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM leave_types WHERE company_id = $1 AND name = $2",
    )
    .bind(company_id)
    .bind(name)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }
    let id = det_id(&format!("lt:{key}:{name}"));
    sqlx::query(
        r#"
        INSERT INTO leave_types (
            id, company_id, name, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system
        ) VALUES ($1, $2, $3, $4, $5, TRUE, $6, $7, $8)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(default_days)
    .bind(is_paid)
    .bind(max_cf)
    .bind(cf_expiry_months)
    .bind(is_system)
    .execute(pool)
    .await?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn ensure_active_payroll_run(
    pool: &PgPool,
    company_id: Uuid,
    group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
    payroll_admin_id: Uuid,
    payroll_admin_email: &str,
    finance_id: Uuid,
    finance_email: &str,
    target_status: &str,
    notes: &str,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT id FROM payroll_runs
        WHERE company_id = $1 AND payroll_group_id = $2
          AND period_year = $3 AND period_month = $4 AND status <> 'cancelled'
        ORDER BY version DESC LIMIT 1
        "#,
    )
    .bind(company_id)
    .bind(group_id)
    .bind(year)
    .bind(month)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }

    let finance_auth = auth_for(finance_id, Some(company_id), finance_email, &["finance"]);
    let admin_auth = auth_for(
        payroll_admin_id,
        Some(company_id),
        payroll_admin_email,
        &["payroll_admin"],
    );

    if target_status == "cancel_then_paid" {
        let v1 = payroll_engine::process_payroll(
            pool,
            company_id,
            group_id,
            year,
            month,
            pay_date,
            payroll_admin_id,
            Some(format!("{notes} (v1 initial batch)")),
            None,
        )
        .await?;
        payroll_lifecycle_service::cancel(
            pool,
            company_id,
            v1.id,
            &admin_auth,
            Some("Wrong allowance classification in initial batch".into()),
            None,
        )
        .await?;
    }

    let run = payroll_engine::process_payroll(
        pool,
        company_id,
        group_id,
        year,
        month,
        pay_date,
        payroll_admin_id,
        Some(notes.to_string()),
        None,
    )
    .await?;

    match target_status {
        "processed" => Ok(run.id),
        "pending_approval" => {
            payroll_lifecycle_service::submit_for_approval(
                pool,
                company_id,
                run.id,
                payroll_admin_id,
                None,
            )
            .await?;
            Ok(run.id)
        }
        "approved" => {
            payroll_lifecycle_service::submit_for_approval(
                pool,
                company_id,
                run.id,
                payroll_admin_id,
                None,
            )
            .await?;
            payroll_lifecycle_service::approve(pool, company_id, run.id, &finance_auth, None)
                .await?;
            Ok(run.id)
        }
        "paid" | "cancel_then_paid" => {
            payroll_lifecycle_service::submit_for_approval(
                pool,
                company_id,
                run.id,
                payroll_admin_id,
                None,
            )
            .await?;
            payroll_lifecycle_service::approve(pool, company_id, run.id, &finance_auth, None)
                .await?;
            payroll_lifecycle_service::lock_as_paid(pool, company_id, run.id, finance_id, None)
                .await?;
            Ok(run.id)
        }
        other => Err(format!("Unsupported target payroll status: {other}").into()),
    }
}
