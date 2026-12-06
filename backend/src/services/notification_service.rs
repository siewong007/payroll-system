use std::collections::HashMap;

use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::notification_hub::NotificationHub;
use crate::models::notification::{
    Notification, NotificationCount, NotificationPreferenceItem, PushConfigResponse,
    PushDeviceSummary, PushSubscriptionStatusResponse, UpdateNotificationPreferencesRequest,
    UpsertPushSubscriptionRequest,
};
use crate::repositories::{
    notification_preferences, notifications, push_outbox, push_subscriptions,
};
use crate::services::push_service::{self, SharedPushClient};

pub fn category_for_type(notification_type: &str) -> &'static str {
    let lower = notification_type.to_ascii_lowercase();
    if lower.starts_with("payroll_") || lower.starts_with("payslip_") {
        "payroll"
    } else if lower.starts_with("leave_")
        || lower.starts_with("claim_")
        || lower.starts_with("overtime_")
        || lower.starts_with("salary_change_")
        || lower.starts_with("profile_change_")
    {
        "approvals"
    } else if lower.starts_with("shift_") {
        "shifts"
    } else if lower.starts_with("attendance_")
        || lower.starts_with("device_")
        || lower == "auto_absent"
    {
        "attendance"
    } else if lower.starts_with("compliance_") {
        "compliance"
    } else {
        "system"
    }
}

pub fn notification_target_url(notification_type: &str, entity_type: Option<&str>) -> &'static str {
    let lower_type = notification_type.to_ascii_lowercase();
    match lower_type.as_str() {
        "leave_submitted" => return "/approvals?tab=leave",
        "claim_submitted" => return "/approvals?tab=claims",
        "overtime_submitted" => return "/approvals?tab=overtime",
        "shift_published"
        | "shift_swap_requested"
        | "shift_swap_peer_accepted"
        | "shift_swap_approved"
        | "shift_swap_rejected" => return "/portal/shifts",
        "shift_swap_pending_approval" => return "/shifts",
        "salary_change_submitted" | "salary_change_approved" | "salary_change_rejected" => {
            return "/approvals";
        }
        "profile_change_submitted" => return "/approvals",
        "profile_change_approved" | "profile_change_rejected" => return "/portal/profile",
        "payroll_submitted" | "payroll_approved" | "payroll_returned" | "payroll_reversed" => {
            return "/payroll";
        }
        "device_approved" | "device_revoked" => return "/portal/attendance",
        _ if lower_type.starts_with("compliance_probation_") => return "/employees",
        _ if lower_type.starts_with("compliance_document_") => return "/documents",
        _ => {}
    }
    let kind = entity_type
        .unwrap_or(notification_type)
        .to_ascii_lowercase();
    if kind.contains("leave") {
        "/portal/leave"
    } else if kind.contains("claim") || kind.contains("expense") {
        "/portal/claims"
    } else if kind.contains("overtime") || kind.contains("ot_") {
        "/portal/overtime"
    } else if kind.contains("payroll") || kind.contains("payslip") {
        "/portal/payslips"
    } else if kind.contains("attendance") || kind.contains("device") {
        "/portal/attendance"
    } else {
        "/portal/notifications"
    }
}

pub async fn get_notifications(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    unread_only: bool,
    limit: i64,
) -> AppResult<Vec<Notification>> {
    notifications::list(pool, user_id, company_id, unread_only, limit).await
}

