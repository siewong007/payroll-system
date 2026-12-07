//! Data access for the `leave_balances` table (per-employee/type/year day counters).

use rust_decimal::Decimal;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

/// Add `days` to the pending bucket. Returns rows affected (0 = no balance row
/// for that employee/type/year, which callers treat as "not initialized").
pub async fn add_pending(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        r#"UPDATE leave_balances
        SET pending_days = pending_days + $3, updated_at = NOW()
        WHERE employee_id = $1 AND leave_type_id = $2 AND year = $4"#,
        employee_id,
        leave_type_id,
        days,
        year,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

/// Remove `days` from the pending bucket (floored at zero).
/// `add_pending`, but only while the request still fits the employee's
/// entitlement. Returns 0 rows when the balance row is missing OR when the
/// request would push `taken + pending` past `entitled + carried_forward`.
///
/// The bound lives in the UPDATE predicate rather than a prior read so two
/// concurrent submissions cannot both pass a check and jointly overdraw. Only
/// meaningful for paid leave types — unpaid leave is not drawn from an
/// entitlement, so callers use plain `add_pending` for those.
pub async fn add_pending_within_entitlement(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
    as_of_date: time::Date,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        r#"UPDATE leave_balances
        SET pending_days = pending_days + $3, updated_at = NOW()
        WHERE employee_id = $1 AND leave_type_id = $2 AND year = $4
          AND taken_days + pending_days + $3 <= entitled_days + CASE
              WHEN carry_forward_expires_at IS NULL OR carry_forward_expires_at >= $5::date
                  THEN carried_forward
              ELSE LEAST(
                  carried_forward,
                  COALESCE((
                      SELECT SUM(
                          LEAST(
                              COALESCE((lr.year_allocations->>leave_balances.year::text)::numeric, lr.days),
                              GREATEST(
                                  0::numeric,
                                  (leave_balances.carry_forward_expires_at - GREATEST(lr.start_date, make_date(leave_balances.year, 1, 1)) + 1)::numeric
                              )
                          )
                      )
                      FROM leave_requests lr
                      WHERE lr.employee_id = leave_balances.employee_id
                        AND lr.leave_type_id = leave_balances.leave_type_id
                        AND lr.status IN ('approved', 'pending')
                        AND lr.start_date <= leave_balances.carry_forward_expires_at
                        AND lr.end_date >= make_date(leave_balances.year, 1, 1)
                  ), 0::numeric)
              )
          END"#,
        employee_id,
        leave_type_id,
        days,
        year,
        as_of_date,
    )
    .execute(executor)
    .await?;
    Ok(rows.rows_affected())
}

