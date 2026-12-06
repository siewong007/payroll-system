//! Data access for the `pay_components` catalog table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::pay_component::PayComponent;

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    category: Option<&str>,
    include_inactive: bool,
) -> AppResult<Vec<PayComponent>> {
    let rows = sqlx::query_as!(
        PayComponent,
        r#"SELECT id, company_id, code, name, description, category, item_type,
                  subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                  tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                  sort_order, is_system, is_active, created_by, updated_by, created_at, updated_at
           FROM pay_components
           WHERE company_id = $1
             AND ($2::text IS NULL OR category = $2)
             AND ($3::bool = TRUE OR is_active = TRUE)
           ORDER BY category DESC, sort_order ASC, name ASC"#,
        company_id,
        category,
        include_inactive,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<PayComponent>> {
    let row = sqlx::query_as!(
        PayComponent,
        r#"SELECT id, company_id, code, name, description, category, item_type,
                  subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                  tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                  sort_order, is_system, is_active, created_by, updated_by, created_at, updated_at
           FROM pay_components
           WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn get_by_code_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    code: &str,
) -> AppResult<Option<PayComponent>> {
    let row = sqlx::query_as!(
        PayComponent,
        r#"SELECT id, company_id, code, name, description, category, item_type,
                  subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                  tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                  sort_order, is_system, is_active, created_by, updated_by, created_at, updated_at
           FROM pay_components
           WHERE company_id = $1 AND lower(btrim(code)) = lower(btrim($2)) AND is_active = TRUE"#,
        company_id,
        code,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    code: &str,
    name: &str,
    description: Option<&str>,
    category: &str,
    item_type: &str,
    subject_to_epf: bool,
    subject_to_socso: bool,
    subject_to_eis: bool,
    subject_to_pcb: bool,
    subject_to_hrdf: bool,
    tax_exempt_cap_sen: Option<i64>,
    proration_mode: &str,
    ea_form_box: Option<&str>,
    gl_account_code: Option<&str>,
    sort_order: i32,
    actor_id: Uuid,
) -> AppResult<PayComponent> {
    let row = sqlx::query_as!(
        PayComponent,
        r#"INSERT INTO pay_components (
               company_id, code, name, description, category, item_type,
               subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
               tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
               sort_order, is_system, is_active, created_by, updated_by
           )
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, FALSE, TRUE, $17, $17)
           RETURNING id, company_id, code, name, description, category, item_type,
                     subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                     tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                     sort_order, is_system, is_active, created_by, updated_by, created_at, updated_at"#,
        company_id,
        code,
        name,
        description,
        category,
        item_type,
        subject_to_epf,
        subject_to_socso,
        subject_to_eis,
        subject_to_pcb,
        subject_to_hrdf,
        tax_exempt_cap_sen,
        proration_mode,
        ea_form_box,
        gl_account_code,
        sort_order,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    code: &str,
    name: &str,
    description: Option<&str>,
    category: &str,
    item_type: &str,
    subject_to_epf: bool,
    subject_to_socso: bool,
    subject_to_eis: bool,
    subject_to_pcb: bool,
    subject_to_hrdf: bool,
    tax_exempt_cap_sen: Option<i64>,
    proration_mode: &str,
    ea_form_box: Option<&str>,
    gl_account_code: Option<&str>,
    sort_order: i32,
    is_active: bool,
    actor_id: Uuid,
) -> AppResult<Option<PayComponent>> {
    let row = sqlx::query_as!(
        PayComponent,
        r#"UPDATE pay_components
           SET code = $3,
               name = $4,
               description = $5,
               category = $6,
               item_type = $7,
               subject_to_epf = $8,
               subject_to_socso = $9,
               subject_to_eis = $10,
               subject_to_pcb = $11,
               subject_to_hrdf = $12,
               tax_exempt_cap_sen = $13,
               proration_mode = $14,
               ea_form_box = $15,
               gl_account_code = $16,
               sort_order = $17,
               is_active = $18,
               updated_by = $19,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2
           RETURNING id, company_id, code, name, description, category, item_type,
                     subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                     tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                     sort_order, is_system, is_active, created_by, updated_by, created_at, updated_at"#,
        id,
        company_id,
        code,
        name,
        description,
        category,
        item_type,
        subject_to_epf,
        subject_to_socso,
        subject_to_eis,
        subject_to_pcb,
        subject_to_hrdf,
        tax_exempt_cap_sen,
        proration_mode,
        ea_form_box,
        gl_account_code,
        sort_order,
        is_active,
        actor_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn count_references(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT (
               (SELECT COUNT(*) FROM employee_allowances WHERE pay_component_id = $1 AND company_id = $2)
               + (SELECT COUNT(*) FROM payroll_entries WHERE pay_component_id = $1 AND company_id = $2)
               + (SELECT COUNT(*) FROM payroll_item_details pid
                  JOIN payroll_items pi ON pi.id = pid.payroll_item_id
                  JOIN payroll_runs pr ON pr.id = pi.payroll_run_id
                  WHERE pid.pay_component_id = $1 AND pr.company_id = $2)
           ) AS "count!""#,
        id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

pub async fn deactivate(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    actor_id: Uuid,
) -> AppResult<bool> {
    let res = sqlx::query!(
        r#"UPDATE pay_components
           SET is_active = FALSE, updated_by = $3, updated_at = NOW()
           WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
        actor_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let res = sqlx::query!(
        "DELETE FROM pay_components WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected() > 0)
}
