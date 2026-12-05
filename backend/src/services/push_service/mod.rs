mod crypto;
mod ssrf;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::PgPool;
use time::{Duration as TimeDuration, OffsetDateTime};
use url::Url;
use uuid::Uuid;

use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::models::notification::{PushOutboxBatchRow, PushSubscription, TestPushResponse};
use crate::repositories::{push_outbox, push_subscriptions};

pub use crypto::{MAX_PLAINTEXT_BYTES, encrypt_aes128gcm};
pub use ssrf::validate_push_subscription;

const RETRY_BACKOFF_SECS: [i64; 3] = [30, 120, 600];

pub(super) fn internal_err(msg: &str) -> AppError {
    AppError::Internal(msg.to_string())
}

#[derive(Clone)]
pub struct SharedPushClient {
    pub(super) inner: Option<Arc<PushClientInner>>,
    #[cfg(test)]
    allow_test_http: bool,
}

pub(super) struct PushClientInner {
    pub(super) http: reqwest::Client,
    pub(super) vapid_key: EcdsaKeyPair,
    pub(super) vapid_public_key_b64: String,
    pub(super) vapid_subject: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebPushPayload<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<&'a str>,
    pub icon: &'static str,
    pub badge: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushDeliveryOutcome {
    Sent,
    Gone(String),
    Retryable(String),
    Failed(String),
}

impl SharedPushClient {
    pub fn from_config(config: &AppConfig) -> Self {
        let Some(pub_raw) = config.vapid_public_key.as_deref() else {
            if config.vapid_private_key.is_some() {
                tracing::warn!(
                    "VAPID_PRIVATE_KEY is set without VAPID_PUBLIC_KEY; Web Push disabled"
                );
            }
            return Self::disabled();
        };
        let Some(priv_raw) = config.vapid_private_key.as_deref() else {
            tracing::warn!("VAPID_PUBLIC_KEY is set without VAPID_PRIVATE_KEY; Web Push disabled");
            return Self::disabled();
        };
        let Some(subject) = config.resolved_vapid_subject() else {
            tracing::warn!(
                "VAPID keys are set but neither VAPID_SUBJECT (mailto:/https://) nor an HTTPS FRONTEND_URL is configured; Web Push disabled"
            );
            return Self::disabled();
        };

        match Self::build_inner(pub_raw, priv_raw, subject) {
            Ok(inner) => {
                tracing::info!("Web Push (VAPID) client initialized");
                Self {
                    inner: Some(Arc::new(inner)),
                    #[cfg(test)]
                    allow_test_http: false,
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, "Invalid VAPID configuration; Web Push disabled");
                Self::disabled()
            }
        }
    }

