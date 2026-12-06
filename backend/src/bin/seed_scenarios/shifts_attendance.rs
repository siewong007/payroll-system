use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use payroll_system::core::crypto::sha256_hex;
use payroll_system::core::datetime::{hms, utc_ymd_hms, ymd};
use rust_decimal_macros::dec;
use sqlx::PgPool;
use time::Duration as TimeDuration;
use uuid::Uuid;

use super::builders::{
    configure_company_attendance_security, ensure_group, ensure_leave_type,
    insert_company_with_defaults, insert_employee, insert_user,
};
use super::helpers::{det_id, synthetic_p256dh_and_auth};

pub(super) struct HotelScenarioIds {
    pub(super) company_id: Uuid,
    pub(super) manager_id: Uuid,
    pub(super) payroll_group_id: Uuid,
    pub(super) employees: [Uuid; 5],
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn seed_shifts_and_attendance(
    pool: &PgPool,
    pw_hash: &str,
    super_admin_id: Uuid,
    payroll_admin_id: Uuid,
    finance_id: Uuid,
    exec_id: Uuid,
    c_kl: Uuid,
    c_jb: Uuid,
    c_sg: Uuid,
    kl_admin_id: Uuid,
    emp_kl_std: Uuid,
    kl_employee_user_id: Uuid,
    qr_kiosk_live: Uuid,
    qr_hotel_outbox: Option<Uuid>,
) -> Result<HotelScenarioIds, Box<dyn std::error::Error>> {
    let _ = qr_hotel_outbox;

    // 1. Seed 4th multi-tenant company: Salim Inn Hospitality Sdn Bhd (7-day hotel operations)
    let c_hotel = insert_company_with_defaults(
        pool,
        "hotel",
        "Salim Inn Hospitality Sdn Bhd",
        "202301012233",
        "George Town",
        "Pulau Pinang",
        "Malaysia",
        "Asia/Kuala_Lumpur",
        "warn",
        "learn",
        "qr_and_face_id",
        true,
        26,
        Some(ymd(2026, 11, 25).unwrap()),
        hms(7, 0, 0).unwrap(),
        hms(15, 0, 0).unwrap(),
        [true, true, true, true, true, true, true], // 7-day hospitality calendar
    )
    .await?;

    configure_company_attendance_security(
        pool,
        c_hotel,
        Some("/api/uploads/dev-seed-hotel-logo.png"),
        "enforce",
        true,
        "required",
        30,
    )
    .await?;
    configure_company_attendance_security(
        pool,
        c_kl,
        Some("/api/uploads/dev-seed-kl-logo.png"),
        "warn",
        true,
        "optional",
        30,
    )
    .await?;

    // Grant multi-company global personas membership in Salim Inn as well
    for uid in [super_admin_id, payroll_admin_id, finance_id, exec_id] {
        sqlx::query(
            "INSERT INTO user_companies (user_id, company_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(uid)
        .bind(c_hotel)
        .execute(pool)
        .await?;
    }

    // Seed hotel logo & KL logo in uploaded_files so logo URLs resolve cleanly
    for (uid_key, cid, fname, actor) in [
        (
            "hotel-logo",
            c_hotel,
            "dev-seed-hotel-logo.png",
            super_admin_id,
        ),
        ("kl-logo", c_kl, "dev-seed-kl-logo.png", kl_admin_id),
        (
            "hotel-checkin-1",
            c_hotel,
            "dev-seed-checkin-photo-1.jpg",
            super_admin_id,
        ),
        (
            "hotel-checkout-1",
            c_hotel,
            "dev-seed-checkout-photo-1.jpg",
            super_admin_id,
        ),
    ] {
        let _ = uid_key;
        sqlx::query(
            r#"
            INSERT INTO uploaded_files (stored_name, company_id, uploaded_by, file_size_bytes)
            VALUES ($1, $2, $3, 48120)
            ON CONFLICT (stored_name) DO NOTHING
            "#,
        )
        .bind(fname)
        .bind(cid)
        .bind(actor)
        .execute(pool)
        .await?;
    }

    // Hotel payroll group & leave types
    let pg_hotel = ensure_group(
        pool,
        "hotel-ops",
        c_hotel,
        "Hotel Shift Crew",
        "7-day front desk & housekeeping operations",
    )
    .await?;

    let hotel_lt_annual = ensure_leave_type(
        pool,
        "hotel-annual",
        c_hotel,
        "Annual Leave",
        dec!(14.0),
        true,
        dec!(7.0),
        12,
        true,
    )
    .await?;
    let _ = ensure_leave_type(
        pool,
        "hotel-sick",
        c_hotel,
        "Sick Leave",
        dec!(14.0),
        true,
        dec!(0.0),
        0,
        true,
    )
    .await?;

    // Hotel admin & manager users
    let hotel_admin_id = insert_user(
        pool,
        "hotel-admin",
        "admin@saliminn-demo.test",
        pw_hash,
        "Salim Inn Admin",
        Some(c_hotel),
        None,
        &["admin"],
        true,
        false,
        false,
        &[c_hotel],
    )
    .await?;

    // 5 hotel employees (Housekeeping + Receptionist, including a foreigner for LINDUNG 24h)
    let emp_specs = [
        (
            "hotel-emp-1",
            "SI-001",
            "Nurul Hana Mansor",
            ymd(1994, 4, 12).unwrap(),
            "female",
            "malay",
            "Malaysian",
            "citizen",
            Some("A"),
            true,
            "Housekeeping",
            "Senior Room Attendant",
            260_000_i64,
            "hana@saliminn-demo.test",
        ),
        (
            "hotel-emp-2",
            "SI-002",
            "Muhammad Razak Ismail",
            ymd(1991, 9, 3).unwrap(),
            "male",
            "malay",
            "Malaysian",
            "citizen",
            Some("A"),
            true,
            "Receptionist",
            "Night Auditor",
            310_000_i64,
            "razak@saliminn-demo.test",
        ),
        (
            "hotel-emp-3",
            "SI-003",
            "Mei Ling Tan",
            ymd(1996, 1, 20).unwrap(),
            "female",
            "chinese",
            "Malaysian",
            "citizen",
            Some("A"),
            false,
            "Receptionist",
            "Front Desk Executive",
            290_000_i64,
            "meiling@saliminn-demo.test",
        ),
        (
            "hotel-emp-4",
            "SI-004",
            "Budi Santoso",
            ymd(1993, 7, 18).unwrap(),
            "male",
            "other",
            "Indonesian",
            "foreigner",
            Some("B"),
            true,
            "Housekeeping",
            "Public Area Cleaner",
            195_000_i64,
            "budi@saliminn-demo.test",
        ),
        (
            "hotel-emp-5",
            "SI-005",
            "Kavitha Subramaniam",
            ymd(1989, 11, 28).unwrap(),
            "female",
            "indian",
            "Malaysian",
            "citizen",
            Some("A"),
            false,
            "Receptionist",
            "Duty Supervisor",
            360_000_i64,
            "kavitha@saliminn-demo.test",
        ),
    ];

    let mut hotel_emps = Vec::with_capacity(5);
    for (ekey, eno, fname, dob, gender, race, nat, res, epf_cat, muslim, dept, desig, sal, email) in
        emp_specs
    {
        let eid = insert_employee(
            pool,
            ekey,
            c_hotel,
            Some(pg_hotel),
            eno,
            fname,
            Some(dob),
            gender,
            race,
            nat,
            res,
            "single",
            false,
            0,
            epf_cat,
            muslim,
            0,
            0,
            0,
            dept,
            desig,
            "permanent",
            ymd(2025, 1, 15).unwrap(),
            None,
            None,
            None,
            None,
            sal,
            None,
            None,
            &format!("8800-1000-{}", &eno[eno.len() - 3..]),
            true,
            email,
        )
        .await?;
        hotel_emps.push(eid);
    }

    let emp_hana = hotel_emps[0];
    let emp_razak = hotel_emps[1];
    let emp_meiling = hotel_emps[2];
    let emp_budi = hotel_emps[3];
    let emp_kavitha = hotel_emps[4];

    let hotel_manager_id = insert_user(
        pool,
        "hotel-manager",
        "manager@saliminn-demo.test",
        pw_hash,
        "Kavitha Duty Manager",
        Some(c_hotel),
        Some(emp_kavitha),
        &["manager"],
        true,
        false,
        false,
        &[c_hotel],
    )
    .await?;

    let hana_user_id = insert_user(
        pool,
        "hotel-hana",
        "hana@saliminn-demo.test",
        pw_hash,
        "Nurul Hana Mansor",
        Some(c_hotel),
        Some(emp_hana),
        &["employee"],
        true,
        false,
        false,
        &[c_hotel],
    )
    .await?;

    let _ = insert_user(
        pool,
        "hotel-budi",
        "budi@saliminn-demo.test",
        pw_hash,
        "Budi Santoso",
        Some(c_hotel),
        Some(emp_budi),
        &["employee"],
        true,
        false,
        false,
        &[c_hotel],
    )
    .await?;

    // 2. Shift Templates (hotel fixed morning/afternoon/overnight/open + KL office templates)
    let st_morning = det_id("st:hotel:morning");
    let st_afternoon = det_id("st:hotel:afternoon");
    let st_overnight = det_id("st:hotel:overnight");
    let st_open = det_id("st:hotel:flexible");
    let st_kl_core = det_id("st:kl:core");
    let st_kl_open = det_id("st:kl:flexible");
    let st_jb_night = det_id("st:jb:night");
    let st_sg_core = det_id("st:sg:core");

    for (tid, cid, name, start, end, grace, is_open) in [
        (
            st_morning,
            c_hotel,
            "Morning Front Desk",
            "07:00:00",
            "15:00:00",
            10,
            false,
        ),
        (
            st_afternoon,
            c_hotel,
            "Afternoon Operations",
            "15:00:00",
            "23:00:00",
            10,
            false,
        ),
        (
            st_overnight,
            c_hotel,
            "Night Audit Shift",
            "22:00:00",
            "07:00:00",
            15,
            false,
        ),
        (
            st_open,
            c_hotel,
            "Flexible Supervisor",
            "00:00:00",
            "00:00:00",
            0,
            true,
        ),
        (
            st_kl_core,
            c_kl,
            "Core Office 09-18",
            "09:00:00",
            "18:00:00",
            15,
            false,
        ),
        (
            st_kl_open,
            c_kl,
            "Flexible Engineering",
            "00:00:00",
            "00:00:00",
            0,
            true,
        ),
        (
            st_jb_night,
            c_jb,
            "Plant Night Shift",
            "22:00:00",
            "07:00:00",
            15,
            false,
        ),
        (
            st_sg_core,
            c_sg,
            "SG Standard 08:30",
            "08:30:00",
            "17:30:00",
            10,
            false,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO shift_templates (id, company_id, name, start_time, end_time, grace_minutes, is_open)
            VALUES ($1, $2, $3, $4::time, $5::time, $6, $7)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(tid)
        .bind(cid)
        .bind(name)
        .bind(start)
        .bind(end)
        .bind(grace)
        .bind(is_open)
        .execute(pool)
        .await?;
    }

    // 3. Versioned employee_work_schedules (historical + current effective_from, day off, overnight, open)
    for dow in 0_i16..=6_i16 {
        // Hana: old Jan 2026 schedule, replaced in Oct 2026 with Wed rest day
        let old_id = det_id(&format!("ews:hana:202601:{dow}"));
        sqlx::query(
            r#"
            INSERT INTO employee_work_schedules (
                id, employee_id, company_id, day_of_week, start_time, end_time,
                grace_minutes, is_active, effective_from, is_day_off, shift_template_id, created_by, is_open
            ) VALUES ($1, $2, $3, $4, TIME '08:00:00', TIME '16:00:00', 10, TRUE, DATE '2026-01-01', FALSE, NULL, $5, FALSE)
            ON CONFLICT (employee_id, day_of_week, effective_from) DO NOTHING
            "#,
        )
        .bind(old_id)
        .bind(emp_hana)
        .bind(c_hotel)
        .bind(dow)
        .bind(hotel_admin_id)
        .execute(pool)
        .await?;

        let new_id = det_id(&format!("ews:hana:202610:{dow}"));
        let is_off = dow == 3; // Wednesday weekly rest day
        sqlx::query(
            r#"
            INSERT INTO employee_work_schedules (
                id, employee_id, company_id, day_of_week, start_time, end_time,
                grace_minutes, is_active, effective_from, is_day_off, shift_template_id, created_by, is_open
            ) VALUES (
                $1, $2, $3, $4,
                CASE WHEN $5 THEN TIME '00:00:00' ELSE TIME '07:00:00' END,
                CASE WHEN $5 THEN TIME '00:00:00' ELSE TIME '15:00:00' END,
                CASE WHEN $5 THEN 0 ELSE 10 END,
                NOT $5, DATE '2026-10-01', $5,
                CASE WHEN $5 THEN NULL ELSE $6 END,
                $7, FALSE
            )
            ON CONFLICT (employee_id, day_of_week, effective_from) DO NOTHING
            "#,
        )
        .bind(new_id)
        .bind(emp_hana)
        .bind(c_hotel)
        .bind(dow)
        .bind(is_off)
        .bind(st_morning)
        .bind(hotel_admin_id)
        .execute(pool)
        .await?;

        // Razak: Night auditor (22:00-07:00 overnight, Thu off)
        let razak_off = dow == 4;
        sqlx::query(
            r#"
            INSERT INTO employee_work_schedules (
                id, employee_id, company_id, day_of_week, start_time, end_time,
                grace_minutes, is_active, effective_from, is_day_off, shift_template_id, created_by, is_open
            ) VALUES (
                $1, $2, $3, $4,
                TIME '22:00:00', TIME '07:00:00', 15, NOT $5,
                DATE '2026-01-01', $5,
                CASE WHEN $5 THEN NULL ELSE $6 END,
                $7, FALSE
            )
            ON CONFLICT (employee_id, day_of_week, effective_from) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("ews:razak:202601:{dow}")))
        .bind(emp_razak)
        .bind(c_hotel)
        .bind(dow)
        .bind(razak_off)
        .bind(st_overnight)
        .bind(hotel_admin_id)
        .execute(pool)
        .await?;

        // Kavitha: Flexible open supervisor schedule (Mon-Fri open, Sat/Sun day off)
        let kav_off = dow == 0 || dow == 6;
        sqlx::query(
            r#"
            INSERT INTO employee_work_schedules (
                id, employee_id, company_id, day_of_week, start_time, end_time,
                grace_minutes, is_active, effective_from, is_day_off, shift_template_id, created_by, is_open
            ) VALUES (
                $1, $2, $3, $4, TIME '00:00:00', TIME '00:00:00', 0,
                NOT $5, DATE '2026-01-01', $5,
                CASE WHEN $5 THEN NULL ELSE $6 END,
                $7, NOT $5
            )
            ON CONFLICT (employee_id, day_of_week, effective_from) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("ews:kavitha:202601:{dow}")))
        .bind(emp_kavitha)
        .bind(c_hotel)
        .bind(dow)
        .bind(kav_off)
        .bind(st_open)
        .bind(hotel_admin_id)
        .execute(pool)
        .await?;
    }

    // Link existing KL employee schedule rows to shift template
    sqlx::query(
        r#"
        UPDATE employee_work_schedules
        SET shift_template_id = $2
        WHERE company_id = $1 AND shift_template_id IS NULL AND is_active = TRUE AND is_open = FALSE AND is_day_off = FALSE
        "#,
    )
    .bind(c_kl)
    .bind(st_kl_core)
    .execute(pool)
    .await?;

    // 4. One-date off days (`employee_shift_off_days`)
    for (okey, eid, cid, dt, actor) in [
        (
            "hana-dec08",
            emp_hana,
            c_hotel,
            ymd(2026, 12, 8).unwrap(),
            hotel_manager_id,
        ),
        (
            "razak-dec15",
            emp_razak,
            c_hotel,
            ymd(2026, 12, 15).unwrap(),
            hotel_manager_id,
        ),
        (
            "kl-std-dec18",
            emp_kl_std,
            c_kl,
            ymd(2026, 12, 18).unwrap(),
            kl_admin_id,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO employee_shift_off_days (id, company_id, employee_id, work_date, created_by)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (employee_id, work_date) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("offday:{okey}")))
        .bind(cid)
        .bind(eid)
        .bind(dt)
        .bind(actor)
        .execute(pool)
        .await?;
    }

