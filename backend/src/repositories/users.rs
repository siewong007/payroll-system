//! Data access for the `users` table.

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::user::{ExistingUser, User, UserContact};
use crate::models::user_company::UserRow;

pub async fn find_by_email(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
) -> AppResult<Option<ExistingUser>> {
    let row = sqlx::query_as!(
        ExistingUser,
        r#"SELECT id, roles, company_id, deleted_at IS NOT NULL AS "is_deleted!"
        FROM users WHERE lower(btrim(email)) = lower(btrim($1))"#,
        email,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn get_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<User>> {
    let user = sqlx::query_as!(
        User,
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
            employee_id, is_active, must_change_password, last_login, created_at, updated_at,
            failed_login_attempts, login_locked_until,
            step_up_failed_attempts, step_up_locked_until
        FROM users WHERE id = $1"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

pub async fn get_active_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<User>> {
    let user = sqlx::query_as!(
        User,
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
            employee_id, is_active, must_change_password, last_login, created_at, updated_at,
            failed_login_attempts, login_locked_until,
            step_up_failed_attempts, step_up_locked_until
        FROM users WHERE id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LockedUser {
    pub user: User,
    pub is_eligible: bool,
}

/// Lock any user row `FOR UPDATE` by ID and report whether the account is currently
/// active, non-deleted, and unarchived. Used in canonical lock order (`users -> user_sessions -> refresh_tokens`)
/// so concurrent session rotation and account revocation/archival never deadlock.
pub async fn lock_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<LockedUser>> {
    let row = sqlx::query!(
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
            employee_id, is_active, must_change_password, last_login, created_at, updated_at,
            failed_login_attempts, login_locked_until,
            step_up_failed_attempts, step_up_locked_until,
            (is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL) AS "is_eligible!"
        FROM users WHERE id = $1 FOR UPDATE"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| LockedUser {
        user: User {
            id: r.id,
            email: r.email,
            password_hash: r.password_hash,
            full_name: r.full_name,
            roles: r.roles,
            company_id: r.company_id,
            employee_id: r.employee_id,
            is_active: Some(r.is_active),
            must_change_password: r.must_change_password,
            last_login: r.last_login,
            created_at: r.created_at,
            updated_at: r.updated_at,
            failed_login_attempts: r.failed_login_attempts,
            login_locked_until: r.login_locked_until,
            step_up_failed_attempts: r.step_up_failed_attempts,
            step_up_locked_until: r.step_up_locked_until,
        },
        is_eligible: r.is_eligible,
    }))
}

/// Lock an active, non-deleted, unarchived user row `FOR UPDATE`.
pub async fn lock_active_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<User>> {
    let user = sqlx::query_as!(
        User,
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
            employee_id, is_active, must_change_password, last_login, created_at, updated_at,
            failed_login_attempts, login_locked_until,
            step_up_failed_attempts, step_up_locked_until
        FROM users WHERE id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL
        FOR UPDATE"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

pub async fn find_active_by_email(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
) -> AppResult<Option<User>> {
    let user = sqlx::query_as!(
        User,
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
            employee_id, is_active, must_change_password, last_login, created_at, updated_at,
            failed_login_attempts, login_locked_until,
            step_up_failed_attempts, step_up_locked_until
        FROM users WHERE lower(btrim(email)) = lower(btrim($1)) AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL"#,
        email,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

pub async fn find_active_contact_by_email(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
) -> AppResult<Option<UserContact>> {
    let user = sqlx::query_as!(
        UserContact,
        r#"SELECT u.id, u.email, u.full_name
           FROM users u
           WHERE lower(btrim(u.email)) = lower(btrim($1))
             AND u.is_active = TRUE
             AND u.deleted_at IS NULL
             AND u.archived_at IS NULL
             AND (
                 u.employee_id IS NULL
                 OR EXISTS (
                     SELECT 1 FROM employees e
                     WHERE e.id = u.employee_id
                       AND e.is_active = TRUE
                       AND e.deleted_at IS NULL
                       AND e.archived_at IS NULL
                 )
             )"#,
        email,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

/// `(email, full_name)` for a user by id; errors if the user does not exist.
pub async fn name_and_email(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<(String, String)> {
    let row = sqlx::query!("SELECT email, full_name FROM users WHERE id = $1", id)
        .fetch_one(executor)
        .await?;
    Ok((row.email, row.full_name))
}

pub async fn find_id_by_email(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        "SELECT id FROM users WHERE lower(btrim(email)) = lower(btrim($1))",
        email,
    )
    .fetch_optional(executor)
    .await?;
    Ok(id)
}

pub async fn find_id_by_email_excluding(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
    exclude_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        "SELECT id FROM users WHERE lower(btrim(email)) = lower(btrim($1)) AND id != $2",
        email,
        exclude_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(id)
}

/// Insert an admin-created user (first company as active), returning the projection.
///
/// `must_change_password` is set: an administrator chose and typed this password,
/// so the account holder must replace it with one only they know. Mirrors the
/// auto-provisioned employee accounts in `insert_employee_user`.
pub async fn insert_admin(
    executor: impl Executor<'_, Database = Postgres>,
    email: &str,
    password_hash: &str,
    full_name: &str,
    roles: &[String],
    company_id: Uuid,
) -> AppResult<UserRow> {
    let user = sqlx::query_as!(
        UserRow,
        r#"INSERT INTO users (email, password_hash, full_name, roles, company_id, must_change_password)
        VALUES ($1, $2, $3, $4, $5, TRUE)
        RETURNING id, email, full_name, roles, company_id, employee_id, is_active, created_at"#,
        email,
        password_hash,
        full_name,
        roles,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(user)
}

/// One page of users, newest first (super-admin view), optionally restricted to a
/// company and to a name/email search term.
///
/// Uses an `EXISTS` semi-join rather than `LEFT JOIN` + `DISTINCT`: the join form
/// multiplied each user by their company-link count and then paid a sort to
/// collapse the duplicates back, which also made `LIMIT` meaningless.
pub async fn list_page(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Option<Uuid>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<UserRow>> {
    let escaped = search.map(crate::repositories::escape_like);
    let users = sqlx::query_as!(
        UserRow,
        r#"SELECT u.id, u.email, u.full_name, u.roles, u.company_id,
                u.employee_id, u.is_active, u.created_at
            FROM users u
            WHERE u.deleted_at IS NULL
              AND ($1::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM user_companies uc
                    WHERE uc.user_id = u.id AND uc.company_id = $1))
              AND ($2::text IS NULL
                    OR lower((u.full_name::text || ' ' || u.email::text)) LIKE '%' || lower($2) || '%' ESCAPE '\')
            ORDER BY u.created_at DESC
            LIMIT $3 OFFSET $4"#,
        company_id,
        escaped.as_deref(),
        limit,
        offset,
    )
    .fetch_all(executor)
    .await?;
    Ok(users)
}

/// Total matching `list_page`'s filters, for the paginated response envelope.
pub async fn count_all(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Option<Uuid>,
    search: Option<&str>,
) -> AppResult<i64> {
    let escaped = search.map(crate::repositories::escape_like);
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!"
            FROM users u
            WHERE u.deleted_at IS NULL
              AND ($1::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM user_companies uc
                    WHERE uc.user_id = u.id AND uc.company_id = $1))
              AND ($2::text IS NULL
                    OR lower((u.full_name::text || ' ' || u.email::text)) LIKE '%' || lower($2) || '%' ESCAPE '\')"#,
        company_id,
        escaped.as_deref(),
    )
    .fetch_one(executor)
    .await?;
    Ok(total)
}

/// Role-filtered variant of `list_page` using runtime query binding so offline
/// `.sqlx` query macro cache stays untouched while filtering server-side.
pub async fn list_page_by_role(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Option<Uuid>,
    search: Option<&str>,
    role: &str,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<UserRow>> {
    let escaped = search.map(crate::repositories::escape_like);
    let users = sqlx::query_as::<_, UserRow>(
        r#"SELECT u.id, u.email, u.full_name, u.roles, u.company_id,
                u.employee_id, u.is_active, u.created_at
            FROM users u
            WHERE u.deleted_at IS NULL
              AND ($1::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM user_companies uc
                    WHERE uc.user_id = u.id AND uc.company_id = $1))
              AND ($2::text IS NULL
                    OR lower((u.full_name::text || ' ' || u.email::text)) LIKE '%' || lower($2) || '%' ESCAPE '\')
              AND u.roles @> ARRAY[$3]::varchar(50)[]
            ORDER BY u.created_at DESC
            LIMIT $4 OFFSET $5"#,
    )
    .bind(company_id)
    .bind(escaped.as_deref())
    .bind(role)
    .bind(limit)
    .bind(offset)
    .fetch_all(executor)
    .await?;
    Ok(users)
}

/// Total matching `list_page_by_role`'s filters.
pub async fn count_all_by_role(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Option<Uuid>,
    search: Option<&str>,
    role: &str,
) -> AppResult<i64> {
    let escaped = search.map(crate::repositories::escape_like);
    let total = sqlx::query_scalar::<_, i64>(
        r#"SELECT COUNT(*)
            FROM users u
            WHERE u.deleted_at IS NULL
              AND ($1::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM user_companies uc
                    WHERE uc.user_id = u.id AND uc.company_id = $1))
              AND ($2::text IS NULL
                    OR lower((u.full_name::text || ' ' || u.email::text)) LIKE '%' || lower($2) || '%' ESCAPE '\')
              AND u.roles @> ARRAY[$3]::varchar(50)[]"#,
    )
    .bind(company_id)
    .bind(escaped.as_deref())
    .bind(role)
    .fetch_one(executor)
    .await?;
    Ok(total)
}

/// Number of live accounts holding `super_admin`. Locks the matching rows
/// `FOR UPDATE` so concurrent demotions/deletions inside transactions serialize
/// instead of both observing count == 2.
pub async fn count_active_super_admins(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<i64> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id FROM users
        WHERE roles @> ARRAY['super_admin']::varchar(50)[] AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL
        ORDER BY id
        FOR UPDATE"#,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids.len() as i64)
}

pub async fn get_projection_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<UserRow>> {
    let user = sqlx::query_as!(
        UserRow,
        "SELECT id, email, full_name, roles, company_id, employee_id, is_active, created_at FROM users WHERE id = $1 AND deleted_at IS NULL",
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user)
}

/// Partial profile/roles update: COALESCE keeps unspecified fields; `roles` is
/// always set. Returns the updated projection, or `None` when no live row
/// matched — previously the row count was discarded, so updating a deleted or
/// non-existent user reported success.
pub async fn update_profile_and_roles(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    full_name: Option<&str>,
    email: Option<&str>,
    roles: &[String],
    is_active: Option<bool>,
) -> AppResult<Option<UserRow>> {
    let row = sqlx::query_as!(
        UserRow,
        r#"UPDATE users SET
            full_name = COALESCE($2, full_name),
            email = COALESCE($3, email),
            roles = $4,
            is_active = COALESCE($5, is_active),
            updated_at = NOW()
        WHERE id = $1 AND deleted_at IS NULL
        RETURNING id, email, full_name, roles, company_id, employee_id, is_active, created_at"#,
        id,
        full_name,
        email,
        roles,
        is_active,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

/// Points the active company at `company_id` only if the user is actually a
/// member of it. Returns false when they are not (or the account is deleted),
/// which closes the check-then-write race in `switch_company`.
pub async fn set_active_company_if_member(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let rows = sqlx::query!(
        r#"UPDATE users SET company_id = $2, updated_at = NOW()
        WHERE id = $1 AND deleted_at IS NULL AND archived_at IS NULL
          AND EXISTS (
            SELECT 1 FROM user_companies uc
            JOIN companies c ON c.id = uc.company_id
            WHERE uc.user_id = $1 AND uc.company_id = $2 AND c.is_active = TRUE)"#,
        user_id,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows > 0)
}

/// Clear active company on `users` (for `super_admin` users when no company is active).
pub async fn clear_active_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE users SET company_id = NULL, updated_at = NOW() WHERE id = $1",
        id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Unconditional active-company repoint. Used by the admin reassignment path,
/// which re-points to a link row written earlier in the same transaction (so
/// `set_active_company_if_member` would race its own uncommitted write).
pub async fn update_active_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE users SET company_id = $2, updated_at = NOW() WHERE id = $1",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Role sets of every live login linked to `employee_id` (either via explicit
/// `users.employee_id` or via normalized email match on the non-deleted
/// employee record in `company_id`).
pub async fn roles_linked_to_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<Vec<String>>> {
    let rows = sqlx::query_scalar!(
        r#"SELECT u.roles AS "roles!: Vec<String>"
        FROM users u
        WHERE u.deleted_at IS NULL
          AND (
              u.employee_id = $1
              OR EXISTS (
                  SELECT 1 FROM employees e
                  WHERE e.id = $1
                    AND e.company_id = $2
                    AND e.deleted_at IS NULL
                    AND e.email IS NOT NULL
                    AND btrim(e.email) <> ''
                    AND lower(btrim(u.email)) = lower(btrim(e.email))
              )
          )"#,
        employee_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Detach staff logins (anything beyond a sole `employee` role) from a deleted
/// employee record, so the login keeps working in its other companies instead
/// of failing every request on the deleted employee. If the login's active
/// company was the deleted employee's, it moves to one of its remaining
/// memberships (or none). Run after the membership for `company_id` is removed.
pub async fn unlink_staff_from_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users SET
            employee_id = NULL,
            company_id = CASE WHEN company_id = $2 THEN (
                SELECT uc.company_id FROM user_companies uc
                WHERE uc.user_id = users.id
                ORDER BY uc.company_id
                LIMIT 1
            ) ELSE company_id END,
            updated_at = NOW()
        WHERE employee_id = $1
            AND deleted_at IS NULL
            AND NOT (roles <@ ARRAY['employee']::VARCHAR(50)[])"#,
        employee_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Link an existing (non-employee) account to an employee record.
pub async fn link_to_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE users SET employee_id = $1, company_id = $2 WHERE id = $3",
        employee_id,
        company_id,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Create the auto-provisioned `employee`-role account for a new employee.
pub async fn insert_employee_user(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    email: &str,
    password_hash: &str,
    full_name: &str,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id, employee_id, must_change_password)
        VALUES ($1, $2, $3, $4, ARRAY['employee']::VARCHAR(50)[], $5, $6, TRUE)"#,
        id,
        email,
        password_hash,
        full_name,
        company_id,
        employee_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn update_last_login(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<()> {
    sqlx::query!("UPDATE users SET last_login = NOW() WHERE id = $1", id)
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn update_password(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    password_hash: &str,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users
           SET password_hash = $1,
               must_change_password = FALSE,
               failed_login_attempts = 0,
               login_locked_until = NULL,
               step_up_failed_attempts = 0,
               step_up_locked_until = NULL,
               updated_at = NOW()
           WHERE id = $2"#,
        password_hash,
        id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Set the password hash and clear `must_change_password`; used by the
/// password-reset flow so a verified reset clears any forced password rotation.
pub async fn set_password(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    password_hash: &str,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users
           SET password_hash = $2,
               must_change_password = FALSE,
               failed_login_attempts = 0,
               login_locked_until = NULL,
               step_up_failed_attempts = 0,
               step_up_locked_until = NULL,
               updated_at = NOW()
           WHERE id = $1"#,
        id,
        password_hash,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Tombstone a user so imports cannot recreate their account, and revoke their
/// active access in the same transaction at the service layer.
pub async fn soft_delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    deleted_by: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        "UPDATE users SET is_active = FALSE, deleted_at = NOW(), deleted_by = $2, updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL",
        id,
        deleted_by,
    )
        .execute(executor)
        .await?
        .rows_affected();
    Ok(rows)
}

/// Permanently remove a user only as part of employee lifecycle cleanup.
/// Super-admin user deletion uses `soft_delete` instead.
pub async fn delete(executor: impl Executor<'_, Database = Postgres>, id: Uuid) -> AppResult<u64> {
    let rows = sqlx::query!("DELETE FROM users WHERE id = $1", id)
        .execute(executor)
        .await?
        .rows_affected();
    Ok(rows)
}

/// Remove the self-service account belonging to an employee.
///
/// The `roles <@ ARRAY['employee']` predicate is a hard backstop: this is a
/// *hard* delete driven by employee lifecycle, and a privileged account must
/// never be destroyed through it no matter how `employee_id` came to point at
/// that row. `employee_service` also refuses to create such a link in the first
/// place; this is the second lock on the same door.
/// Retire the portal login belonging to a deleted employee.
///
/// A soft delete, not a `DELETE`. Seventeen foreign keys reference `users` with
/// no ON DELETE policy — `attendance_records.created_by`,
/// `payroll_runs.approved_by`, `leave_requests.reviewed_by`,
/// `teams.created_by`, and so on — so the hard delete this used to be raised
/// 23503 for any user who had ever done anything in the product. Deleting an
/// employee therefore failed outright for every non-trivial account.
///
/// Soft-deleting also matches how the rest of the system already behaves:
/// `admin::delete_user` uses `soft_delete`, and `create_user_for_employee`
/// explicitly refuses to resurrect an account with `is_deleted` set, so
/// tombstones are an expected state rather than a new one.
///
/// The `roles <@ ARRAY['employee']` guard is kept: an account that also holds an
/// administrative role is not merely this employee's login and must survive.
pub async fn soft_delete_by_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    deleted_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users SET
            is_active = FALSE, deleted_at = NOW(), deleted_by = $2, updated_at = NOW()
        WHERE employee_id = $1
            AND deleted_at IS NULL
            AND roles <@ ARRAY['employee']::VARCHAR(50)[]"#,
        employee_id,
        deleted_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Lock non-deleted user rows before mutating roles or group memberships.
pub async fn lock_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    user_ids: &[Uuid],
) -> AppResult<Vec<UserRow>> {
    let rows = sqlx::query_as!(
        UserRow,
        r#"SELECT id, email, full_name, roles, company_id, employee_id, is_active, created_at
        FROM users
        WHERE id = ANY($1::uuid[]) AND deleted_at IS NULL
        ORDER BY id
        FOR UPDATE"#,
        user_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// The employee a user account is linked to, if any.
///
/// Deliberately read from the database rather than taken from `Claims`. The JWT
/// stamps `employee_id` at token issue, so a token minted before the user was
/// linked carries `None` — and a maker-checker guard keyed on that would let the
/// approver approve their own claim simply by not logging in again.
pub async fn employee_id_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let employee_id = sqlx::query_scalar!(
        "SELECT employee_id FROM users WHERE id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL",
        user_id,
    )
    .fetch_optional(executor)
    .await?
    .flatten();
    Ok(employee_id)
}

/// Checks whether `user_id` owns `employee_id` inside `company_id` — either via
/// explicit `users.employee_id` or normalized email match on the active employee.
/// Using `EXISTS` rather than selecting a single `LIMIT 1` id guarantees duplicate
/// or decoy employee rows can never shadow an identity check.
pub async fn is_employee_owned_by_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let owned = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1
            FROM users u
            JOIN employees e
              ON e.id = $2
             AND e.company_id = $3
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
            WHERE u.id = $1
              AND u.is_active = TRUE
              AND u.deleted_at IS NULL
              AND u.archived_at IS NULL
              AND (
                  u.employee_id = $2
                  OR (
                      e.email IS NOT NULL
                      AND btrim(e.email) <> ''
                      AND lower(btrim(e.email)) = lower(btrim(u.email))
                  )
              )
        ) AS "owned!""#,
        user_id,
        employee_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(owned)
}

/// Resolves the active employee record in `company_id` corresponding to
/// `user_id` — preferring an explicit `users.employee_id` inside `company_id`,
/// and falling back to an active employee matching the user's normalized email
/// so admin-provisioned users cannot approve their own HR requests.
pub async fn employee_id_for_user_in_company(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let employee_id = sqlx::query_scalar!(
        r#"SELECT e.id
        FROM users u
        JOIN employees e ON (
            (u.employee_id IS NOT NULL AND e.id = u.employee_id AND e.company_id = $2)
            OR (e.company_id = $2 AND e.email IS NOT NULL AND lower(btrim(e.email)) = lower(btrim(u.email)))
        )
        WHERE u.id = $1
          AND u.is_active = TRUE
          AND u.deleted_at IS NULL
          AND u.archived_at IS NULL
          AND e.deleted_at IS NULL
          AND e.archived_at IS NULL
        ORDER BY (u.employee_id IS NOT NULL AND e.id = u.employee_id) DESC
        LIMIT 1"#,
        user_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(employee_id)
}

/// The id of the active user account linked to an employee, if any (used to
/// target in-app notifications).
pub async fn active_id_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let user_id = sqlx::query_scalar!(
        "SELECT id FROM users WHERE employee_id = $1 AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL",
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(user_id)
}

/// True when the account is archived. Missing rows are not archived.
pub async fn is_archived(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<bool> {
    let archived = sqlx::query_scalar!(
        r#"SELECT (archived_at IS NOT NULL) AS "archived!"
           FROM users WHERE id = $1 AND deleted_at IS NULL"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(archived.unwrap_or(false))
}

/// Archive every login linked to an employee and return those user ids.
pub async fn archive_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<Vec<Uuid>> {
    let rows = sqlx::query!(
        r#"UPDATE users
           SET archived_at = COALESCE(archived_at, NOW()),
               is_active = FALSE,
               updated_at = NOW()
           WHERE employee_id = $1 AND deleted_at IS NULL
           RETURNING id"#,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Clear `archived_at` on logins linked to an employee. Does not reactivate them.
pub async fn unarchive_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<Vec<Uuid>> {
    let rows = sqlx::query!(
        r#"UPDATE users
           SET archived_at = NULL,
               updated_at = NOW()
           WHERE employee_id = $1 AND deleted_at IS NULL AND archived_at IS NOT NULL
           RETURNING id"#,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Emails of active users subject to mandatory 2FA (by role or active group permission)
/// who do not currently have TOTP enabled, sorted alphabetically.
pub async fn list_two_factor_non_compliant_emails(
    executor: impl Executor<'_, Database = Postgres>,
    required_roles: &[String],
    required_perms: &[String],
) -> AppResult<Vec<String>> {
    let emails = sqlx::query!(
        r#"SELECT u.email FROM users u
           WHERE (
                 u.roles && $1::varchar(50)[]
                 OR EXISTS (
                     SELECT 1
                     FROM user_group_members ugm
                     JOIN user_groups ug ON ug.id = ugm.group_id AND ug.is_active = TRUE
                     JOIN user_group_permissions ugp ON ugp.group_id = ug.id
                     WHERE ugm.user_id = u.id
                       AND ugp.permission = ANY($2::varchar(80)[])
                 )
             )
             AND u.is_active AND u.deleted_at IS NULL AND u.archived_at IS NULL
             AND NOT EXISTS (
                 SELECT 1 FROM user_totp t WHERE t.user_id = u.id AND t.enabled
             )
           ORDER BY u.email"#,
        required_roles,
        required_perms,
    )
    .fetch_all(executor)
    .await?
    .into_iter()
    .map(|r| r.email)
    .collect();
    Ok(emails)
}

#[derive(Debug, Clone, Copy)]
pub enum AttemptReservation {
    Locked,
    Reserved { attempts: i32 },
}

/// Atomically locks the user row, checks `login_locked_until`, and reserves an
/// attempt BEFORE running slow `bcrypt::verify` so concurrent requests cannot
/// race past `max_attempts`.
pub async fn reserve_password_login_attempt(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    max_attempts: i32,
    lock_minutes: i64,
) -> AppResult<AttemptReservation> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query!(
        r#"SELECT failed_login_attempts, login_locked_until,
                  (login_locked_until IS NOT NULL AND login_locked_until > NOW()) AS "is_locked!"
           FROM users WHERE id = $1 FOR UPDATE"#,
        user_id,
    )
    .fetch_one(&mut *tx)
    .await?;

    if row.is_locked {
        return Ok(AttemptReservation::Locked);
    }

    let next_attempts = if row.login_locked_until.is_some() {
        1
    } else {
        row.failed_login_attempts.saturating_add(1)
    };
    let should_lock = next_attempts >= max_attempts;

    sqlx::query!(
        r#"UPDATE users
           SET failed_login_attempts = $2,
               login_locked_until = CASE
                   WHEN $3 THEN NOW() + ($4 * INTERVAL '1 minute')
                   ELSE NULL
               END,
               updated_at = NOW()
           WHERE id = $1"#,
        user_id,
        next_attempts,
        should_lock,
        lock_minutes as f64,
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(AttemptReservation::Reserved {
        attempts: next_attempts,
    })
}

/// Atomically locks the user row, checks `step_up_locked_until`, and reserves
/// a step-up password attempt BEFORE `bcrypt::verify`. Unlike login attempts,
/// step-up failures accumulate across 15-minute lockouts (decaying only after
/// 24 hours without failure or on verified success) so `REVOKE_ALL_STEP_UP_ATTEMPTS`
/// cannot be bypassed across lockout windows.
pub async fn reserve_step_up_password_attempt(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    max_attempts: i32,
    lock_minutes: i64,
) -> AppResult<(User, AttemptReservation)> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query!(
        r#"SELECT id, email, password_hash, full_name, roles, company_id,
                  employee_id, is_active, must_change_password, last_login, created_at, updated_at,
                  failed_login_attempts, login_locked_until,
                  step_up_failed_attempts, step_up_locked_until,
                  (step_up_locked_until IS NOT NULL AND step_up_locked_until > NOW()) AS "is_locked!",
                  (updated_at <= NOW() - INTERVAL '24 hours') AS "stale_window!"
           FROM users WHERE id = $1 FOR UPDATE"#,
        user_id,
    )
    .fetch_optional(&mut *tx)
    .await?;

    let Some(r) = row else {
        return Err(crate::core::error::AppError::Unauthorized(
            "User not found".into(),
        ));
    };

    let user = User {
        id: r.id,
        email: r.email,
        password_hash: r.password_hash,
        full_name: r.full_name,
        roles: r.roles,
        company_id: r.company_id,
        employee_id: r.employee_id,
        is_active: Some(r.is_active),
        must_change_password: r.must_change_password,
        last_login: r.last_login,
        created_at: r.created_at,
        updated_at: r.updated_at,
        failed_login_attempts: r.failed_login_attempts,
        login_locked_until: r.login_locked_until,
        step_up_failed_attempts: r.step_up_failed_attempts,
        step_up_locked_until: r.step_up_locked_until,
    };

    if r.is_locked {
        return Ok((user, AttemptReservation::Locked));
    }

    let next_attempts = if r.stale_window {
        1
    } else {
        r.step_up_failed_attempts.saturating_add(1)
    };
    let should_lock = next_attempts >= max_attempts;

    sqlx::query!(
        r#"UPDATE users
           SET step_up_failed_attempts = $2,
               step_up_locked_until = CASE
                   WHEN $3 THEN NOW() + ($4 * INTERVAL '1 minute')
                   ELSE NULL
               END,
               updated_at = NOW()
           WHERE id = $1"#,
        user_id,
        next_attempts,
        should_lock,
        lock_minutes as f64,
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((
        user,
        AttemptReservation::Reserved {
            attempts: next_attempts,
        },
    ))
}

/// Increment consecutive password-login failures and lock the account for
/// `lock_minutes` once `max_attempts` is reached. Expired lock windows reset to 1.
pub async fn record_failed_password_login(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    max_attempts: i32,
    lock_minutes: i64,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users
           SET failed_login_attempts = CASE
                   WHEN login_locked_until IS NOT NULL AND login_locked_until <= NOW() THEN 1
                   ELSE failed_login_attempts + 1
               END,
               login_locked_until = CASE
                   WHEN login_locked_until IS NOT NULL AND login_locked_until <= NOW() THEN
                       CASE WHEN 1 >= $2 THEN NOW() + ($3 * INTERVAL '1 minute') ELSE NULL END
                   WHEN failed_login_attempts + 1 >= $2 THEN NOW() + ($3 * INTERVAL '1 minute')
                   ELSE login_locked_until
               END,
               updated_at = NOW()
           WHERE id = $1"#,
        user_id,
        max_attempts,
        lock_minutes as f64,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Clear password-login failure counters after a verified password login.
pub async fn clear_failed_password_logins(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users
           SET failed_login_attempts = 0,
               login_locked_until = NULL,
               updated_at = NOW()
           WHERE id = $1
             AND (failed_login_attempts <> 0 OR login_locked_until IS NOT NULL)"#,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Increment consecutive step-up password failures and lock step-up confirmations
/// for `lock_minutes` once `max_attempts` is reached. Expired lock windows reset to 1.
pub async fn record_failed_step_up_password(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    max_attempts: i32,
    lock_minutes: i64,
) -> AppResult<i32> {
    let attempts = sqlx::query_scalar!(
        r#"UPDATE users
           SET step_up_failed_attempts = CASE
                   WHEN step_up_locked_until IS NOT NULL AND step_up_locked_until <= NOW() THEN 1
                   ELSE step_up_failed_attempts + 1
               END,
               step_up_locked_until = CASE
                   WHEN step_up_locked_until IS NOT NULL AND step_up_locked_until <= NOW() THEN
                       CASE WHEN 1 >= $2 THEN NOW() + ($3 * INTERVAL '1 minute') ELSE NULL END
                   WHEN step_up_failed_attempts + 1 >= $2 THEN NOW() + ($3 * INTERVAL '1 minute')
                   ELSE step_up_locked_until
               END,
               updated_at = NOW()
           WHERE id = $1
           RETURNING step_up_failed_attempts"#,
        user_id,
        max_attempts,
        lock_minutes as f64,
    )
    .fetch_one(executor)
    .await?;
    Ok(attempts)
}

/// Clear step-up password failure counters after a verified confirmation.
pub async fn clear_failed_step_up_passwords(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users
           SET step_up_failed_attempts = 0,
               step_up_locked_until = NULL,
               updated_at = NOW()
           WHERE id = $1
             AND (step_up_failed_attempts <> 0 OR step_up_locked_until IS NOT NULL)"#,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Batch lookup of normalized email addresses across all users (case/whitespace insensitive).
pub async fn find_existing_normalized_emails(
    executor: impl Executor<'_, Database = Postgres>,
    normalized_emails: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    if normalized_emails.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let rows = sqlx::query_scalar!(
        r#"SELECT lower(btrim(email)) AS "email!"
           FROM users
           WHERE lower(btrim(email)) = ANY($1)"#,
        normalized_emails,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Set of user IDs holding any privileged platform role (`admin` or `super_admin`).
pub async fn privileged_user_ids(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<std::collections::HashSet<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id FROM users WHERE roles && ARRAY['admin', 'super_admin']::varchar[]"#
    )
    .fetch_all(executor)
    .await?;
    Ok(ids.into_iter().collect())
}

pub async fn get_two_factor_grace_until(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<Option<OffsetDateTime>> {
    let grace = sqlx::query_scalar!(
        r#"SELECT two_factor_grace_until FROM users WHERE id = $1"#,
        user_id,
    )
    .fetch_optional(executor)
    .await?
    .flatten();
    Ok(grace)
}

pub async fn set_two_factor_grace_until(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    until: Option<OffsetDateTime>,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE users SET two_factor_grace_until = $2, updated_at = NOW() WHERE id = $1"#,
        user_id,
        until,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_employee_users_batch(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
    emails: &[String],
    password_hashes: &[String],
    full_names: &[String],
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id, employee_id, must_change_password)
           SELECT t.id, t.email, t.password_hash, t.full_name, ARRAY['employee']::VARCHAR(50)[], $5, t.employee_id, TRUE
           FROM UNNEST($1::uuid[], $2::text[], $3::text[], $4::text[], $6::uuid[])
               AS t(id, email, password_hash, full_name, employee_id)"#,
        ids,
        emails,
        password_hashes,
        full_names,
        company_id,
        employee_ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}
