//! Data access for the `leave_types` table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::portal::LeaveType;

/// Active leave types for a company, alphabetical (employee-facing picker).
pub async fn list_active(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<LeaveType>> {
    let types = sqlx::query_as!(
        LeaveType,
        r#"SELECT id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at
        FROM leave_types WHERE company_id = $1 AND is_active = TRUE ORDER BY name"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(types)
}

/// Whether an active leave type with this id exists in the company.
pub async fn exists_active(
    executor: impl Executor<'_, Database = Postgres>,
    leave_type_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM leave_types
            WHERE id = $1 AND company_id = $2 AND is_active = TRUE
        ) AS "exists!""#,
        leave_type_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// The `is_paid` flag for a leave type, or `None` if the type does not exist.
pub async fn get_is_paid(
    executor: impl Executor<'_, Database = Postgres>,
    leave_type_id: Uuid,
) -> AppResult<Option<bool>> {
    let is_paid = sqlx::query_scalar!(
        "SELECT is_paid FROM leave_types WHERE id = $1",
        leave_type_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(is_paid)
}

/// Find-or-create the system "Replacement Leave" type for a company, returning
/// its id (granted when an employee works a public holiday).
//
// NOTE: indentation matches the byte-exact SQL in the offline `.sqlx` cache
// (this upsert was originally nested inside an `if`).
pub async fn upsert_replacement_leave(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Uuid> {
    let rl_type_id = sqlx::query_scalar!(
        r#"INSERT INTO leave_types (company_id, name, description, default_days, is_paid, is_system)
            VALUES ($1, 'Replacement Leave', 'Auto-granted when working on public holidays', 0, TRUE, TRUE)
            ON CONFLICT (company_id, name) DO UPDATE SET updated_at = NOW()
            RETURNING id"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(rl_type_id)
}

/// All leave types for a company (including inactive), ordered system-first then active and alphabetical.
pub async fn list_all_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<LeaveType>> {
    let types = sqlx::query_as!(
        LeaveType,
        r#"SELECT id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at
        FROM leave_types
        WHERE company_id = $1
        ORDER BY is_system DESC, is_active DESC, name ASC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(types)
}

/// Fetch one leave type inside a company.
pub async fn find_by_id_in_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<LeaveType>> {
    let lt = sqlx::query_as!(
        LeaveType,
        r#"SELECT id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at
        FROM leave_types
        WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(lt)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    name: &str,
    description: Option<&str>,
    default_days: rust_decimal::Decimal,
    is_paid: bool,
    max_carry_forward: rust_decimal::Decimal,
    carry_forward_expiry_months: i32,
    count_mode: &str,
    prorate_mid_year: bool,
    requires_attachment: bool,
    tenure_tiers: Option<serde_json::Value>,
) -> AppResult<LeaveType> {
    let lt = sqlx::query_as!(
        LeaveType,
        r#"INSERT INTO leave_types (
            company_id, name, description, default_days, is_paid,
            max_carry_forward, carry_forward_expiry_months,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            is_active, is_system
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, TRUE, FALSE)
        RETURNING id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at"#,
        company_id,
        name,
        description,
        default_days,
        is_paid,
        max_carry_forward,
        carry_forward_expiry_months,
        count_mode,
        prorate_mid_year,
        requires_attachment,
        tenure_tiers,
    )
    .fetch_one(executor)
    .await?;
    Ok(lt)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    name: &str,
    description: Option<&str>,
    default_days: rust_decimal::Decimal,
    is_paid: bool,
    is_active: bool,
    max_carry_forward: rust_decimal::Decimal,
    carry_forward_expiry_months: i32,
    count_mode: &str,
    prorate_mid_year: bool,
    requires_attachment: bool,
    tenure_tiers: Option<serde_json::Value>,
) -> AppResult<LeaveType> {
    let lt = sqlx::query_as!(
        LeaveType,
        r#"UPDATE leave_types
        SET name = $3,
            description = $4,
            default_days = $5,
            is_paid = $6,
            is_active = $7,
            max_carry_forward = $8,
            carry_forward_expiry_months = $9,
            count_mode = $10,
            prorate_mid_year = $11,
            requires_attachment = $12,
            tenure_tiers = $13,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2
        RETURNING id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at"#,
        id,
        company_id,
        name,
        description,
        default_days,
        is_paid,
        is_active,
        max_carry_forward,
        carry_forward_expiry_months,
        count_mode,
        prorate_mid_year,
        requires_attachment,
        tenure_tiers,
    )
    .fetch_one(executor)
    .await?;
    Ok(lt)
}

pub async fn is_referenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let used = sqlx::query_scalar!(
        r#"SELECT (
            EXISTS(
                SELECT 1 FROM leave_balances lb
                JOIN employees e ON e.id = lb.employee_id
                WHERE lb.leave_type_id = $1 AND e.company_id = $2
            ) OR EXISTS(
                SELECT 1 FROM leave_requests lr
                WHERE lr.leave_type_id = $1 AND lr.company_id = $2
            )
        ) AS "used!""#,
        id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(used)
}

pub async fn delete_unused(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM leave_types WHERE id = $1 AND company_id = $2 AND is_system = FALSE",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn deactivate(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<LeaveType> {
    let lt = sqlx::query_as!(
        LeaveType,
        r#"UPDATE leave_types
        SET is_active = FALSE, updated_at = NOW()
        WHERE id = $1 AND company_id = $2
        RETURNING id, company_id, name, description, default_days, is_paid, is_active,
            max_carry_forward, carry_forward_expiry_months, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
            created_at, updated_at"#,
        id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(lt)
}
