use payroll_system::core::datetime::ymd;
use payroll_system::services::merit_catalog;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::builders::{insert_employee, insert_user};
use super::helpers::det_id;
use super::shifts_attendance::HotelScenarioIds;

pub(super) async fn seed_merit_and_archive(
    pool: &PgPool,
    pw_hash: &str,
    c_kl: Uuid,
    pg_kl: Uuid,
    kl_admin_id: Uuid,
    hotel: &HotelScenarioIds,
) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Seed official 71-row HOTEL_SHEET merit & demerit catalog on Salim Inn Hospitality
    for (idx, item) in merit_catalog::HOTEL_SHEET.iter().enumerate() {
        let item_id = det_id(&format!("merit-item:hotel:{}", item.key));
        sqlx::query(
            r#"
            INSERT INTO merit_items (
                id, company_id, department, polarity, name, score_mode,
                points, guidance, template_key, sort_order, is_active
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, TRUE)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(item_id)
        .bind(hotel.company_id)
        .bind(item.department)
        .bind(item.polarity)
        .bind(item.name)
        .bind(item.score_mode)
        .bind(item.points)
        .bind(item.guidance)
        .bind(item.key)
        .bind(idx as i32)
        .execute(pool)
        .await?;
    }

    // Add 1 custom active merit item + 1 deactivated historical item
    let custom_item_id = det_id("merit-item:hotel:custom-review");
    sqlx::query(
        r#"
        INSERT INTO merit_items (
            id, company_id, department, polarity, name, score_mode,
            points, guidance, sort_order, is_active
        ) VALUES (
            $1, $2, 'Receptionist', 'merit', 'Guest 5-Star Review Mention',
            'fixed', 5, 'Named positively on verified booking review', 900, TRUE
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(custom_item_id)
    .bind(hotel.company_id)
    .execute(pool)
    .await?;

    let legacy_item_id = det_id("merit-item:hotel:legacy-uniform");
    let legacy_already: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM merit_items WHERE id = $1)")
            .bind(legacy_item_id)
            .fetch_one(pool)
            .await?;
    if !legacy_already {
        sqlx::query(
            r#"
            INSERT INTO merit_items (
                id, company_id, department, polarity, name, score_mode,
                points, guidance, sort_order, is_active
            ) VALUES (
                $1, $2, 'Housekeeping', 'demerit', 'Legacy Uniform Code Check (Retired)',
                'fixed', -2, 'Historical item deactivated after policy update', 901, TRUE
            )
            "#,
        )
        .bind(legacy_item_id)
        .bind(hotel.company_id)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO merit_entries (
                id, company_id, employee_id, item_id, occurred_on,
                quantity, points_applied, note, recorded_by
            ) VALUES ($1, $2, $3, $4, DATE '2026-11-10', 1, -2, 'Historical mark before item retired', $5)
            "#,
        )
        .bind(det_id("merit-entry:hotel:legacy-hist"))
        .bind(hotel.company_id)
        .bind(hotel.employees[3])
        .bind(legacy_item_id)
        .bind(hotel.manager_id)
        .execute(pool)
        .await?;

        sqlx::query("UPDATE merit_items SET is_active = FALSE WHERE id = $1")
            .bind(legacy_item_id)
            .execute(pool)
            .await?;
    }

    // Look up key catalog items from HOTEL_SHEET by template_key for Dec & Nov 2026 score bands:
    // Fixed merit (`hk.m.03` = +3, `rc.m.01` = +2), fixed demerit (`hk.d.01` = -3, `rc.d.01` = -2),
    // and per_minute late items (`hk.d.late` / `rc.d.late` = -1/min).
    let hk_merit_3 = det_id("merit-item:hotel:hk.m.03");
    let hk_merit_2 = det_id("merit-item:hotel:hk.m.01");
    let rc_late = det_id("merit-item:hotel:rc.d.late");
    let rc_demerit_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM merit_items WHERE company_id = $1 AND department = 'Receptionist' AND polarity = 'demerit' AND score_mode = 'fixed' ORDER BY sort_order LIMIT 1",
    )
    .bind(hotel.company_id)
    .fetch_one(pool)
    .await?;
    let hk_demerit_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM merit_items WHERE company_id = $1 AND department = 'Housekeeping' AND polarity = 'demerit' AND score_mode = 'fixed' ORDER BY sort_order LIMIT 1",
    )
    .bind(hotel.company_id)
    .fetch_one(pool)
    .await?;

    let rc_demerit_pts: i32 = sqlx::query_scalar("SELECT points FROM merit_items WHERE id = $1")
        .bind(rc_demerit_id)
        .fetch_one(pool)
        .await?;
    let hk_demerit_pts: i32 = sqlx::query_scalar("SELECT points FROM merit_items WHERE id = $1")
        .bind(hk_demerit_id)
        .fetch_one(pool)
        .await?;

    // Target monthly bands in Dec 2026 (base = 100):
    //   Emp 0 (Hana):       100 + 5 + 3 = 108  -> excellent (>=95)
    //   Emp 1 (Razak):      100 - 10 = 90      -> very_good (85..94) via 10 min late
    //   Emp 2 (Mei Ling):   100 - 20 = 80      -> good (75..84) via 20 min late
    //   Emp 3 (Budi):       100 + (hk_demerit_pts * 7) (~65..72) -> satisfactory (60..74)
    //   Emp 4 (Kavitha):    100 + (rc_demerit_pts * 20) (<60)     -> needs_improvement (<60)
    let budi_qty = (35 / hk_demerit_pts.abs().max(1)).clamp(1, 50);
    let kav_qty = (45 / rc_demerit_pts.abs().max(1)).clamp(1, 50);

    let entries = [
        // Dec 2026 bands
        (
            "dec-hana-1",
            hotel.employees[0],
            custom_item_id,
            ymd(2026, 12, 2).unwrap(),
            1,
            5,
            "Excellent guest feedback",
        ),
        (
            "dec-hana-2",
            hotel.employees[0],
            hk_merit_3,
            ymd(2026, 12, 4).unwrap(),
            1,
            3,
            "VIP suite seasonal setup",
        ),
        (
            "dec-razak-1",
            hotel.employees[1],
            rc_late,
            ymd(2026, 12, 3).unwrap(),
            10,
            -10,
            "10 mins late for shift handover",
        ),
        (
            "dec-meiling-1",
            hotel.employees[2],
            rc_late,
            ymd(2026, 12, 3).unwrap(),
            20,
            -20,
            "20 mins late on morning desk",
        ),
        (
            "dec-budi-1",
            hotel.employees[3],
            hk_demerit_id,
            ymd(2026, 12, 2).unwrap(),
            budi_qty,
            hk_demerit_pts * budi_qty,
            "Inspection checklist demerits",
        ),
        (
            "dec-kavitha-1",
            hotel.employees[4],
            rc_demerit_id,
            ymd(2026, 12, 1).unwrap(),
            kav_qty,
            rc_demerit_pts * kav_qty,
            "Multiple escalation breaches",
        ),
        // Nov 2026 prior-month history
        (
            "nov-hana-1",
            hotel.employees[0],
            hk_merit_2,
            ymd(2026, 11, 18).unwrap(),
            1,
            2,
            "Zero defect room audits",
        ),
        (
            "nov-razak-1",
            hotel.employees[1],
            custom_item_id,
            ymd(2026, 11, 22).unwrap(),
            1,
            5,
            "Positive TripAdvisor review",
        ),
    ];

    for (ekey, emp_id, item_id, occurred_on, qty, pts, note) in entries {
        let eid = det_id(&format!("merit-entry:hotel:{ekey}"));
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM merit_entries WHERE id = $1)")
                .bind(eid)
                .fetch_one(pool)
                .await?;
        if !exists {
            sqlx::query(
                r#"
                INSERT INTO merit_entries (
                    id, company_id, employee_id, item_id, occurred_on,
                    quantity, points_applied, note, recorded_by
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                "#,
            )
            .bind(eid)
            .bind(hotel.company_id)
            .bind(emp_id)
            .bind(item_id)
            .bind(occurred_on)
            .bind(qty)
            .bind(pts)
            .bind(note)
            .bind(hotel.manager_id)
            .execute(pool)
            .await?;
        }
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, user_id, company_id, action, entity_type, entity_id, new_values, description)
        VALUES ($1, $2, $3, 'create', 'merit_entry', $4, $5, '[dev-seed] Seeded monthly merit & demerit entries across all score bands')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("audit:merit-seed"))
    .bind(hotel.manager_id)
    .bind(hotel.company_id)
    .bind(hotel.employees[0])
    .bind(json!({"points_applied": 8}))
    .execute(pool)
    .await?;

    // 2. Leaver archive lifecycle (`archived_at` on employees & users)
    let emp_archived = insert_employee(
        pool,
        "kl-archived-leaver",
        c_kl,
        Some(pg_kl),
        "KL-ARC-01",
        "Syafiqah Archived Leaver",
        Some(ymd(1992, 6, 14).unwrap()),
        "female",
        "malay",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        true,
        0,
        0,
        0,
        "Operations",
        "Operations Executive",
        "permanent",
        ymd(2024, 2, 1).unwrap(),
        None,
        None,
        Some(ymd(2026, 10, 31).unwrap()),
        Some("BETTER_OPPORTUNITY"),
        420_000,
        None,
        None,
        "5140-8800-9901",
        false,
        "archived-leaver@aureliatech.test",
    )
    .await?;

    let archived_user_id = insert_user(
        pool,
        "kl-archived-user",
        "archived-leaver@aureliatech.test",
        pw_hash,
        "Syafiqah Archived Leaver",
        Some(c_kl),
        Some(emp_archived),
        &["employee"],
        false,
        false,
        false,
        &[c_kl],
    )
    .await?;

    sqlx::query(
        r#"
        UPDATE employees
        SET archived_at = NOW() - INTERVAL '10 days',
            updated_by = $2,
            is_active = FALSE
        WHERE id = $1 AND archived_at IS NULL
        "#,
    )
    .bind(emp_archived)
    .bind(kl_admin_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        UPDATE users
        SET archived_at = NOW() - INTERVAL '10 days',
            is_active = FALSE
        WHERE id = $1 AND archived_at IS NULL
        "#,
    )
    .bind(archived_user_id)
    .execute(pool)
    .await?;

    // Restored-but-inactive leaver awaiting super-admin reactivation
    let emp_restored = insert_employee(
        pool,
        "kl-restored-leaver",
        c_kl,
        Some(pg_kl),
        "KL-RST-01",
        "Daniel Restored Inactive",
        Some(ymd(1990, 11, 5).unwrap()),
        "male",
        "chinese",
        "Malaysian",
        "citizen",
        "married",
        true,
        1,
        Some("A"),
        false,
        0,
        0,
        0,
        "Engineering",
        "QA Analyst",
        "permanent",
        ymd(2023, 5, 1).unwrap(),
        None,
        None,
        Some(ymd(2026, 9, 30).unwrap()),
        Some("RELOCATION"),
        460_000,
        None,
        None,
        "5140-8800-9902",
        false,
        "restored-leaver@aureliatech.test",
    )
    .await?;

    let _ = insert_user(
        pool,
        "kl-restored-user",
        "restored-leaver@aureliatech.test",
        pw_hash,
        "Daniel Restored Inactive",
        Some(c_kl),
        Some(emp_restored),
        &["employee"],
        false,
        false,
        false,
        &[c_kl],
    )
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, user_id, company_id, action, entity_type, entity_id, new_values, description)
        VALUES
            ($1, $2, $3, 'archive', 'employee', $4, '{"archived":true}'::jsonb, '[dev-seed] Archived departed employee leaver'),
            ($5, $2, $3, 'unarchive', 'employee', $6, '{"archived":false,"is_active":false}'::jsonb, '[dev-seed] Restored leaver awaiting super_admin reactivation')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("audit:archive-leaver"))
    .bind(kl_admin_id)
    .bind(c_kl)
    .bind(emp_archived)
    .bind(det_id("audit:unarchive-leaver"))
    .bind(emp_restored)
    .execute(pool)
    .await?;

    Ok(())
}
