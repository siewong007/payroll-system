//! Data access for the `employee_allowances` recurring allowance/deduction table.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::employee::EmployeeAllowance;

pub async fn list_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<EmployeeAllowance>> {
    let rows = sqlx::query_as!(
        EmployeeAllowance,
        r#"SELECT ea.id,
                  ea.employee_id,
                  ea.company_id,
                  ea.pay_component_id AS "pay_component_id?",
                  pc.code AS "pay_component_code?",
                  pc.name AS "pay_component_name?",
                  ea.category,
                  ea.name,
                  ea.description,
                  ea.amount,
                  COALESCE(ea.is_taxable, TRUE) AS "is_taxable!",
                  COALESCE(ea.is_recurring, TRUE) AS "is_recurring!",
                  ea.effective_from,
                  ea.effective_to,
                  ea.is_active,
                  ea.created_at,
                  ea.updated_at
           FROM employee_allowances ea
           LEFT JOIN pay_components pc ON pc.id = ea.pay_component_id
           WHERE ea.company_id = $1 AND ea.employee_id = $2
           ORDER BY ea.is_active DESC, ea.effective_from DESC, ea.name ASC"#,
        company_id,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn find_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<EmployeeAllowance>> {
    let row = sqlx::query_as!(
        EmployeeAllowance,
        r#"SELECT ea.id,
                  ea.employee_id,
                  ea.company_id,
                  ea.pay_component_id AS "pay_component_id?",
                  pc.code AS "pay_component_code?",
                  pc.name AS "pay_component_name?",
                  ea.category,
                  ea.name,
                  ea.description,
                  ea.amount,
                  COALESCE(ea.is_taxable, TRUE) AS "is_taxable!",
                  COALESCE(ea.is_recurring, TRUE) AS "is_recurring!",
                  ea.effective_from,
                  ea.effective_to,
                  ea.is_active,
                  ea.created_at,
                  ea.updated_at
           FROM employee_allowances ea
           LEFT JOIN pay_components pc ON pc.id = ea.pay_component_id
           WHERE ea.id = $1 AND ea.employee_id = $2 AND ea.company_id = $3"#,
        id,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn create(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    pay_component_id: Option<Uuid>,
    category: &str,
    name: &str,
    description: Option<&str>,
    amount: i64,
    is_taxable: bool,
    is_recurring: bool,
    effective_from: Date,
    effective_to: Option<Date>,
    actor_id: Uuid,
) -> AppResult<Uuid> {
    let inserted_id = sqlx::query_scalar!(
        r#"INSERT INTO employee_allowances (
               id, employee_id, company_id, pay_component_id,
               category, name, description, amount, is_taxable, is_recurring,
               effective_from, effective_to, is_active, created_by, updated_by
           )
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, TRUE, $13, $13)
           RETURNING id"#,
        id,
        employee_id,
        company_id,
        pay_component_id,
        category,
        name,
        description,
        amount,
        is_taxable,
        is_recurring,
        effective_from,
        effective_to,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(inserted_id)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    pay_component_id: Option<Uuid>,
    category: &str,
    name: &str,
    description: Option<&str>,
    amount: i64,
    is_taxable: bool,
    is_recurring: bool,
    effective_from: Date,
    effective_to: Option<Date>,
    is_active: bool,
    actor_id: Uuid,
) -> AppResult<u64> {
    let affected = sqlx::query!(
        r#"UPDATE employee_allowances
           SET pay_component_id = $4,
               category = $5,
               name = $6,
               description = $7,
               amount = $8,
               is_taxable = $9,
               is_recurring = $10,
               effective_from = $11,
               effective_to = $12,
               is_active = $13,
               updated_by = $14,
               updated_at = NOW()
           WHERE id = $1 AND employee_id = $2 AND company_id = $3"#,
        id,
        employee_id,
        company_id,
        pay_component_id,
        category,
        name,
        description,
        amount,
        is_taxable,
        is_recurring,
        effective_from,
        effective_to,
        is_active,
        actor_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(affected)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let affected = sqlx::query!(
        "DELETE FROM employee_allowances WHERE id = $1 AND employee_id = $2 AND company_id = $3",
        id,
        employee_id,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(affected)
}
