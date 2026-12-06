use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::helpers::det_id;
use super::shifts_attendance::HotelScenarioIds;

#[allow(clippy::too_many_arguments)]
pub(super) async fn seed_code_setup_and_pay_components(
    pool: &PgPool,
    super_admin_id: Uuid,
    c_kl: Uuid,
    c_jb: Uuid,
    c_sg: Uuid,
    hotel: &HotelScenarioIds,
    emp_kl_std: Uuid,
) -> Result<(), Box<dyn std::error::Error>> {
    let has_code_setup: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.code_groups')::text")
            .fetch_one(pool)
            .await?;
    let has_pay_components: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.pay_components')::text")
            .fetch_one(pool)
            .await?;

    if has_code_setup.is_none() || has_pay_components.is_none() {
        return Ok(());
    }

    // 1. Provision default code_items + 11 Malaysian pay_components on all 4 companies
    for cid in [c_kl, c_jb, c_sg, hotel.company_id] {
        sqlx::query("SELECT provision_company_defaults($1, $2)")
            .bind(cid)
            .bind(super_admin_id)
            .execute(pool)
            .await?;
    }

    // 2. Seed company-scoped code_items (`DEPARTMENT`, `DESIGNATION`, `BRANCH`, `COST_CENTRE`, hybrid overrides, & inactive)
    let custom_codes = [
        (
            c_kl,
            "DEPARTMENT",
            "ENG",
            "Engineering",
            json!({"ms":"Kejuruteraan"}),
            true,
        ),
        (
            c_kl,
            "DEPARTMENT",
            "FIN",
            "Finance",
            json!({"ms":"Kewangan"}),
            true,
        ),
        (
            c_kl,
            "DESIGNATION",
            "SWE",
            "Software Engineer",
            json!({}),
            true,
        ),
        (
            c_kl,
            "BRANCH",
            "KLCC",
            "Menara KLCC HQ",
            json!({"state":"MY-14"}),
            true,
        ),
        (
            c_kl,
            "COST_CENTRE",
            "CC-100",
            "Core Product Delivery",
            json!({}),
            true,
        ),
        (
            c_kl,
            "COST_CENTRE",
            "CC-999",
            "Legacy Decommissioned Unit",
            json!({}),
            false,
        ),
        (
            c_kl,
            "TEAM_TAG",
            "PLATFORM",
            "Platform Security",
            json!({"color":"violet"}),
            true,
        ),
        (
            hotel.company_id,
            "DEPARTMENT",
            "HOUSEKEEPING",
            "Housekeeping",
            json!({"ms":"Pengemasan"}),
            true,
        ),
        (
            hotel.company_id,
            "DEPARTMENT",
            "RECEPTIONIST",
            "Receptionist",
            json!({"ms":"Penyambut Tetamu"}),
            true,
        ),
        (
            hotel.company_id,
            "BRANCH",
            "PENANG",
            "George Town Flagship Inn",
            json!({"state":"MY-07"}),
            true,
        ),
    ];

    for (cid, group, code, label, labels_i18n, active) in custom_codes {
        sqlx::query(
            r#"
            INSERT INTO code_items (
                id, company_id, group_code, code, label, labels_i18n,
                sort_order, is_system, is_active, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, 50, FALSE, $7, $8)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("code-item:{cid}:{group}:{code}")))
        .bind(cid)
        .bind(group)
        .bind(code)
        .bind(label)
        .bind(labels_i18n)
        .bind(active)
        .bind(super_admin_id)
        .execute(pool)
        .await?;
    }

    // 3. Seed custom pay_components (company overrides beyond the 11 system defaults)
    let shift_allow_id = det_id("pay-comp:hotel:NIGHT_SHIFT_ALLOWANCE");
    let housing_allow_id = det_id("pay-comp:kl:HOUSING_ALLOWANCE");
    sqlx::query(
        r#"
        INSERT INTO pay_components (
            id, company_id, code, name, description, category, item_type,
            subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
            tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code, sort_order, is_system, created_by
        ) VALUES
            (
                $1, $2, 'NIGHT_SHIFT_ALLOWANCE', 'Night Shift Allowance',
                'Overnight front desk and housekeeping shift differential', 'earning', 'allowance',
                TRUE, TRUE, TRUE, TRUE, TRUE, NULL, 'none', 'B1b', '5012', 120, FALSE, $5
            ),
            (
                $3, $4, 'HOUSING_ALLOWANCE', 'Housing Allowance',
                'Monthly housing stipend for relocated staff', 'earning', 'allowance',
                TRUE, TRUE, TRUE, TRUE, TRUE, NULL, 'calendar_days', 'B1b', '5015', 130, FALSE, $5
            )
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(shift_allow_id)
    .bind(hotel.company_id)
    .bind(housing_allow_id)
    .bind(c_kl)
    .bind(super_admin_id)
    .execute(pool)
    .await?;

    // 4. Link pay_component_id on KL allowance, staged payroll_entries, and hotel payroll_item_details
    let kl_fixed_allow: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM pay_components WHERE company_id = $1 AND code = 'FIXED_ALLOWANCE' LIMIT 1",
    )
    .bind(c_kl)
    .fetch_optional(pool)
    .await?;

    if let Some(comp_id) = kl_fixed_allow {
        sqlx::query(
            r#"
            UPDATE employee_allowances
            SET pay_component_id = $2
            WHERE company_id = $1 AND employee_id = $3 AND pay_component_id IS NULL
            "#,
        )
        .bind(c_kl)
        .bind(comp_id)
        .bind(emp_kl_std)
        .execute(pool)
        .await?;
    }

    let kl_bonus_comp: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM pay_components WHERE company_id = $1 AND code = 'BONUS' LIMIT 1",
    )
    .bind(c_kl)
    .fetch_optional(pool)
    .await?;
    if let Some(comp_id) = kl_bonus_comp {
        sqlx::query(
            r#"
            UPDATE payroll_entries
            SET pay_component_id = $2
            WHERE company_id = $1 AND item_type = 'bonus' AND pay_component_id IS NULL
            "#,
        )
        .bind(c_kl)
        .bind(comp_id)
        .execute(pool)
        .await?;
    }

    sqlx::query(
        r#"
        UPDATE payroll_item_details pid
        SET pay_component_id = $2
        FROM payroll_items pi
        JOIN payroll_runs pr ON pr.id = pi.payroll_run_id
        WHERE pid.payroll_item_id = pi.id
          AND pr.company_id = $1
          AND pid.item_type = 'allowance'
          AND pid.pay_component_id IS NULL
        "#,
    )
    .bind(c_kl)
    .bind(housing_allow_id)
    .execute(pool)
    .await?;

    Ok(())
}
