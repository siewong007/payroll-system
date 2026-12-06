//! Data access for the `user_notification_preferences` table.

use std::collections::HashMap;

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::notification::{NotificationPreference, NotificationPreferenceUpdate};

pub const NOTIFICATION_CATEGORIES: &[&str] = &[
    "payroll",
    "approvals",
    "shifts",
    "attendance",
    "compliance",
    "system",
];

pub async fn list_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<NotificationPreference>> {
    let rows = sqlx::query_as!(
        NotificationPreference,
        r#"SELECT id, user_id, company_id, category, in_app_enabled, push_enabled, email_enabled, updated_at
           FROM user_notification_preferences
           WHERE user_id = $1 AND company_id = $2
           ORDER BY category ASC"#,
        user_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn upsert_many(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
    items: &[NotificationPreferenceUpdate],
) -> AppResult<Vec<NotificationPreference>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let categories: Vec<String> = items.iter().map(|i| i.category.clone()).collect();
    let in_app: Vec<bool> = items.iter().map(|i| i.in_app_enabled).collect();
    let push: Vec<bool> = items.iter().map(|i| i.push_enabled).collect();
    let email: Vec<bool> = items.iter().map(|i| i.email_enabled).collect();

    let rows = sqlx::query_as!(
        NotificationPreference,
        r#"INSERT INTO user_notification_preferences (
               user_id, company_id, category, in_app_enabled, push_enabled, email_enabled, updated_at
           )
           SELECT $1, $2, v.category, v.in_app_enabled, v.push_enabled, v.email_enabled, NOW()
           FROM unnest($3::varchar[], $4::bool[], $5::bool[], $6::bool[])
                AS v(category, in_app_enabled, push_enabled, email_enabled)
           ON CONFLICT (user_id, company_id, category) DO UPDATE SET
               in_app_enabled = EXCLUDED.in_app_enabled,
               push_enabled = EXCLUDED.push_enabled,
               email_enabled = EXCLUDED.email_enabled,
               updated_at = NOW()
           RETURNING id, user_id, company_id, category, in_app_enabled, push_enabled, email_enabled, updated_at"#,
        user_id,
        company_id,
        &categories,
        &in_app,
        &push,
        &email,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Channel flags `(in_app_enabled, push_enabled, email_enabled)` per user for a category.
pub async fn get_channels_for_users(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    user_ids: &[Uuid],
    category: &str,
) -> AppResult<HashMap<Uuid, (bool, bool, bool)>> {
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query!(
        r#"SELECT user_id, in_app_enabled, push_enabled, email_enabled
           FROM user_notification_preferences
           WHERE company_id = $1
             AND category = $2
             AND user_id = ANY($3::uuid[])"#,
        company_id,
        category,
        user_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.user_id,
                (r.in_app_enabled, r.push_enabled, r.email_enabled),
            )
        })
        .collect())
}
