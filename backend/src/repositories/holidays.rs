//! Data access for the `holidays` table.

use std::collections::HashMap;

use serde::Deserialize;
use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::calendar::{Holiday, HolidayException};

#[derive(Debug, Deserialize)]
struct HolidayExceptionSpec {
    occurrence_year: i32,
    override_date: Option<Date>,
    override_name: Option<String>,
    override_holiday_type: Option<String>,
    override_description: Option<String>,
}

pub async fn list_for_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<Holiday>> {
    if !(1900..=2100).contains(&year) {
        return Err(crate::core::error::AppError::BadRequest(
            "Year must be between 1900 and 2100".into(),
        ));
    }
    let start = crate::core::datetime::ymd(year, 1, 1)
        .ok_or_else(|| crate::core::error::AppError::BadRequest("Invalid year".into()))?;
    let end = crate::core::datetime::ymd(year, 12, 31)
        .ok_or_else(|| crate::core::error::AppError::BadRequest("Invalid year".into()))?;
    list_in_span(executor, company_id, start, end).await
}

/// Every holiday in a closed date range, in one round trip.
///
/// `list_for_year` wraps the column in `EXTRACT(YEAR FROM date)`, so it cannot
/// use an index and a multi-year span cost one seq scan per year. Comparing the
/// raw `date` against explicit bounds keeps it sargable — the same shape the
/// attendance reads layer follows — and makes the working-day count two queries
/// regardless of how wide the range is.
pub async fn list_for_range(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
) -> AppResult<Vec<Holiday>> {
    list_in_span(executor, company_id, start, end).await
}

/// Every holiday touching `[start, end]`, with recurring holidays expanded
/// into their virtual occurrences inside the span (plan item 13).
///
/// The auto-absent cron has always honoured `is_recurring`; these reads did
/// not — so leave validation charged an employee a day the cron agreed they
/// were never expected to work, and the calendar screen disagreed with both.
/// A recurring row is returned once per matching month/day in the span, each
/// carrying the row's own `id` (consumers key on name+date, never id) and its
/// date rewritten to the occurrence. A Feb-29 recurrence is skipped in years
/// without one rather than shifted: granting a different day silently would
/// be worse than granting none. Occurrences begin at the original date — a
/// 2024 holiday does not appear in 2023.
async fn list_in_span(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
) -> AppResult<Vec<Holiday>> {
    let rows = sqlx::query!(
        r#"SELECT h.id, h.company_id, h.name, h.date, h.holiday_type, h.description,
                  h.is_recurring, h.state, h.created_at, h.updated_at, h.created_by, h.updated_by,
                  COALESCE(
                      (SELECT jsonb_agg(jsonb_build_object(
                          'occurrence_year', he.occurrence_year,
                          'override_date', he.override_date,
                          'override_name', he.override_name,
                          'override_holiday_type', he.override_holiday_type,
                          'override_description', he.override_description
                      ))
                      FROM holiday_exceptions he
                      WHERE he.holiday_id = h.id
                        AND he.occurrence_year BETWEEN (EXTRACT(YEAR FROM $2::date)::int - 1)
                                                   AND (EXTRACT(YEAR FROM $3::date)::int + 1)),
                      '[]'::jsonb
                  ) AS "exceptions!"
        FROM holidays h
        WHERE h.company_id = $1
          AND (
              (h.is_recurring = FALSE AND h.date >= $2 AND h.date <= $3)
              OR (h.is_recurring = TRUE AND h.date <= $3)
              OR EXISTS (
                  SELECT 1 FROM holiday_exceptions he
                  WHERE he.holiday_id = h.id
                    AND he.override_date BETWEEN $2 AND $3
              )
          )
        ORDER BY h.date"#,
        company_id,
        start,
        end,
    )
    .fetch_all(executor)
    .await?;

    let mut out = Vec::new();
    for row in rows {
        let specs: Vec<HolidayExceptionSpec> =
            serde_json::from_value(row.exceptions).unwrap_or_default();
        let exc_map: HashMap<i32, HolidayExceptionSpec> =
            specs.into_iter().map(|s| (s.occurrence_year, s)).collect();
        let holiday = Holiday {
            id: row.id,
            company_id: row.company_id,
            name: row.name,
            date: row.date,
            holiday_type: row.holiday_type,
            description: row.description,
            is_recurring: row.is_recurring,
            state: row.state,
            created_at: row.created_at,
            updated_at: row.updated_at,
            created_by: row.created_by,
            updated_by: row.updated_by,
        };

        if !holiday.is_recurring {
            if let Some(exc) = exc_map.get(&holiday.date.year()) {
                if let Some(d) = exc.override_date
                    && d >= start
                    && d <= end
                {
                    out.push(Holiday {
                        date: d,
                        name: exc
                            .override_name
                            .clone()
                            .unwrap_or_else(|| holiday.name.clone()),
                        holiday_type: exc
                            .override_holiday_type
                            .clone()
                            .unwrap_or_else(|| holiday.holiday_type.clone()),
                        description: exc
                            .override_description
                            .clone()
                            .or_else(|| holiday.description.clone()),
                        ..holiday
                    });
                }
            } else if holiday.date >= start && holiday.date <= end {
                out.push(holiday);
            }
            continue;
        }

        let first_year = holiday.date.year();
        let last_year = end.year() + 1;
        let mut year = first_year.max(start.year() - 1);
        while year <= last_year {
            if let Some(exc) = exc_map.get(&year) {
                if let Some(d) = exc.override_date
                    && d >= start
                    && d <= end
                {
                    out.push(Holiday {
                        date: d,
                        name: exc
                            .override_name
                            .clone()
                            .unwrap_or_else(|| holiday.name.clone()),
                        holiday_type: exc
                            .override_holiday_type
                            .clone()
                            .unwrap_or_else(|| holiday.holiday_type.clone()),
                        description: exc
                            .override_description
                            .clone()
                            .or_else(|| holiday.description.clone()),
                        ..holiday.clone()
                    });
                }
            } else if let Some(occurrence) = crate::core::datetime::ymd(
                year,
                crate::core::datetime::month_num(holiday.date),
                u32::from(holiday.date.day()),
            ) && occurrence >= start
                && occurrence <= end
                && occurrence >= holiday.date
            {
                out.push(Holiday {
                    date: occurrence,
                    ..holiday.clone()
                });
            }
            year += 1;
        }
    }

    out.sort_by_key(|h| h.date);
    Ok(out)
}