    // 5. Dated roster overrides (`employee_dated_shifts`) covering fixed, overnight, and flexible
    for (cid, eid, dt, is_active, is_open, start, end, grace, tmpl, actor) in [
        (
            c_hotel,
            emp_hana,
            ymd(2026, 12, 9).unwrap(),
            true,
            false,
            "15:00:00",
            "23:00:00",
            10,
            Some(st_afternoon),
            hotel_manager_id,
        ),
        (
            c_hotel,
            emp_meiling,
            ymd(2026, 12, 10).unwrap(),
            true,
            false,
            "22:00:00",
            "07:00:00",
            15,
            Some(st_overnight),
            hotel_manager_id,
        ),
        (
            c_kl,
            emp_kl_std,
            ymd(2026, 12, 11).unwrap(),
            true,
            true,
            "00:00:00",
            "00:00:00",
            0,
            Some(st_kl_open),
            kl_admin_id,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO employee_dated_shifts (
                company_id, employee_id, work_date, is_active, is_open,
                start_time, end_time, grace_minutes, shift_template_id, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6::time, $7::time, $8, $9, $10)
            ON CONFLICT (employee_id, work_date) DO NOTHING
            "#,
        )
        .bind(cid)
        .bind(eid)
        .bind(dt)
        .bind(is_active)
        .bind(is_open)
        .bind(start)
        .bind(end)
        .bind(grace)
        .bind(tmpl)
        .bind(actor)
        .execute(pool)
        .await?;
    }

