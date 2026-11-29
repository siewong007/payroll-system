use axum::{
    Json,
    http::{HeaderMap, header},
    response::IntoResponse,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::cookie;

mod checkin;
mod devices;
mod kiosk;
mod records;

pub use checkin::*;
pub use devices::*;
pub use kiosk::*;
pub use records::*;

#[derive(Debug, Deserialize)]
pub struct DeviceListQuery {
    pub status: Option<String>,
}

pub(super) fn extract_device_cookie_and_ua(
    headers: &HeaderMap,
    state: &AppState,
) -> (Uuid, Option<(header::HeaderName, String)>, Option<String>) {
    let (cookie_id, set_cookie) = cookie::extract_or_mint_attendance_device_cookie(
        headers,
        &state.config.jwt_secret,
        &state.config.frontend_url,
    );
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect());
    (cookie_id, set_cookie, user_agent)
}

pub(super) fn json_with_cookie<T: serde::Serialize>(
    body: T,
    set_cookie: Option<(header::HeaderName, String)>,
) -> axum::response::Response {
    let mut headers = HeaderMap::new();
    if let Some((name, val)) = set_cookie
        && let Ok(hv) = val.parse()
    {
        headers.insert(name, hv);
    }
    (headers, Json(body)).into_response()
}