pub async fn get_notifications_filtered(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    unread_only: bool,
    category: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<Notification>> {
    let normalized_cat = match category.map(str::trim).filter(|s| !s.is_empty()) {
        Some(cat) => {
            let lower = cat.to_ascii_lowercase();
            if !notification_preferences::NOTIFICATION_CATEGORIES.contains(&lower.as_str()) {
                return Err(AppError::BadRequest(format!(
                    "Invalid notification category '{cat}'"
                )));
            }
            Some(lower)
        }
        None => None,
    };
    notifications::list_filtered(
        pool,
        user_id,
        company_id,
        unread_only,
        normalized_cat.as_deref(),
        limit,
        offset,
    )
    .await
}

pub async fn delete_notification(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    notification_id: Uuid,
) -> AppResult<()> {
    let rows = notifications::delete_own(pool, notification_id, user_id, company_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Notification not found".into()));
    }
    Ok(())
}

pub async fn get_preferences(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<NotificationPreferenceItem>> {
    let stored = notification_preferences::list_for_user(pool, user_id, company_id).await?;
    let map: HashMap<String, _> = stored
        .into_iter()
        .map(|p| (p.category.clone(), p))
        .collect();
    Ok(notification_preferences::NOTIFICATION_CATEGORIES
        .iter()
        .map(|cat| {
            if let Some(p) = map.get(*cat) {
                NotificationPreferenceItem {
                    category: (*cat).to_string(),
                    in_app_enabled: p.in_app_enabled,
                    push_enabled: p.push_enabled,
                    email_enabled: p.email_enabled,
                }
            } else {
                NotificationPreferenceItem {
                    category: (*cat).to_string(),
                    in_app_enabled: true,
                    push_enabled: true,
                    email_enabled: true,
                }
            }
        })
        .collect())
}

pub async fn update_preferences(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    req: UpdateNotificationPreferencesRequest,
) -> AppResult<Vec<NotificationPreferenceItem>> {
    let mut cleaned = Vec::with_capacity(req.preferences.len());
    for mut item in req.preferences {
        let lower = item.category.trim().to_ascii_lowercase();
        if !notification_preferences::NOTIFICATION_CATEGORIES.contains(&lower.as_str()) {
            return Err(AppError::Validation(format!(
                "Invalid notification category '{}'",
                item.category
            )));
        }
        item.category = lower;
        cleaned.push(item);
    }
    notification_preferences::upsert_many(pool, user_id, company_id, &cleaned).await?;
    get_preferences(pool, user_id, company_id).await
}

pub async fn list_push_devices(pool: &PgPool, user_id: Uuid) -> AppResult<Vec<PushDeviceSummary>> {
    push_subscriptions::list_device_summaries_for_user(pool, user_id).await
}

pub async fn revoke_push_device(
    pool: &PgPool,
    user_id: Uuid,
    subscription_id: Uuid,
) -> AppResult<()> {
    let rows = push_subscriptions::revoke_by_id_for_user(pool, subscription_id, user_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Push subscription not found".into()));
    }
    Ok(())
}

pub async fn get_notification_count(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<NotificationCount> {
    let (unread, total) = notifications::count_summary(pool, user_id, company_id).await?;
    Ok(NotificationCount { unread, total })
}

pub async fn mark_as_read(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    notification_id: Uuid,
) -> AppResult<()> {
    notifications::mark_read(pool, notification_id, user_id, company_id).await
}

pub async fn mark_all_read(pool: &PgPool, user_id: Uuid, company_id: Uuid) -> AppResult<()> {
    notifications::mark_all_read(pool, user_id, company_id).await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_notification(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<Notification> {
    create_structured_notification(
        pool,
        user_id,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_structured_notification(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<serde_json::Value>,
) -> AppResult<Notification> {
    let category = category_for_type(notification_type);
    let channels =
        notification_preferences::get_channels_for_users(pool, company_id, &[user_id], category)
            .await?;
    let (in_app_enabled, push_enabled, _) = channels
        .get(&user_id)
        .copied()
        .unwrap_or((true, true, true));

    let notification = if in_app_enabled {
        let created = notifications::insert_structured(
            pool,
            user_id,
            company_id,
            notification_type,
            title,
            message,
            entity_type,
            entity_id,
            template_key,
            params_json.as_ref(),
        )
        .await?;
        NotificationHub::global().publish_created(created.clone());
        created
    } else {
        Notification {
            id: Uuid::nil(),
            user_id,
            company_id,
            notification_type: notification_type.to_string(),
            title: title.to_string(),
            message: message.to_string(),
            entity_type: entity_type.map(ToOwned::to_owned),
            entity_id,
            is_read: true,
            read_at: None,
            created_at: OffsetDateTime::now_utc(),
            template_key: template_key.map(ToOwned::to_owned),
            params_json,
        }
    };

    if push_enabled {
        let url = notification_target_url(notification_type, entity_type);
        let tag = entity_id
            .map(|id| format!("{notification_type}:{id}"))
            .unwrap_or_else(|| notification_type.to_string());
        let notif_id_opt = if in_app_enabled {
            Some(notification.id)
        } else {
            None
        };
        if let Err(err) = push_outbox::enqueue_for_user_in_category(
            pool,
            user_id,
            Some(company_id),
            notif_id_opt,
            title,
            message,
            url,
            Some(&tag),
            Some(category),
        )
        .await
        {
            tracing::warn!(user_id = %user_id, error = %err, "Failed to enqueue Web Push notification");
        }
    }

    Ok(notification)
}

#[allow(clippy::too_many_arguments)]
pub async fn notify_employees(
    pool: &PgPool,
    company_id: Uuid,
    employee_ids: &[Uuid],
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<()> {
    notify_employees_structured(
        pool,
        company_id,
        employee_ids,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn notify_employees_structured(
    pool: &PgPool,
    company_id: Uuid,
    employee_ids: &[Uuid],
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<serde_json::Value>,
) -> AppResult<()> {
    if employee_ids.is_empty() {
        return Ok(());
    }
    let pairs = notifications::insert_for_employees_structured(
        pool,
        company_id,
        employee_ids,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        template_key,
        params_json.as_ref(),
    )
    .await?;
    if !pairs.is_empty() {
        let hub = NotificationHub::global();
        let mut ids = Vec::with_capacity(pairs.len());
        for (id, uid) in pairs {
            ids.push(id);
            hub.publish_unread_changed(company_id, uid);
        }
        let url = notification_target_url(notification_type, entity_type);
        let tag = entity_id
            .map(|id| format!("{notification_type}:{id}"))
            .unwrap_or_else(|| notification_type.to_string());
        if let Err(err) = push_outbox::enqueue_for_notifications(
            pool,
            company_id,
            &ids,
            title,
            message,
            url,
            Some(&tag),
        )
        .await
        {
            tracing::warn!(company_id = %company_id, error = %err, "Failed to enqueue employee Web Push notifications");
        }
    }
    Ok(())
}

/// Notify all admin/hr users in the company
pub async fn notify_admins(
    pool: &PgPool,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<()> {
    notify_admins_structured(
        pool,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn notify_admins_structured(
    pool: &PgPool,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<serde_json::Value>,
) -> AppResult<()> {
    let pairs = notifications::insert_for_admins_structured(
        pool,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        template_key,
        params_json.as_ref(),
    )
    .await?;

    if !pairs.is_empty() {
        let hub = NotificationHub::global();
        let mut ids = Vec::with_capacity(pairs.len());
        for (id, uid) in pairs {
            ids.push(id);
            hub.publish_unread_changed(company_id, uid);
        }
        let url = notification_target_url(notification_type, entity_type);
        let tag = entity_id
            .map(|id| format!("{notification_type}:{id}"))
            .unwrap_or_else(|| notification_type.to_string());
        if let Err(err) = push_outbox::enqueue_for_notifications(
            pool,
            company_id,
            &ids,
            title,
            message,
            url,
            Some(&tag),
        )
        .await
        {
            tracing::warn!(company_id = %company_id, error = %err, "Failed to enqueue admin Web Push notifications");
        }
    }

    Ok(())
}

/// Notify employees in a payroll run once the run is marked paid and locked.
pub async fn notify_payroll_paid(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    period_month: i32,
    period_year: i32,
) -> AppResult<()> {
    let title = "Payslip Ready";
    let message = format!(
        "Your payslip for {:02}/{} is now available.",
        period_month, period_year
    );
    let params = serde_json::json!({
        "month": format!("{:02}", period_month),
        "year": period_year,
    });
    let pairs = notifications::insert_for_payroll_run_structured(
        pool,
        company_id,
        run_id,
        title,
        &message,
        Some("payroll.payslip_ready"),
        Some(&params),
    )
    .await?;
    if !pairs.is_empty() {
        let hub = NotificationHub::global();
        let mut ids = Vec::with_capacity(pairs.len());
        for (id, uid) in pairs {
            ids.push(id);
            hub.publish_unread_changed(company_id, uid);
        }
        let tag = format!("payroll_processed:{run_id}");
        if let Err(err) = push_outbox::enqueue_for_notifications(
            pool,
            company_id,
            &ids,
            title,
            &message,
            "/portal/payslips",
            Some(&tag),
        )
        .await
        {
            tracing::warn!(company_id = %company_id, run_id = %run_id, error = %err, "Failed to enqueue payroll Web Push notifications");
        }
    }
    Ok(())
}

/// Notify employees when their shift schedule or roster assignment changes.
pub async fn notify_shift_published(
    pool: &PgPool,
    company_id: Uuid,
    employee_ids: &[Uuid],
    summary: &str,
) -> AppResult<()> {
    if employee_ids.is_empty() {
        return Ok(());
    }
    let title = "Shift Schedule Updated";
    let params = serde_json::json!({ "summary": summary });
    let pairs = notifications::insert_for_employees_structured(
        pool,
        company_id,
        employee_ids,
        "shift_published",
        title,
        summary,
        Some("shift"),
        None,
        Some("shifts.schedule_updated"),
        Some(&params),
    )
    .await?;
    if !pairs.is_empty() {
        let hub = NotificationHub::global();
        let mut ids = Vec::with_capacity(pairs.len());
        for (id, uid) in pairs {
            ids.push(id);
            hub.publish_unread_changed(company_id, uid);
        }
        if let Err(err) = push_outbox::enqueue_for_notifications(
            pool,
            company_id,
            &ids,
            title,
            summary,
            "/portal/shifts",
            Some("shift_published"),
        )
        .await
        {
            tracing::warn!(company_id = %company_id, error = %err, "Failed to enqueue shift Web Push notifications");
        }
    }
    Ok(())
}

/// Notify employees when the auto-absent job marks a missing check-in.
pub async fn notify_auto_absent(
    pool: &PgPool,
    company_id: Uuid,
    employee_ids: &[Uuid],
    date: Date,
) -> AppResult<()> {
    if employee_ids.is_empty() {
        return Ok(());
    }
    let title = "Attendance Notice";
    let message = format!(
        "You were marked absent for {} because no check-in was recorded.",
        date
    );
    let params = serde_json::json!({ "date": date.to_string() });
    let pairs = notifications::insert_for_employees_structured(
        pool,
        company_id,
        employee_ids,
        "attendance_absent",
        title,
        &message,
        Some("attendance"),
        None,
        Some("attendance.auto_absent"),
        Some(&params),
    )
    .await?;
    if !pairs.is_empty() {
        let hub = NotificationHub::global();
        let mut ids = Vec::with_capacity(pairs.len());
        for (id, uid) in pairs {
            ids.push(id);
            hub.publish_unread_changed(company_id, uid);
        }
        let tag = format!("attendance_absent:{date}");
        if let Err(err) = push_outbox::enqueue_for_notifications(
            pool,
            company_id,
            &ids,
            title,
            &message,
            "/portal/attendance",
            Some(&tag),
        )
        .await
        {
            tracing::warn!(company_id = %company_id, date = %date, error = %err, "Failed to enqueue attendance Web Push notifications");
        }
    }
    Ok(())
}

pub fn get_push_config(push: &SharedPushClient) -> PushConfigResponse {
    PushConfigResponse {
        enabled: push.is_enabled(),
        vapid_public_key: push.public_key().map(str::to_string),
    }
}

const MAX_ACTIVE_PUSH_SUBSCRIPTIONS_PER_USER: i64 = 20;

pub async fn upsert_push_subscription(
    pool: &PgPool,
    user_id: Uuid,
    company_id: Option<Uuid>,
    session_id: Option<Uuid>,
    req: UpsertPushSubscriptionRequest,
    user_agent: Option<&str>,
) -> AppResult<PushSubscriptionStatusResponse> {
    let (endpoint, p256dh, auth) =
        push_service::validate_push_subscription(&req.endpoint, &req.keys.p256dh, &req.keys.auth)?;

    let trimmed_ua = user_agent
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(512).collect::<String>());

    let mut tx = pool.begin().await?;
    let _ = crate::repositories::users::lock_for_update(&mut *tx, &[user_id]).await?;

    if !push_subscriptions::exists_active_for_user_endpoint(&mut *tx, user_id, &endpoint).await?
        && push_subscriptions::count_active_for_user(&mut *tx, user_id).await?
            >= MAX_ACTIVE_PUSH_SUBSCRIPTIONS_PER_USER
    {
        return Err(AppError::BadRequest(
            "Maximum active push subscriptions (20) reached. Remove an old device first.".into(),
        ));
    }

    push_subscriptions::upsert(
        &mut *tx,
        user_id,
        company_id,
        session_id,
        &endpoint,
        &p256dh,
        &auth,
        trimmed_ua.as_deref(),
    )
    .await?;

    let active_subscriptions = push_subscriptions::count_active_for_user(&mut *tx, user_id).await?;
    tx.commit().await?;
    Ok(PushSubscriptionStatusResponse {
        subscribed: active_subscriptions > 0,
        active_subscriptions,
    })
}

pub async fn delete_push_subscription(
    pool: &PgPool,
    user_id: Uuid,
    endpoint: &str,
) -> AppResult<PushSubscriptionStatusResponse> {
    let trimmed = endpoint.trim();
    if !trimmed.is_empty() {
        push_subscriptions::revoke_by_endpoint(pool, user_id, trimmed).await?;
    }
    let active_subscriptions = push_subscriptions::count_active_for_user(pool, user_id).await?;
    Ok(PushSubscriptionStatusResponse {
        subscribed: active_subscriptions > 0,
        active_subscriptions,
    })
}

#[cfg(test)]
mod tests {
    use super::notification_target_url;

    #[test]
    fn submitted_notifications_route_to_specific_approval_tab() {
        assert_eq!(
            notification_target_url("leave_submitted", Some("leave_request")),
            "/approvals?tab=leave"
        );
        assert_eq!(
            notification_target_url("claim_submitted", Some("claim")),
            "/approvals?tab=claims"
        );
        assert_eq!(
            notification_target_url("overtime_submitted", Some("overtime_application")),
            "/approvals?tab=overtime"
        );
        assert_eq!(
            notification_target_url("shift_published", Some("shift")),
            "/portal/shifts"
        );
    }
}
