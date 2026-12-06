use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Notification {
    pub id: Uuid,
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub notification_type: String,
    pub title: String,
    pub message: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<Uuid>,
    pub is_read: bool,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub read_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub template_key: Option<String>,
    pub params_json: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct NotificationCount {
    pub unread: i64,
    pub total: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct NotificationQuery {
    pub unread_only: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PushSubscription {
    pub id: Uuid,
    pub user_id: Uuid,
    pub company_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub user_agent: Option<String>,
    pub failure_count: i32,
    pub last_error: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub last_seen_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct PushOutboxBatchRow {
    pub id: Uuid,
    pub subscription_id: Uuid,
    pub user_id: Uuid,
    pub company_id: Option<Uuid>,
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: Option<String>,
    pub attempts: i32,
    pub max_attempts: i32,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub is_revoked: bool,
    pub unread_count: i64,
}

#[derive(Debug, Serialize)]
pub struct PushConfigResponse {
    pub enabled: bool,
    pub vapid_public_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PushSubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Deserialize)]
pub struct UpsertPushSubscriptionRequest {
    pub endpoint: String,
    pub keys: PushSubscriptionKeys,
}

#[derive(Debug, Deserialize)]
pub struct DeletePushSubscriptionRequest {
    pub endpoint: String,
}

#[derive(Debug, Serialize)]
pub struct PushSubscriptionStatusResponse {
    pub subscribed: bool,
    pub active_subscriptions: i64,
}

#[derive(Debug, Serialize)]
pub struct TestPushResponse {
    pub queued: usize,
    pub sent: usize,
    pub failed: usize,
    pub gone: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct NotificationPreference {
    pub id: Uuid,
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub category: String,
    pub in_app_enabled: bool,
    pub push_enabled: bool,
    pub email_enabled: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPreferenceItem {
    pub category: String,
    pub in_app_enabled: bool,
    pub push_enabled: bool,
    pub email_enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NotificationPreferenceUpdate {
    pub category: String,
    pub in_app_enabled: bool,
    pub push_enabled: bool,
    pub email_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNotificationPreferencesRequest {
    pub preferences: Vec<NotificationPreferenceUpdate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PushDeviceSummary {
    pub id: Uuid,
    pub user_agent: Option<String>,
    pub failure_count: i32,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub last_seen_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Rows returned when the caller names no limit — what the frontend asks for.
pub const DEFAULT_NOTIFICATION_LIMIT: i64 = 50;

/// Ceiling on `?limit`.
///
/// `notifications` is never purged, so an unbounded value loads a user's whole
/// history into memory on a route with no rate-limit group of its own; a
/// negative one reached Postgres as `LIMIT -1` (SQLSTATE 2201W), which nothing
/// in `classify_db_error` maps, so it surfaced as a 500 rather than a 400.
pub const MAX_NOTIFICATION_LIMIT: i64 = 100;

impl NotificationQuery {
    /// The row cap to hand to SQL, always inside `1..=MAX_NOTIFICATION_LIMIT`.
    ///
    /// Clamping rather than rejecting matches what the sibling list endpoints
    /// already do (`handlers::admin`'s `.clamp(1, 100)`, `handlers::email`'s
    /// `.min(100)`), and it lives on the query struct so a second caller cannot
    /// forget it.
    pub fn effective_limit(&self) -> i64 {
        self.limit
            .unwrap_or(DEFAULT_NOTIFICATION_LIMIT)
            .clamp(1, MAX_NOTIFICATION_LIMIT)
    }

    pub fn effective_offset(&self) -> i64 {
        self.offset.unwrap_or(0).clamp(0, 100_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(limit: Option<i64>) -> NotificationQuery {
        NotificationQuery {
            unread_only: None,
            limit,
            offset: None,
            category: None,
        }
    }

    #[test]
    fn absent_limit_falls_back_to_the_default() {
        assert_eq!(query(None).effective_limit(), DEFAULT_NOTIFICATION_LIMIT);
    }

    #[test]
    fn a_limit_inside_the_range_is_used_verbatim() {
        assert_eq!(query(Some(1)).effective_limit(), 1);
        assert_eq!(query(Some(25)).effective_limit(), 25);
        assert_eq!(
            query(Some(MAX_NOTIFICATION_LIMIT)).effective_limit(),
            MAX_NOTIFICATION_LIMIT
        );
    }

    #[test]
    fn a_non_positive_limit_never_reaches_postgres() {
        // `?limit=-1` is the reported 500: Postgres rejects a negative LIMIT
        // with 2201W, which classifies as an unmapped database error.
        assert_eq!(query(Some(-1)).effective_limit(), 1);
        assert_eq!(query(Some(0)).effective_limit(), 1);
        assert_eq!(query(Some(i64::MIN)).effective_limit(), 1);
    }

    #[test]
    fn an_enormous_limit_is_capped() {
        assert_eq!(
            query(Some(100_000_000)).effective_limit(),
            MAX_NOTIFICATION_LIMIT
        );
        assert_eq!(
            query(Some(i64::MAX)).effective_limit(),
            MAX_NOTIFICATION_LIMIT
        );
    }
}