pub async fn subtract_pending(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE leave_balances
        SET pending_days = GREATEST(pending_days - $3, 0), updated_at = NOW()
        WHERE employee_id = $1 AND leave_type_id = $2 AND year = $4"#,
        employee_id,
        leave_type_id,
        days,
        year,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Remove `days` from the taken bucket (floored at zero), used when cancelling
/// an already-approved leave.
pub async fn subtract_taken(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
) -> AppResult<()> {
    // NOTE: continuation indentation matches the byte-exact SQL in the offline
    // `.sqlx` cache (this UPDATE was originally nested inside an `else if`).
    sqlx::query!(
        r#"UPDATE leave_balances
            SET taken_days = GREATEST(taken_days - $3, 0), updated_at = NOW()
            WHERE employee_id = $1 AND leave_type_id = $2 AND year = $4"#,
        employee_id,
        leave_type_id,
        days,
        year,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Move `days` from pending to taken (on approval).
pub async fn move_pending_to_taken(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    days: Decimal,
    year: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE leave_balances SET
            taken_days = taken_days + $3,
            pending_days = GREATEST(pending_days - $3, 0),
            updated_at = NOW()
        WHERE employee_id = $1 AND leave_type_id = $2 AND year = $4"#,
        employee_id,
        leave_type_id,
        days,
        year,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Undo one day of "Replacement Leave" entitlement for an employee/year (used
/// when cancelling an approved public-holiday OT), refusing if that day has
/// already been consumed or reserved by a leave request.
pub async fn try_subtract_entitled_replacement(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    year: i32,
    company_id: Uuid,
) -> AppResult<bool> {
    let rows = sqlx::query!(
        r#"UPDATE leave_balances lb
           SET entitled_days = lb.entitled_days - 1, updated_at = NOW()
           FROM leave_types lt
           WHERE lb.leave_type_id = lt.id
             AND lb.employee_id = $1
             AND lb.year = $2
             AND lt.company_id = $3
             AND lt.name = 'Replacement Leave'
             AND lb.entitled_days >= 1
             AND (lb.entitled_days - 1 + lb.carried_forward) >= (lb.taken_days + lb.pending_days)"#,
        employee_id,
        year,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows == 1)
}

/// Grant one day of replacement-leave entitlement, inserting the balance row if
/// it does not yet exist for the employee/type/year.
//
// NOTE: indentation matches the byte-exact SQL in the offline `.sqlx` cache.
pub async fn upsert_entitled_replacement(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days)
            VALUES ($1, $2, $3, 1)
            ON CONFLICT (employee_id, leave_type_id, year)
            DO UPDATE SET entitled_days = leave_balances.entitled_days + 1, updated_at = NOW()"#,
        employee_id,
        leave_type_id,
        year,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn upsert_entitled(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
    entitled_days: Decimal,
) -> AppResult<Option<crate::models::portal::LeaveBalance>> {
    let balance = sqlx::query_as!(
        crate::models::portal::LeaveBalance,
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (employee_id, leave_type_id, year) DO NOTHING
            RETURNING *"#,
        employee_id,
        leave_type_id,
        year,
        entitled_days,
    )
    .fetch_optional(executor)
    .await?;
    Ok(balance)
}

pub async fn lock_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
) -> AppResult<Option<(Decimal, Decimal, Decimal, Decimal)>> {
    let balance = sqlx::query!(
        r#"SELECT entitled_days, taken_days, pending_days, carried_forward
                    FROM leave_balances
                    WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3
                    FOR UPDATE"#,
        employee_id,
        leave_type_id,
        year,
    )
    .fetch_optional(executor)
    .await?;
    Ok(balance.map(|b| {
        (
            b.entitled_days,
            b.taken_days,
            b.pending_days,
            b.carried_forward,
        )
    }))
}

pub async fn get_balance_for_year(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
    as_of_date: time::Date,
) -> AppResult<Option<(Decimal, Decimal, Decimal, Decimal)>> {
    let balance = sqlx::query!(
        r#"SELECT entitled_days,
                  taken_days,
                  pending_days,
                  CASE
                      WHEN carry_forward_expires_at IS NULL OR carry_forward_expires_at >= $4::date
                          THEN carried_forward
                      ELSE LEAST(
                          carried_forward,
                          COALESCE((
                              SELECT SUM(
                                  LEAST(
                                      COALESCE((lr.year_allocations->>leave_balances.year::text)::numeric, lr.days),
                                      GREATEST(
                                          0::numeric,
                                          (leave_balances.carry_forward_expires_at - GREATEST(lr.start_date, make_date(leave_balances.year, 1, 1)) + 1)::numeric
                                      )
                                  )
                              )
                              FROM leave_requests lr
                              WHERE lr.employee_id = leave_balances.employee_id
                                AND lr.leave_type_id = leave_balances.leave_type_id
                                AND lr.status IN ('approved', 'pending')
                                AND lr.start_date <= leave_balances.carry_forward_expires_at
                                AND lr.end_date >= make_date(leave_balances.year, 1, 1)
                          ), 0::numeric)
                      )
                  END AS "effective_carried!"
           FROM leave_balances
           WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3"#,
        employee_id,
        leave_type_id,
        year,
        as_of_date,
    )
    .fetch_optional(executor)
    .await?;
    Ok(balance.map(|b| {
        (
            b.entitled_days,
            b.taken_days,
            b.pending_days,
            b.effective_carried,
        )
    }))
}

pub async fn upsert_entitled_batch(
    executor: impl Executor<'_, Database = Postgres>,
    employee_ids: &[Uuid],
    leave_type_ids: &[Uuid],
    years: &[i32],
    entitled_days: &[Decimal],
) -> AppResult<Vec<crate::models::portal::LeaveBalance>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let balances = sqlx::query_as!(
        crate::models::portal::LeaveBalance,
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days)
            SELECT employee_id, leave_type_id, year, entitled_days
            FROM UNNEST($1::uuid[], $2::uuid[], $3::int4[], $4::numeric[])
                AS t(employee_id, leave_type_id, year, entitled_days)
            ON CONFLICT (employee_id, leave_type_id, year) DO NOTHING
            RETURNING *"#,
        employee_ids,
        leave_type_ids,
        years,
        entitled_days,
    )
    .fetch_all(executor)
    .await?;
    Ok(balances)
}

pub async fn list_for_company_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<(Uuid, Uuid, Decimal, Decimal, Decimal, Decimal)>> {
    let rows = sqlx::query!(
        r#"SELECT lb.employee_id, lb.leave_type_id,
                  lb.entitled_days, lb.taken_days, lb.pending_days,
                  CASE
                      WHEN lb.carry_forward_expires_at IS NULL OR lb.carry_forward_expires_at >= make_date($2, 12, 31)
                          THEN lb.carried_forward
                      ELSE LEAST(
                          lb.carried_forward,
                          COALESCE((
                              SELECT SUM(
                                  LEAST(
                                      COALESCE((lr.year_allocations->>lb.year::text)::numeric, lr.days),
                                      GREATEST(
                                          0::numeric,
                                          (lb.carry_forward_expires_at - GREATEST(lr.start_date, make_date(lb.year, 1, 1)) + 1)::numeric
                                      )
                                  )
                              )
                              FROM leave_requests lr
                              WHERE lr.employee_id = lb.employee_id
                                AND lr.leave_type_id = lb.leave_type_id
                                AND lr.status IN ('approved', 'pending')
                                AND lr.start_date <= lb.carry_forward_expires_at
                                AND lr.end_date >= make_date(lb.year, 1, 1)
                          ), 0::numeric)
                      )
                  END AS "carried_forward!"
           FROM leave_balances lb
           JOIN employees e ON e.id = lb.employee_id
           WHERE e.company_id = $1
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND lb.year = $2"#,
        company_id,
        year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.employee_id,
                r.leave_type_id,
                r.entitled_days,
                r.taken_days,
                r.pending_days,
                r.carried_forward,
            )
        })
        .collect())
}

