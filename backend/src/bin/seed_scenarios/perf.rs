use chrono::{Duration as ChronoDuration, NaiveDate, TimeZone, Utc};
use rust_decimal_macros::dec;
use sqlx::PgPool;
use uuid::Uuid;

use super::helpers::det_id;

pub(super) async fn seed_perf_scale(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    annual_lt_id: Uuid,
    user_id: Uuid,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("Generating --scale=perf benchmark data for Aurelia Tech...");
    let already: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM employees WHERE company_id = $1 AND employee_number LIKE 'PERF-%'",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?;
    if already >= 500 {
        println!("Perf scale rows already present ({already} PERF-* employees); skipping.");
        return Ok(());
    }

    // 1. 500 employees
    let mut emp_ids = Vec::with_capacity(500);
    let mut emp_nos = Vec::with_capacity(500);
    let mut full_names = Vec::with_capacity(500);
    let mut depts = Vec::with_capacity(500);
    let mut emails = Vec::with_capacity(500);
    let mut salaries = Vec::with_capacity(500);

    let dept_pool = [
        "Engineering",
        "Operations",
        "Sales",
        "Customer Success",
        "Finance",
    ];
    for i in 1..=500_usize {
        let eid = det_id(&format!("perf-emp:{i:04}"));
        emp_ids.push(eid);
        emp_nos.push(format!("PERF-{i:04}"));
        full_names.push(format!("Perf Benchmark Employee {i:04}"));
        depts.push(dept_pool[i % dept_pool.len()].to_string());
        emails.push(format!("perf-{i:04}@aureliatech.test"));
        salaries.push(250_000_i64 + ((i as i64 % 30) * 25_000));
    }

    sqlx::query(
        r#"
        INSERT INTO employees (
            id, company_id, employee_number, full_name, date_of_birth,
            gender, nationality, race, residency_status, marital_status,
            email, department, designation, employment_type, date_joined,
            basic_salary, epf_category, payroll_group_id, is_active
        )
        SELECT u.id, $1, u.eno, u.fname, DATE '1991-05-15',
               'male'::gender_type, 'Malaysian', 'malay'::race_type, 'citizen'::residency_status, 'single'::marital_status,
               u.email, u.dept, 'Associate', 'permanent'::employment_type, DATE '2024-01-01',
               u.sal, 'A'::bpchar, $2, TRUE
        FROM UNNEST($3::uuid[], $4::text[], $5::text[], $6::text[], $7::text[], $8::bigint[])
             AS u(id, eno, fname, dept, email, sal)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(company_id)
    .bind(payroll_group_id)
    .bind(&emp_ids)
    .bind(&emp_nos)
    .bind(&full_names)
    .bind(&depts)
    .bind(&emails)
    .bind(&salaries)
    .execute(pool)
    .await?;

    // 2. 1,500 leave balances (3 years * 500)
    let mut lb_ids = Vec::with_capacity(1500);
    let mut lb_eids = Vec::with_capacity(1500);
    let mut lb_years = Vec::with_capacity(1500);
    for year in [2024, 2025, 2026] {
        for (i, eid) in emp_ids.iter().enumerate() {
            lb_ids.push(det_id(&format!("perf-lb:{year}:{i:04}")));
            lb_eids.push(*eid);
            lb_years.push(year);
        }
    }
    sqlx::query(
        r#"
        INSERT INTO leave_balances (id, employee_id, leave_type_id, year, entitled_days, taken_days, pending_days, carried_forward)
        SELECT u.id, u.eid, $1, u.yr, 14.0, 2.0, 1.0, 2.0
        FROM UNNEST($2::uuid[], $3::uuid[], $4::int[]) AS u(id, eid, yr)
        ON CONFLICT (employee_id, leave_type_id, year) DO NOTHING
        "#,
    )
    .bind(annual_lt_id)
    .bind(&lb_ids)
    .bind(&lb_eids)
    .bind(&lb_years)
    .execute(pool)
    .await?;

    // 3. 15,000 attendance_records (30 days * 500 employees)
    let base_day = Utc.with_ymd_and_hms(2026, 10, 1, 1, 0, 0).unwrap();
    for day in 0..30_i64 {
        let mut ar_ids = Vec::with_capacity(500);
        let mut ar_eids = Vec::with_capacity(500);
        let mut ar_cin = Vec::with_capacity(500);
        let mut ar_cout = Vec::with_capacity(500);
        let mut ar_stat = Vec::with_capacity(500);
        let mut ar_hw = Vec::with_capacity(500);
        let mut ar_ot = Vec::with_capacity(500);
        for (i, eid) in emp_ids.iter().enumerate() {
            ar_ids.push(det_id(&format!("perf-att:{day}:{i:04}")));
            ar_eids.push(*eid);
            let cin =
                base_day + ChronoDuration::days(day) + ChronoDuration::minutes((i % 25) as i64);
            let cout = cin
                + ChronoDuration::hours(9)
                + ChronoDuration::minutes(if i % 5 == 0 { 60 } else { 0 });
            ar_cin.push(cin);
            ar_cout.push(cout);
            ar_stat.push(if i % 7 == 0 { "late" } else { "present" }.to_string());
            ar_hw.push(if i % 5 == 0 { dec!(9.0) } else { dec!(8.0) });
            ar_ot.push(if i % 5 == 0 { dec!(1.0) } else { dec!(0.0) });
        }
        sqlx::query(
            r#"
            INSERT INTO attendance_records (
                id, company_id, employee_id, check_in_at, check_out_at, method,
                status, hours_worked, overtime_hours, is_outside_geofence
            )
            SELECT u.id, $1, u.eid, u.cin, u.cout, 'qr_code', u.st, u.hw, u.ot, FALSE
            FROM UNNEST($2::uuid[], $3::uuid[], $4::timestamptz[], $5::timestamptz[], $6::text[], $7::numeric[], $8::numeric[])
                 AS u(id, eid, cin, cout, st, hw, ot)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(company_id)
        .bind(&ar_ids)
        .bind(&ar_eids)
        .bind(&ar_cin)
        .bind(&ar_cout)
        .bind(&ar_stat)
        .bind(&ar_hw)
        .bind(&ar_ot)
        .execute(pool)
        .await?;
    }

    // 4. 2,000 leave_requests, 2,000 claims, 2,000 overtime_applications, 2,000 payroll_entries
    let lr_statuses = ["pending", "approved", "rejected", "cancelled"];
    let cl_statuses = [
        "draft",
        "pending",
        "approved",
        "rejected",
        "processed",
        "cancelled",
    ];
    let mut lr_ids = Vec::with_capacity(2000);
    let mut lr_eids = Vec::with_capacity(2000);
    let mut lr_sdate = Vec::with_capacity(2000);
    let mut lr_st = Vec::with_capacity(2000);

    let mut cl_ids = Vec::with_capacity(2000);
    let mut cl_amt = Vec::with_capacity(2000);
    let mut cl_date = Vec::with_capacity(2000);
    let mut cl_st = Vec::with_capacity(2000);

    let mut ot_ids = Vec::with_capacity(2000);
    let mut ot_date = Vec::with_capacity(2000);
    let mut ot_st = Vec::with_capacity(2000);

    let mut pe_ids = Vec::with_capacity(2000);
    let mut pe_amt = Vec::with_capacity(2000);

    let jan1 = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    for i in 0..2000_usize {
        let eid = emp_ids[i % 500];
        let offset = (i % 280) as i64;
        lr_ids.push(det_id(&format!("perf-lr:{i}")));
        lr_eids.push(eid);
        lr_sdate.push(jan1 + ChronoDuration::days(offset));
        lr_st.push(lr_statuses[i % lr_statuses.len()].to_string());

        cl_ids.push(det_id(&format!("perf-cl:{i}")));
        cl_amt.push(5_000 + ((i as i64 % 25) * 1_500));
        cl_date.push(jan1 + ChronoDuration::days(offset));
        cl_st.push(cl_statuses[i % cl_statuses.len()].to_string());

        ot_ids.push(det_id(&format!("perf-ot:{i}")));
        ot_date.push(jan1 + ChronoDuration::days(offset));
        ot_st.push(lr_statuses[i % lr_statuses.len()].to_string());

        pe_ids.push(det_id(&format!("perf-pe:{i}")));
        pe_amt.push(15_000 + ((i as i64 % 20) * 2_500));
    }

    sqlx::query(
        r#"
        INSERT INTO leave_requests (id, employee_id, company_id, leave_type_id, start_date, end_date, days, reason, status, created_by)
        SELECT u.id, u.eid, $1, $2, u.d, u.d, 1.0, 'Perf test leave', u.st, $7
        FROM UNNEST($3::uuid[], $4::uuid[], $5::date[], $6::text[]) AS u(id, eid, d, st)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(company_id)
    .bind(annual_lt_id)
    .bind(&lr_ids)
    .bind(&lr_eids)
    .bind(&lr_sdate)
    .bind(&lr_st)
    .bind(user_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO claims (id, employee_id, company_id, title, amount, category, expense_date, status, created_by)
        SELECT u.id, u.eid, $1, 'Travel claim', u.amt, 'travel', u.d, u.st, $7
        FROM UNNEST($2::uuid[], $3::uuid[], $4::bigint[], $5::date[], $6::text[]) AS u(id, eid, amt, d, st)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(company_id)
    .bind(&cl_ids)
    .bind(&lr_eids)
    .bind(&cl_amt)
    .bind(&cl_date)
    .bind(&cl_st)
    .bind(user_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO overtime_applications (id, employee_id, company_id, ot_date, start_time, end_time, hours, ot_type, status, created_by)
        SELECT u.id, u.eid, $1, u.d, TIME '18:30:00', TIME '20:30:00', 2.0, 'normal', u.st, $6
        FROM UNNEST($2::uuid[], $3::uuid[], $4::date[], $5::text[]) AS u(id, eid, d, st)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(company_id)
    .bind(&ot_ids)
    .bind(&lr_eids)
    .bind(&ot_date)
    .bind(&ot_st)
    .bind(user_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO payroll_entries (
            id, employee_id, company_id, period_year, period_month,
            category, item_type, description, amount, is_taxable, is_processed
        )
        SELECT u.id, u.eid, $1, 2026, 12, 'earning', 'bonus', 'Perf Staged Bonus', u.amt, TRUE, FALSE
        FROM UNNEST($2::uuid[], $3::uuid[], $4::bigint[]) AS u(id, eid, amt)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(company_id)
    .bind(&pe_ids)
    .bind(&lr_eids)
    .bind(&pe_amt)
    .execute(pool)
    .await?;

    // 5. 5,000 notifications + 5,000 audit_logs
    let mut n_ids = Vec::with_capacity(5000);
    let mut n_read = Vec::with_capacity(5000);
    let mut a_ids = Vec::with_capacity(5000);
    for i in 0..5000_usize {
        n_ids.push(det_id(&format!("perf-notif:{i}")));
        n_read.push(i % 4 != 0);
        a_ids.push(det_id(&format!("perf-audit:{i}")));
    }

    sqlx::query(
        r#"
        INSERT INTO notifications (id, user_id, company_id, notification_type, title, message, is_read)
        SELECT u.id, $1, $2, 'system', 'Benchmark alert', 'Perf benchmark notification row', u.rd
        FROM UNNEST($3::uuid[], $4::bool[]) AS u(id, rd)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(user_id)
    .bind(company_id)
    .bind(&n_ids)
    .bind(&n_read)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, user_id, company_id, action, entity_type, description)
        SELECT u.id, $1, $2, 'benchmark_probe', 'employee', '[dev-seed] Perf benchmark audit row'
        FROM UNNEST($3::uuid[]) AS u(id)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(user_id)
    .bind(company_id)
    .bind(&a_ids)
    .execute(pool)
    .await?;

    println!("Perf scale insertion complete.");
    Ok(())
}