    // 6. Anti-buddy-punching (`employee_attendance_devices`, challenges, personal QR tokens, QR token claims)
    let dev_hana_approved = det_id("attdev:hana-approved");
    let dev_hana_pending_rot = det_id("attdev:hana-pending-rotation");
    let dev_kl_revoked = det_id("attdev:kl-revoked");

    let cookie_hana = det_id("cookie-dev:hana");
    let cookie_kl_emp = det_id("cookie-dev:kl-emp");
    let sess_hana = det_id("sess:hana-active");

    sqlx::query(
        r#"
        INSERT INTO user_sessions (id, user_id, user_agent, ip_address, expires_at)
        VALUES ($1, $2, 'Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)', '203.106.10.22'::inet, NOW() + INTERVAL '7 days')
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(sess_hana)
    .bind(hana_user_id)
    .execute(pool)
    .await?;

    for (did, cid, eid, uid, label, status, approver, revoker, revoke_reason, cookie_id) in [
        (
            dev_hana_approved,
            c_hotel,
            emp_hana,
            hana_user_id,
            "Hana iPhone 16 Pro (Primary)",
            "approved",
            Some(hotel_admin_id),
            None,
            None,
            cookie_hana,
        ),
        (
            dev_hana_pending_rot,
            c_hotel,
            emp_hana,
            hana_user_id,
            "Hana iPhone 17 (Pending Key Rotation)",
            "pending",
            None,
            None,
            None,
            cookie_hana,
        ),
        (
            dev_kl_revoked,
            c_kl,
            emp_kl_std,
            kl_employee_user_id,
            "Aisyah Old Android Phone",
            "revoked",
            Some(kl_admin_id),
            Some(kl_admin_id),
            Some("Device misplaced; replaced via HR"),
            cookie_kl_emp,
        ),
    ] {
        let already: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM employee_attendance_devices WHERE id = $1)",
        )
        .bind(did)
        .fetch_one(pool)
        .await?;
        if !already {
            let (pub_b64, _) = synthetic_p256dh_and_auth(11);
            let pub_bytes = URL_SAFE_NO_PAD.decode(&pub_b64)?;
            let fp = sha256_hex(&pub_bytes);
            sqlx::query(
                r#"
                INSERT INTO employee_attendance_devices (
                    id, company_id, employee_id, user_id, public_key_raw, public_key_fingerprint,
                    device_label, user_agent, cookie_device_id, status,
                    approved_by, approved_at, revoked_by, revoked_at, revoke_reason,
                    last_used_at, key_algorithm
                ) VALUES (
                    $1, $2, $3, $4, $5, $6,
                    $7, 'Mozilla/5.0 (Mobile; Dev Seed)', $8, $9,
                    $10, CASE WHEN $9 = 'approved' OR $9 = 'revoked' THEN NOW() - INTERVAL '14 days' ELSE NULL END,
                    $11, CASE WHEN $9 = 'revoked' THEN NOW() - INTERVAL '2 days' ELSE NULL END, $12,
                    CASE WHEN $9 = 'approved' THEN NOW() - INTERVAL '3 hours' ELSE NULL END, 'ES256'
                )
                ON CONFLICT (id) DO NOTHING
                "#,
            )
            .bind(did)
            .bind(cid)
            .bind(eid)
            .bind(uid)
            .bind(&pub_b64)
            .bind(&fp)
            .bind(label)
            .bind(cookie_id)
            .bind(status)
            .bind(approver)
            .bind(revoker)
            .bind(revoke_reason)
            .execute(pool)
            .await?;
        }
    }

    sqlx::query("UPDATE employees SET attendance_device_enrolled_once = TRUE WHERE id = ANY($1)")
        .bind([emp_hana, emp_kl_std])
        .execute(pool)
        .await?;

    // Device challenges (`check_in`, `personal_qr`)
    for (ckey, purpose, exp_secs) in [
        ("hana-checkin", "check_in", 45_i64),
        ("hana-personal-qr", "personal_qr", 45_i64),
    ] {
        sqlx::query(
            r#"
            INSERT INTO attendance_device_challenges (
                id, company_id, user_id, employee_id, nonce, purpose,
                expires_at, session_id, cookie_device_id
            ) VALUES (
                $1, $2, $3, $4, $5, $6,
                NOW() + ($7 || ' seconds')::interval, $8, $9
            )
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("att-chal:{ckey}")))
        .bind(c_hotel)
        .bind(hana_user_id)
        .bind(emp_hana)
        .bind(sha256_hex(format!("nonce:{ckey}").as_bytes()))
        .bind(purpose)
        .bind(exp_secs)
        .bind(sess_hana)
        .bind(cookie_hana)
        .execute(pool)
        .await?;
    }

    // Personal QR tokens (`check_in` active + `check_out` used)
    for (pkey, action, used, exp_secs) in [
        ("hana-active-in", "check_in", false, 60_i64),
        ("hana-used-out", "check_out", true, -300_i64),
    ] {
        sqlx::query(
            r#"
            INSERT INTO attendance_personal_qr_tokens (
                id, company_id, employee_id, user_id, token_hash, action,
                device_id, cookie_device_id, session_id, user_agent, used, expires_at
            ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9, 'Mozilla/5.0 (iPhone; Dev Seed)', $10,
                NOW() + ($11 || ' seconds')::interval
            )
            ON CONFLICT (token_hash) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pqr:{pkey}")))
        .bind(c_hotel)
        .bind(emp_hana)
        .bind(hana_user_id)
        .bind(sha256_hex(format!("personal-qr:{pkey}").as_bytes()))
        .bind(action)
        .bind(dev_hana_approved)
        .bind(cookie_hana)
        .bind(sess_hana)
        .bind(used)
        .bind(exp_secs)
        .execute(pool)
        .await?;
    }

    // Hotel kiosk credential + QR token + decode-time claims (`attendance_qr_token_claims`)
    let kiosk_hotel = det_id("kiosk:hotel-lobby");
    let raw_hotel_kiosk = "ksk-hotel-dev-seed-003";
    sqlx::query(
        r#"
        INSERT INTO attendance_kiosk_credentials (id, company_id, label, token_hash, token_prefix, created_by)
        VALUES ($1, $2, 'Salim Inn Reception iPad', $3, $4, $5)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(kiosk_hotel)
    .bind(c_hotel)
    .bind(sha256_hex(raw_hotel_kiosk.as_bytes()))
    .bind(&raw_hotel_kiosk[..8])
    .bind(hotel_admin_id)
    .execute(pool)
    .await?;

    let qr_hotel_live = det_id("qr:hotel-live");
    sqlx::query(
        r#"
        INSERT INTO attendance_qr_tokens (id, company_id, token, expires_at, used, kiosk_credential_id)
        VALUES ($1, $2, 'dev-seed-qr-hotel-live', NOW() + INTERVAL '5 minutes', FALSE, $3)
        ON CONFLICT (token) DO NOTHING
        "#,
    )
    .bind(qr_hotel_live)
    .bind(c_hotel)
    .bind(kiosk_hotel)
    .execute(pool)
    .await?;

    // One active decode-time QR claim on hotel kiosk + one consumed claim on KL kiosk
    sqlx::query(
        r#"
        INSERT INTO attendance_qr_token_claims (id, company_id, token_id, employee_id, expires_at, consumed_at)
        VALUES ($1, $2, $3, $4, NOW() + INTERVAL '30 seconds', NULL)
        ON CONFLICT (token_id, employee_id) DO NOTHING
        "#,
    )
    .bind(det_id("qr-claim:hotel-active"))
    .bind(c_hotel)
    .bind(qr_hotel_live)
    .bind(emp_hana)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO attendance_qr_token_claims (id, company_id, token_id, employee_id, expires_at, consumed_at)
        VALUES ($1, $2, $3, $4, NOW() + INTERVAL '30 seconds', NOW() - INTERVAL '2 minutes')
        ON CONFLICT (token_id, employee_id) DO NOTHING
        "#,
    )
    .bind(det_id("qr-claim:kl-consumed"))
    .bind(c_kl)
    .bind(qr_kiosk_live)
    .bind(emp_kl_std)
    .execute(pool)
    .await?;

    // 7. Hotel attendance records with verification photos, device proof, & anomaly flags
    let cin_photo = utc_ymd_hms(2026, 12, 4, 23, 2, 0).unwrap() - TimeDuration::days(1); // 07:02 MYT Dec 4
    let cout_photo = cin_photo + TimeDuration::hours(8);
    sqlx::query(
        r#"
        INSERT INTO attendance_records (
            id, company_id, employee_id, check_in_at, check_out_at, method, status,
            latitude, longitude, checkout_latitude, checkout_longitude,
            hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
            check_in_session_id, check_in_device_id, check_in_cookie_id,
            is_untrusted_device, anomaly_flags, check_in_photo_url, check_out_photo_url,
            qr_token_id, notes
        ) VALUES (
            $1, $2, $3, $4, $5, 'qr_and_face_id', 'present',
            5.4141, 100.3288, 5.4142, 100.3289,
            $6, $7, FALSE, FALSE,
            $8, $9, $10,
            FALSE, '{}'::text[], '/api/uploads/dev-seed-checkin-photo-1.jpg', '/api/uploads/dev-seed-checkout-photo-1.jpg',
            $11, 'Hotel front desk verified photo + trusted ES256 device'
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(det_id("att:hotel-hana-photo-ok"))
    .bind(c_hotel)
    .bind(emp_hana)
    .bind(cin_photo)
    .bind(cout_photo)
    .bind(dec!(8.00))
    .bind(dec!(0.00))
    .bind(sess_hana)
    .bind(dev_hana_approved)
    .bind(cookie_hana)
    .bind(qr_hotel_live)
    .execute(pool)
    .await?;

    // Anomalous check-in (`untrusted_device`, `outside_geofence`, `offsite_network`) so GET /api/attendance/anomalies has live rows
    let cin_anom = utc_ymd_hms(2026, 12, 4, 23, 28, 0).unwrap(); // 07:28 MYT Dec 5 (late)
    let cout_anom = cin_anom + TimeDuration::hours(8);
    sqlx::query(
        r#"
        INSERT INTO attendance_records (
            id, company_id, employee_id, check_in_at, check_out_at, method, status,
            latitude, longitude, checkout_latitude, checkout_longitude,
            hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
            is_untrusted_device, anomaly_flags, notes
        ) VALUES (
            $1, $2, $3, $4, $5, 'kiosk_photo', 'late',
            5.4300, 100.3500, 5.4301, 100.3502,
            $6, $7, TRUE, TRUE,
            TRUE, ARRAY['outside_geofence', 'offsite_network', 'untrusted_device']::text[],
            'Remote check-in flagged for HR review'
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(det_id("att:hotel-budi-anomaly"))
    .bind(c_hotel)
    .bind(emp_budi)
    .bind(cin_anom)
    .bind(cout_anom)
    .bind(dec!(7.50))
    .bind(dec!(0.00))
    .execute(pool)
    .await?;

    // Optional Wave 2 (1055_wave2_hospitality_ea1955) feature coverage:
    // split shifts, unpaid shift breaks, kiosk PIN, EA 1955 leave rules, and 2FA grace window.
    let has_wave2: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'companies' AND column_name = 'allow_split_shifts')",
    )
    .fetch_one(pool)
    .await?;

    if has_wave2 {
        sqlx::query("UPDATE companies SET allow_split_shifts = TRUE WHERE id = $1")
            .bind(c_hotel)
            .execute(pool)
            .await?;

        for (tid, break_mins) in [
            (st_morning, 60_i32),
            (st_afternoon, 60),
            (st_kl_core, 60),
            (st_sg_core, 60),
            (st_overnight, 30),
            (st_jb_night, 30),
            (st_open, 0),
            (st_kl_open, 0),
        ] {
            sqlx::query("UPDATE shift_templates SET unpaid_break_minutes = $2 WHERE id = $1")
                .bind(tid)
                .bind(break_mins)
                .execute(pool)
                .await?;
        }

        let kiosk_pin_hash = bcrypt::hash("2468", 4)?;
        sqlx::query("UPDATE attendance_kiosk_credentials SET pin_hash = $2 WHERE id = $1")
            .bind(kiosk_hotel)
            .bind(&kiosk_pin_hash)
            .execute(pool)
            .await?;

        sqlx::query(
            r#"
            UPDATE leave_types
            SET tenure_tiers = '[{"min_years":0,"max_years":2,"days":8},{"min_years":2,"max_years":5,"days":12},{"min_years":5,"max_years":null,"days":16}]'::jsonb,
                prorate_mid_year = TRUE
            WHERE company_id = $1 AND name = 'Annual Leave'
            "#,
        )
        .bind(c_hotel)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            UPDATE leave_types
            SET tenure_tiers = '[{"min_years":0,"max_years":2,"days":14},{"min_years":2,"max_years":5,"days":18},{"min_years":5,"max_years":null,"days":22}]'::jsonb,
                prorate_mid_year = FALSE
            WHERE company_id = $1 AND name = 'Sick Leave'
            "#,
        )
        .bind(c_hotel)
        .execute(pool)
        .await?;

        let hotel_lt_hosp = ensure_leave_type(
            pool,
            "hotel-hosp",
            c_hotel,
            "Hospitalisation Leave",
            dec!(60.0),
            true,
            dec!(0.0),
            0,
            true,
        )
        .await?;
        sqlx::query(
            "UPDATE leave_types SET requires_attachment = TRUE, prorate_mid_year = FALSE WHERE id = $1",
        )
        .bind(hotel_lt_hosp)
        .execute(pool)
        .await?;

        let hotel_lt_maternity = ensure_leave_type(
            pool,
            "hotel-maternity",
            c_hotel,
            "Maternity Leave",
            dec!(98.0),
            true,
            dec!(0.0),
            0,
            true,
        )
        .await?;
        sqlx::query(
            "UPDATE leave_types SET count_mode = 'calendar_days', prorate_mid_year = FALSE WHERE id = $1",
        )
        .bind(hotel_lt_maternity)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            UPDATE leave_balances
            SET carry_forward_expires_at = DATE '2026-06-30'
            WHERE employee_id = $1
              AND year = 2026
              AND (
                  carried_forward > 0
                  OR leave_type_id IN (SELECT id FROM leave_types WHERE name = 'Annual Leave')
              )
            "#,
        )
        .bind(emp_kl_std)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO leave_requests (
                id, employee_id, company_id, leave_type_id, start_date, end_date,
                days, half_day_session, reason, status, reviewed_by, reviewed_at, created_by
            ) VALUES (
                $1, $2, $3, $4, DATE '2026-05-14', DATE '2026-05-14',
                $5, 'am', 'Morning half-day clinic appointment', 'approved',
                $6, NOW() - INTERVAL '3 days', $7
            )
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id("lr:hotel-am-half"))
        .bind(emp_hana)
        .bind(c_hotel)
        .bind(hotel_lt_annual)
        .bind(dec!(0.5))
        .bind(hotel_admin_id)
        .bind(hotel_manager_id)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO leave_requests (
                id, employee_id, company_id, leave_type_id, start_date, end_date,
                days, year_allocations, reason, status, created_by
            ) VALUES (
                $1, $2, $3, $4, DATE '2026-12-30', DATE '2027-01-02',
                $5, '{"2026":2,"2027":1}'::jsonb,
                'Year-end cross-year annual leave split', 'pending', $6
            )
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id("lr:hotel-cross-year"))
        .bind(emp_hana)
        .bind(c_hotel)
        .bind(hotel_lt_annual)
        .bind(dec!(3.0))
        .bind(hotel_manager_id)
        .execute(pool)
        .await?;

        sqlx::query(
            "UPDATE users SET two_factor_grace_until = NOW() + INTERVAL '18 hours' WHERE id = $1",
        )
        .bind(hotel_manager_id)
        .execute(pool)
        .await?;
    }

    Ok(HotelScenarioIds {
        company_id: c_hotel,
        manager_id: hotel_manager_id,
        payroll_group_id: pg_hotel,
        employees: [emp_hana, emp_razak, emp_meiling, emp_budi, emp_kavitha],
    })
}