pub async fn upsert_carried_forward_batch(
    executor: impl Executor<'_, Database = Postgres>,
    employee_ids: &[Uuid],
    leave_type_ids: &[Uuid],
    years: &[i32],
    entitled_days: &[Decimal],
    carried_forward: &[Decimal],
    carry_forward_expires_at: &[Option<time::Date>],
) -> AppResult<u64> {
    if employee_ids.is_empty() {
        return Ok(0);
    }
    let res = sqlx::query!(
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days, carried_forward, carry_forward_expires_at)
            SELECT employee_id, leave_type_id, year, entitled_days, GREATEST(carried_forward, 0::numeric), carry_forward_expires_at
            FROM UNNEST($1::uuid[], $2::uuid[], $3::int4[], $4::numeric[], $5::numeric[], $6::date[])
                AS t(employee_id, leave_type_id, year, entitled_days, carried_forward, carry_forward_expires_at)
            ON CONFLICT (employee_id, leave_type_id, year)
            DO UPDATE SET carried_forward = GREATEST(EXCLUDED.carried_forward, 0::numeric),
                          carry_forward_expires_at = EXCLUDED.carry_forward_expires_at,
                          updated_at = NOW()"#,
        employee_ids,
        leave_type_ids,
        years,
        entitled_days,
        carried_forward,
        carry_forward_expires_at as &[Option<time::Date>],
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn upsert_carried_forward(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
    entitled_days: Decimal,
    carried_forward: Decimal,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days, carried_forward)
                VALUES ($1, $2, $3, $4, GREATEST($5, 0::numeric))
                ON CONFLICT (employee_id, leave_type_id, year)
                DO UPDATE SET carried_forward = GREATEST($5, 0::numeric), updated_at = NOW()"#,
        employee_id,
        leave_type_id,
        year,
        entitled_days,
        carried_forward,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Record/update an employee's opening leave balance snapshot during migration.
pub async fn upsert_opening_balance(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    leave_type_id: Uuid,
    year: i32,
    entitled_days: Decimal,
    taken_days: Decimal,
    carried_forward: Decimal,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days, taken_days, carried_forward)
           VALUES ($1, $2, $3, $4, $5, GREATEST($6, 0::numeric))
           ON CONFLICT (employee_id, leave_type_id, year)
           DO UPDATE SET
               entitled_days = EXCLUDED.entitled_days,
               taken_days = EXCLUDED.taken_days,
               carried_forward = GREATEST(EXCLUDED.carried_forward, 0::numeric),
               updated_at = NOW()"#,
        employee_id,
        leave_type_id,
        year,
        entitled_days,
        taken_days,
        carried_forward,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Consume remaining annual leave days on cessation when staging final-settlement
/// leave encashment, preventing double-encashment or post-staging leave booking.
pub async fn deduct_annual_leave_for_encashment(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    year: i32,
    encashed_days: rust_decimal::Decimal,
) -> AppResult<u64> {
    if encashed_days <= rust_decimal::Decimal::ZERO {
        return Ok(0);
    }
    let res = sqlx::query!(
        r#"UPDATE leave_balances lb
           SET taken_days = lb.taken_days + LEAST(
                   $4::numeric,
                   GREATEST(0::numeric, lb.entitled_days + lb.carried_forward - lb.taken_days - lb.pending_days)
               ),
               updated_at = NOW()
           WHERE lb.id = (
               SELECT lb2.id
               FROM leave_balances lb2
               JOIN leave_types lt2 ON lt2.id = lb2.leave_type_id
               WHERE lt2.company_id = $1
                 AND lb2.employee_id = $2
                 AND lb2.year = $3
                 AND lt2.name ILIKE 'Annual%'
               ORDER BY lt2.is_system DESC, lt2.created_at ASC
               LIMIT 1
           )
             AND (lb.entitled_days + lb.carried_forward - lb.taken_days - lb.pending_days) > 0"#,
        company_id,
        employee_id,
        year,
        encashed_days,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}
