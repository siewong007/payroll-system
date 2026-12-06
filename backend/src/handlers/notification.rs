use std::convert::Infallible;
use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, header},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
};
use tokio_stream::{
    StreamExt as _,
    wrappers::{BroadcastStream, errors::BroadcastStreamRecvError},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::AuthUser;
use crate::core::error::AppResult;
use crate::core::notification_hub::NotificationStreamEvent;
use crate::models::notification::{
    DeletePushSubscriptionRequest, Notification, NotificationCount, NotificationPreferenceItem,
    NotificationQuery, PushConfigResponse, PushDeviceSummary, PushSubscriptionStatusResponse,
    TestPushResponse, UpdateNotificationPreferencesRequest, UpsertPushSubscriptionRequest,
};
use crate::services::{notification_service, push_service};

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<NotificationQuery>,
) -> AppResult<Json<Vec<Notification>>> {
    let company_id = auth.company_id()?;
    let notifications = notification_service::get_notifications_filtered(
        &state.pool,
        auth.0.sub,
        company_id,
        q.unread_only.unwrap_or(false),
        q.category.as_deref(),
        q.effective_limit(),
        q.effective_offset(),
    )
    .await?;
    Ok(Json(notifications))
}

pub async fn delete_one(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    notification_service::delete_notification(&state.pool, auth.0.sub, company_id, id).await?;
    state
        .notification_hub
        .publish_unread_changed(company_id, auth.0.sub);
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn get_preferences(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<NotificationPreferenceItem>>> {
    let company_id = auth.company_id()?;
    let prefs = notification_service::get_preferences(&state.pool, auth.0.sub, company_id).await?;
    Ok(Json(prefs))
}

pub async fn update_preferences(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<UpdateNotificationPreferencesRequest>,
) -> AppResult<Json<Vec<NotificationPreferenceItem>>> {
    let company_id = auth.company_id()?;
    let prefs =
        notification_service::update_preferences(&state.pool, auth.0.sub, company_id, req).await?;
    Ok(Json(prefs))
}

pub async fn list_subscriptions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<PushDeviceSummary>>> {
    let devices = notification_service::list_push_devices(&state.pool, auth.0.sub).await?;
    Ok(Json(devices))
}

pub async fn delete_subscription_by_id(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    notification_service::revoke_push_device(&state.pool, auth.0.sub, id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn count(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<NotificationCount>> {
    let company_id = auth.company_id()?;
    let count =
        notification_service::get_notification_count(&state.pool, auth.0.sub, company_id).await?;
    Ok(Json(count))
}

pub async fn mark_read(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    notification_service::mark_as_read(&state.pool, auth.0.sub, company_id, id).await?;
    state
        .notification_hub
        .publish_unread_changed(company_id, auth.0.sub);
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn mark_all_read(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    notification_service::mark_all_read(&state.pool, auth.0.sub, company_id).await?;
    state
        .notification_hub
        .publish_unread_changed(company_id, auth.0.sub);
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn stream(State(state): State<AppState>, auth: AuthUser) -> AppResult<impl IntoResponse> {
    let company_id = auth.company_id()?;
    let user_id = auth.0.sub;
    let initial =
        notification_service::get_notification_count(&state.pool, user_id, company_id).await?;

    let rx = state.notification_hub.subscribe();
    let initial_payload = serde_json::json!({
        "unread": initial.unread,
        "total": initial.total,
    })
    .to_string();
    let initial_event = tokio_stream::once(Ok::<Event, Infallible>(
        Event::default().event("connected").data(initial_payload),
    ));

    let events = BroadcastStream::new(rx).filter_map(move |item| match item {
        Ok(NotificationStreamEvent::Created {
            company_id: ev_company,
            user_id: ev_user,
            notification,
        }) if ev_company == company_id && ev_user == user_id => {
            serde_json::to_string(&*notification).ok().map(|data| {
                Ok::<Event, Infallible>(Event::default().event("notification").data(data))
            })
        }
        Ok(NotificationStreamEvent::UnreadCountChanged {
            company_id: ev_company,
            user_id: ev_user,
        }) if ev_company == company_id && ev_user == user_id => Some(Ok::<Event, Infallible>(
            Event::default().event("unread_changed").data("{}"),
        )),
        Err(BroadcastStreamRecvError::Lagged(_)) => Some(Ok::<Event, Infallible>(
            Event::default().event("unread_changed").data("{}"),
        )),
        _ => None,
    });

    let sse = Sse::new(initial_event.chain(events)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(20))
            .text("keep-alive"),
    );

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache"),
    );
    headers.insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );

    Ok((headers, sse))
}

pub async fn push_config(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> AppResult<Json<PushConfigResponse>> {
    Ok(Json(notification_service::get_push_config(&state.push)))
}

pub async fn upsert_subscription(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(req): Json<UpsertPushSubscriptionRequest>,
) -> AppResult<Json<PushSubscriptionStatusResponse>> {
    let user_agent = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let status = notification_service::upsert_push_subscription(
        &state.pool,
        auth.0.sub,
        auth.0.company_id,
        Some(auth.0.sid),
        req,
        user_agent,
    )
    .await?;
    Ok(Json(status))
}

pub async fn delete_subscription(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<DeletePushSubscriptionRequest>,
) -> AppResult<Json<PushSubscriptionStatusResponse>> {
    let status =
        notification_service::delete_push_subscription(&state.pool, auth.0.sub, &req.endpoint)
            .await?;
    Ok(Json(status))
}

pub async fn test_push(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<TestPushResponse>> {
    let target_url = if auth.0.employee_id.is_some() {
        "/portal/notifications"
    } else {
        "/"
    };
    let result =
        push_service::send_test_push(&state.pool, &state.push, auth.0.sub, target_url).await?;
    Ok(Json(result))
}