    pub fn disabled() -> Self {
        Self {
            inner: None,
            #[cfg(test)]
            allow_test_http: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        pub_b64: &str,
        priv_b64: &str,
        subject: &str,
        allow_test_http: bool,
    ) -> Self {
        let inner = Self::build_inner(pub_b64, priv_b64, subject.to_string())
            .expect("valid test VAPID keys");
        Self {
            inner: Some(Arc::new(inner)),
            allow_test_http,
        }
    }

    fn build_inner(
        pub_raw: &str,
        priv_raw: &str,
        subject: String,
    ) -> Result<PushClientInner, String> {
        let pub_bytes =
            ssrf::decode_b64url(pub_raw).map_err(|e| format!("VAPID_PUBLIC_KEY: {e}"))?;
        if pub_bytes.len() != 65 || pub_bytes[0] != 0x04 {
            return Err(
                "VAPID_PUBLIC_KEY must decode to a 65-byte uncompressed P-256 point".into(),
            );
        }
        let priv_bytes =
            ssrf::decode_b64url(priv_raw).map_err(|e| format!("VAPID_PRIVATE_KEY: {e}"))?;
        if priv_bytes.len() != 32 {
            return Err("VAPID_PRIVATE_KEY must decode to 32 raw scalar bytes".into());
        }

        let vapid_key = EcdsaKeyPair::from_private_key_and_public_key(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &priv_bytes,
            &pub_bytes,
        )
        .map_err(|_| "VAPID_PRIVATE_KEY does not match VAPID_PUBLIC_KEY".to_string())?;

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .dns_resolver(Arc::new(ssrf::PublicOnlyResolver))
            .build()
            .map_err(|e| format!("Failed to construct Web Push HTTP client: {e}"))?;

        Ok(PushClientInner {
            http,
            vapid_key,
            vapid_public_key_b64: URL_SAFE_NO_PAD.encode(&pub_bytes),
            vapid_subject: subject,
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.is_some()
    }

    pub fn public_key(&self) -> Option<&str> {
        self.inner
            .as_deref()
            .map(|inner| inner.vapid_public_key_b64.as_str())
    }

    pub(super) fn allow_test_http(&self) -> bool {
        #[cfg(test)]
        {
            self.allow_test_http
        }
        #[cfg(not(test))]
        {
            false
        }
    }
}

pub(super) fn truncate_body_preview(body: &str, max_chars: usize) -> String {
    body.replace(['\r', '\n'], " ")
        .chars()
        .take(max_chars)
        .collect()
}

async fn read_capped_error_body(mut response: reqwest::Response, max_bytes: usize) -> String {
    let mut buf = Vec::with_capacity(max_bytes.min(4096));
    while let Ok(Some(chunk)) = response.chunk().await {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() >= max_bytes {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

pub async fn send_encrypted_push(
    client: &SharedPushClient,
    endpoint: &str,
    p256dh: &str,
    auth: &str,
    payload: &WebPushPayload<'_>,
    urgency: &str,
) -> PushDeliveryOutcome {
    let Some(inner) = client.inner.as_deref() else {
        return PushDeliveryOutcome::Failed("Web Push is not configured".into());
    };

    let parsed = match Url::parse(endpoint) {
        Ok(u) => u,
        Err(_) => return PushDeliveryOutcome::Failed("Malformed push endpoint URL".into()),
    };
    if let Err(reason) = ssrf::ensure_endpoint_safe_to_dial(&parsed, client.allow_test_http()) {
        return PushDeliveryOutcome::Failed(reason);
    }

    let ua_pub = match ssrf::decode_b64url(p256dh) {
        Ok(v) if v.len() == 65 && v[0] == 0x04 => v,
        _ => return PushDeliveryOutcome::Gone("Invalid subscriber p256dh key".into()),
    };
    let auth_bytes = match ssrf::decode_b64url(auth) {
        Ok(v) if v.len() == 16 => v,
        _ => return PushDeliveryOutcome::Gone("Invalid subscriber auth secret".into()),
    };

    let json_bytes = match serde_json::to_vec(payload) {
        Ok(b) => b,
        Err(e) => return PushDeliveryOutcome::Failed(format!("Payload serialization error: {e}")),
    };
    let ciphertext = match encrypt_aes128gcm(&ua_pub, &auth_bytes, &json_bytes) {
        Ok(c) => c,
        Err(e) => return PushDeliveryOutcome::Failed(format!("Encryption error: {e}")),
    };

    let auth_header = match crypto::build_vapid_authorization(inner, &parsed) {
        Ok(h) => h,
        Err(e) => return PushDeliveryOutcome::Failed(e),
    };

    let response = match inner
        .http
        .post(endpoint)
        .header("Authorization", auth_header)
        .header("Content-Type", "application/octet-stream")
        .header("Content-Encoding", "aes128gcm")
        .header("TTL", "86400")
        .header("Urgency", urgency)
        .body(ciphertext)
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => return PushDeliveryOutcome::Retryable(format!("Push transport error: {err}")),
    };

    let status = response.status();
    if status.is_success() {
        return PushDeliveryOutcome::Sent;
    }

    let code = status.as_u16();
    let resp_text = read_capped_error_body(response, 4096).await;
    let detail = if resp_text.trim().is_empty() {
        format!("HTTP {code}")
    } else {
        format!("HTTP {code}: {}", truncate_body_preview(&resp_text, 200))
    };

    if code == 404 || code == 410 {
        PushDeliveryOutcome::Gone(detail)
    } else if code == 429 || status.is_server_error() {
        PushDeliveryOutcome::Retryable(detail)
    } else {
        PushDeliveryOutcome::Failed(detail)
    }
}

enum DeliveryResult {
    Sent,
    SkippedOrGone,
    Failed,
}

async fn apply_delivery_outcome(
    pool: &PgPool,
    row: &PushOutboxBatchRow,
    outcome: PushDeliveryOutcome,
) -> Result<DeliveryResult, String> {
    match outcome {
        PushDeliveryOutcome::Sent => {
            if let Err(e) = push_outbox::mark_sent(pool, row.id).await {
                return Err(format!("mark_sent failed: {e}"));
            }
            if let Err(e) =
                push_subscriptions::record_delivery_success(pool, row.subscription_id).await
            {
                tracing::warn!(subscription_id = %row.subscription_id, error = %e, "Failed to update push subscription success timestamp");
            }
            Ok(DeliveryResult::Sent)
        }
        PushDeliveryOutcome::Gone(reason) => {
            if let Err(e) = push_outbox::mark_gone(pool, row.id, &reason).await {
                return Err(format!("mark_gone failed: {e}"));
            }
            if let Err(e) =
                push_subscriptions::revoke_by_id(pool, row.subscription_id, &reason).await
            {
                tracing::warn!(subscription_id = %row.subscription_id, error = %e, "Failed to revoke gone push subscription");
            }
            Ok(DeliveryResult::SkippedOrGone)
        }
        PushDeliveryOutcome::Retryable(err) => {
            let next_attempts = row.attempts + 1;
            if next_attempts >= row.max_attempts {
                if let Err(e) = push_outbox::mark_failed(pool, row.id, next_attempts, &err).await {
                    return Err(format!("mark_failed failed: {e}"));
                }
                if let Err(e) =
                    push_subscriptions::record_delivery_failure(pool, row.subscription_id, &err)
                        .await
                {
                    tracing::warn!(subscription_id = %row.subscription_id, error = %e, "Failed to record push subscription failure");
                }
            } else {
                let backoff_idx = (next_attempts as usize)
                    .saturating_sub(1)
                    .min(RETRY_BACKOFF_SECS.len() - 1);
                let next_retry = OffsetDateTime::now_utc()
                    + TimeDuration::seconds(RETRY_BACKOFF_SECS[backoff_idx]);
                if let Err(e) =
                    push_outbox::mark_retry(pool, row.id, next_attempts, next_retry, &err).await
                {
                    return Err(format!("mark_retry failed: {e}"));
                }
            }
            Ok(DeliveryResult::Failed)
        }
        PushDeliveryOutcome::Failed(err) => {
            let next_attempts = row.attempts + 1;
            if let Err(e) = push_outbox::mark_failed(pool, row.id, next_attempts, &err).await {
                return Err(format!("mark_failed failed: {e}"));
            }
            if let Err(e) =
                push_subscriptions::record_delivery_failure(pool, row.subscription_id, &err).await
            {
                tracing::warn!(subscription_id = %row.subscription_id, error = %e, "Failed to record push subscription failure");
            }
            Ok(DeliveryResult::Failed)
        }
    }
}

/// Processes up to `batch_size` due rows in `push_outbox`.
pub async fn process_outbox_batch(
    pool: &PgPool,
    client: &SharedPushClient,
    batch_size: i64,
) -> AppResult<(usize, usize)> {
    if !client.is_enabled() {
        return Ok((0, 0));
    }

    let rows = push_outbox::claim_pending_batch(pool, batch_size).await?;
    if rows.is_empty() {
        return Ok((0, 0));
    }

    let mut sent = 0usize;
    let mut failed = 0usize;

    // Bound concurrency to 8 concurrent HTTP deliveries per batch.
    for chunk in rows.chunks(8) {
        let mut set = tokio::task::JoinSet::new();
        for row in chunk.iter().cloned() {
            let push = client.clone();
            let db = pool.clone();
            set.spawn(async move {
                if row.is_revoked {
                    let _ = push_outbox::mark_gone(&db, row.id, "Subscription or session revoked")
                        .await;
                    return Ok(DeliveryResult::SkippedOrGone);
                }
                let payload = WebPushPayload {
                    title: &row.title,
                    body: &row.body,
                    url: &row.url,
                    tag: row.tag.as_deref(),
                    icon: "/icons/icon-192.png",
                    badge: "/icons/badge-72.png",
                    unread_count: Some(row.unread_count),
                };
                let outcome = send_encrypted_push(
                    &push,
                    &row.endpoint,
                    &row.p256dh,
                    &row.auth,
                    &payload,
                    "normal",
                )
                .await;
                apply_delivery_outcome(&db, &row, outcome).await
            });
        }

        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok(DeliveryResult::Sent)) => sent += 1,
                Ok(Ok(DeliveryResult::SkippedOrGone)) => {}
                Ok(Ok(DeliveryResult::Failed)) => failed += 1,
                Ok(Err(err)) => {
                    tracing::error!(error = %err, "Failed to persist push delivery outcome");
                    failed += 1;
                }
                Err(err) => {
                    tracing::error!(error = %err, "Push worker task panicked");
                    failed += 1;
                }
            }
        }
    }

    Ok((sent, failed))
}

/// Immediately sends a test Web Push notification to all active subscriptions
/// belonging to `user_id`.
pub async fn send_test_push(
    pool: &PgPool,
    client: &SharedPushClient,
    user_id: Uuid,
    target_url: &str,
) -> AppResult<TestPushResponse> {
    if !client.is_enabled() {
        return Err(AppError::BadRequest(
            "Push notifications are not configured on the server".into(),
        ));
    }

    let subs: Vec<PushSubscription> = push_subscriptions::list_active_for_user(pool, user_id)
        .await?
        .into_iter()
        .take(20)
        .collect();
    if subs.is_empty() {
        return Ok(TestPushResponse {
            queued: 0,
            sent: 0,
            failed: 0,
            gone: 0,
        });
    }

    let payload = WebPushPayload {
        title: "PayrollMY Test Notification",
        body: "Push notifications are active on this device.",
        url: target_url,
        tag: Some("payrollmy-test"),
        icon: "/icons/icon-192.png",
        badge: "/icons/badge-72.png",
        unread_count: None,
    };

    let mut sent = 0usize;
    let mut failed = 0usize;
    let mut gone = 0usize;

    for sub in &subs {
        match send_encrypted_push(
            client,
            &sub.endpoint,
            &sub.p256dh,
            &sub.auth,
            &payload,
            "high",
        )
        .await
        {
            PushDeliveryOutcome::Sent => {
                sent += 1;
                let _ = push_subscriptions::record_delivery_success(pool, sub.id).await;
            }
            PushDeliveryOutcome::Gone(reason) => {
                gone += 1;
                let _ = push_subscriptions::revoke_by_id(pool, sub.id, &reason).await;
            }
            PushDeliveryOutcome::Retryable(err) | PushDeliveryOutcome::Failed(err) => {
                failed += 1;
                let _ = push_subscriptions::record_delivery_failure(pool, sub.id, &err).await;
            }
        }
    }

    Ok(TestPushResponse {
        queued: subs.len(),
        sent,
        failed,
        gone,
    })
}