pub async fn get_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Holiday>> {
    let holiday = sqlx::query_as!(
        Holiday,
        "SELECT * FROM holidays WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(holiday)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    name: &str,
    date: Date,
    holiday_type: &str,
    description: Option<&str>,
    is_recurring: bool,
    state: Option<&str>,
    created_by: Uuid,
) -> AppResult<Holiday> {
    let holiday = sqlx::query_as!(
        Holiday,
        r#"INSERT INTO holidays (company_id, name, date, holiday_type, description, is_recurring, state, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING *"#,
        company_id,
        name,
        date,
        holiday_type,
        description,
        is_recurring,
        state,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(holiday)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    name: Option<&str>,
    date: Option<Date>,
    holiday_type: Option<&str>,
    description: Option<&str>,
    is_recurring: Option<bool>,
    state: Option<&str>,
    updated_by: Uuid,
) -> AppResult<Option<Holiday>> {
    let holiday = sqlx::query_as!(
        Holiday,
        r#"UPDATE holidays SET
            name = COALESCE($3, name),
            date = COALESCE($4, date),
            holiday_type = COALESCE($5, holiday_type),
            description = COALESCE($6, description),
            is_recurring = COALESCE($7, is_recurring),
            state = COALESCE($8, state),
            updated_by = $9,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2
        RETURNING *"#,
        id,
        company_id,
        name,
        date,
        holiday_type,
        description,
        is_recurring,
        state,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(holiday)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        "DELETE FROM holidays WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

/// Count holidays matching a (date, name) for a company — used to dedupe ICS imports.
pub async fn count_matching(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    date: Date,
    name: &str,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM holidays WHERE company_id = $1 AND date = $2 AND name = $3"#,
        company_id,
        date,
        name,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Find which `(date, name)` pairs from an import batch already exist for `company_id`.
pub async fn find_existing_pairs(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    pairs: &[(Date, String)],
) -> AppResult<std::collections::HashSet<(Date, String)>> {
    if pairs.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let dates: Vec<Date> = pairs.iter().map(|(d, _)| *d).collect();
    let names: Vec<String> = pairs.iter().map(|(_, n)| n.clone()).collect();
    let rows = sqlx::query!(
        r#"SELECT h.date AS "date!", h.name AS "name!"
        FROM holidays h
        JOIN UNNEST($2::date[], $3::varchar[]) AS v(d, n)
          ON h.date = v.d AND h.name = v.n
        WHERE h.company_id = $1"#,
        company_id,
        &dates,
        &names,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.date, r.name)).collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_exception(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    holiday_id: Uuid,
    occurrence_year: i32,
    override_date: Option<Date>,
    override_name: Option<&str>,
    override_holiday_type: Option<&str>,
    override_description: Option<&str>,
    created_by: Uuid,
) -> AppResult<HolidayException> {
    let row = sqlx::query_as!(
        HolidayException,
        r#"INSERT INTO holiday_exceptions (
               company_id, holiday_id, occurrence_year, override_date,
               override_name, override_holiday_type, override_description, created_by
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           ON CONFLICT (holiday_id, occurrence_year) DO UPDATE SET
               override_date = EXCLUDED.override_date,
               override_name = COALESCE(EXCLUDED.override_name, holiday_exceptions.override_name),
               override_holiday_type = COALESCE(EXCLUDED.override_holiday_type, holiday_exceptions.override_holiday_type),
               override_description = COALESCE(EXCLUDED.override_description, holiday_exceptions.override_description)
           RETURNING *"#,
        company_id,
        holiday_id,
        occurrence_year,
        override_date,
        override_name,
        override_holiday_type,
        override_description,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}
