use std::sync::Arc;
use std::time::Duration;

use axum::{
    Router,
    http::{HeaderValue, header},
    routing::get,
};
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::compression::{CompressionLayer, DefaultPredicate, Predicate};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::core::app_state::AppState;
use crate::core::rate_limit_key::{ClientIpKeyExtractor, SessionOrIpKeyExtractor};
use crate::handlers::{admin::get_public_theme, health};

mod admin;
mod approvals;
mod attendance;
mod auth;
mod employees;
mod merit;
mod payroll;
mod portal;

pub(super) const ATTENDANCE_PHOTO_REQUEST_MAX_BYTES: usize = 1024 * 1024; // 1 MB

#[derive(Clone, Default)]
pub struct NoStorePredicate(DefaultPredicate);

impl Predicate for NoStorePredicate {
    fn should_compress<B>(&self, response: &axum::http::Response<B>) -> bool
    where
        B: http_body::Body,
    {
        let has_no_transform = response
            .headers()
            .get_all(header::CACHE_CONTROL)
            .iter()
            .any(|v| {
                v.to_str()
                    .map(|s| s.to_ascii_lowercase().contains("no-transform"))
                    .unwrap_or(false)
            });
        if has_no_transform {
            return false;
        }
        let is_precompressed = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| {
                let lower = ct.to_ascii_lowercase();
                lower.starts_with("application/pdf")
                    || lower.starts_with("application/zip")
                    || lower.starts_with("application/vnd.openxmlformats-")
            });
        if is_precompressed {
            return false;
        }
        self.0.should_compress(response)
    }
}

pub fn compression_layer() -> CompressionLayer<NoStorePredicate> {
    CompressionLayer::new().compress_when(NoStorePredicate::default())
}

fn with_no_store_headers(
    router: Router<AppState>,
    cache_control: &'static str,
) -> Router<AppState> {
    router
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static(cache_control),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::PRAGMA,
            HeaderValue::from_static("no-cache"),
        ))
}

fn with_default_no_store_headers(router: Router<AppState>) -> Router<AppState> {
    router
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store, private"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::PRAGMA,
            HeaderValue::from_static("no-cache"),
        ))
}

pub fn create_router(state: AppState) -> Router {
    let ip_key = ClientIpKeyExtractor::with_header(
        state.config.trust_proxy_headers,
        state.config.client_ip_header.as_deref(),
    );

    // Unauthenticated endpoint rate limiters
    let auth_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(ip_key.clone())
            .per_second(12)
            .burst_size(5)
            .finish()
            .expect("Failed to build rate limiter"),
    );
    let forgot_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(ip_key.clone())
            .per_second(20)
            .burst_size(3)
            .finish()
            .expect("Failed to build rate limiter"),
    );
    let oauth2_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(ip_key.clone())
            .per_second(6)
            .burst_size(10)
            .finish()
            .expect("Failed to build rate limiter"),
    );
    let kiosk_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(ip_key.clone())
            .per_millisecond(500)
            .burst_size(10)
            .finish()
            .expect("Failed to build rate limiter"),
    );
    let health_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(ip_key)
            .per_second(2)
            .burst_size(15)
            .finish()
            .expect("Failed to build health rate limiter"),
    );

    // Authenticated cost-control rate limiters
    let session_key = SessionOrIpKeyExtractor::with_header(
        state.config.trust_proxy_headers,
        state.config.client_ip_header.as_deref(),
        Arc::new(state.config.jwt_secret.clone()),
    );
    let session_auth_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(3)
            .burst_size(20)
            .finish()
            .expect("Failed to build session auth rate limiter"),
    );
    let email_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(6)
            .burst_size(20)
            .finish()
            .expect("Failed to build email rate limiter"),
    );
    let heavy_job_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(10)
            .burst_size(5)
            .finish()
            .expect("Failed to build heavy job rate limiter"),
    );
    let upload_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(10)
            .burst_size(6)
            .finish()
            .expect("Failed to build upload rate limiter"),
    );
    let import_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(6)
            .burst_size(15)
            .finish()
            .expect("Failed to build import rate limiter"),
    );
    let export_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key.clone())
            .per_second(6)
            .burst_size(10)
            .finish()
            .expect("Failed to build export rate limiter"),
    );
    let claims_rate_limit = Arc::new(
        GovernorConfigBuilder::default()
            .key_extractor(session_key)
            .per_second(3)
            .burst_size(20)
            .finish()
            .expect("Failed to build claims rate limiter"),
    );

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let ip_limiters = vec![
            Arc::downgrade(&auth_rate_limit),
            Arc::downgrade(&forgot_rate_limit),
            Arc::downgrade(&oauth2_rate_limit),
            Arc::downgrade(&kiosk_rate_limit),
            Arc::downgrade(&health_rate_limit),
        ];
        let session_limiters = vec![
            Arc::downgrade(&session_auth_rate_limit),
            Arc::downgrade(&email_rate_limit),
            Arc::downgrade(&heavy_job_rate_limit),
            Arc::downgrade(&upload_rate_limit),
            Arc::downgrade(&import_rate_limit),
            Arc::downgrade(&export_rate_limit),
            Arc::downgrade(&claims_rate_limit),
        ];
        handle.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                let mut any_alive = false;
                for weak in &ip_limiters {
                    if let Some(cfg) = weak.upgrade() {
                        any_alive = true;
                        cfg.limiter().retain_recent();
                        cfg.limiter().shrink_to_fit();
                    }
                }
                for weak in &session_limiters {
                    if let Some(cfg) = weak.upgrade() {
                        any_alive = true;
                        cfg.limiter().retain_recent();
                        cfg.limiter().shrink_to_fit();
                    }
                }
                if !any_alive {
                    break;
                }
            }
        });
    }

    let rate_limited_auth = with_no_store_headers(
        auth::public_auth_routes().layer(GovernorLayer::new(auth_rate_limit)),
        "no-store, no-transform",
    );
    let rate_limited_forgot = with_no_store_headers(
        auth::forgot_routes().layer(GovernorLayer::new(forgot_rate_limit)),
        "no-store, no-transform",
    );
    let rate_limited_oauth2 = with_no_store_headers(
        auth::oauth2_routes().layer(GovernorLayer::new(oauth2_rate_limit)),
        "no-store, no-transform",
    );
    let rate_limited_kiosk = with_no_store_headers(
        attendance::kiosk_routes().layer(GovernorLayer::new(kiosk_rate_limit)),
        "no-store, no-transform",
    );
    let rate_limited_health = with_default_no_store_headers(
        Router::new()
            .route("/health/ready", get(health::ready))
            .route("/public/theme", get(get_public_theme))
            .layer(GovernorLayer::new(health_rate_limit)),
    );

    let rate_limited_session_auth_only = with_no_store_headers(
        auth::session_auth_routes().layer(GovernorLayer::new(session_auth_rate_limit.clone())),
        "no-store, no-transform",
    );
    let rate_limited_session_ops = with_no_store_headers(
        Router::new()
            .merge(admin::session_ops_routes())
            .merge(portal::session_ops_routes())
            .merge(attendance::session_ops_routes())
            .merge(payroll::session_ops_routes())
            .layer(GovernorLayer::new(session_auth_rate_limit.clone())),
        "no-store, no-transform",
    );
    let rate_limited_admin_step_up = with_no_store_headers(
        Router::new()
            .merge(admin::step_up_routes())
            .merge(attendance::step_up_routes())
            .layer(GovernorLayer::new(session_auth_rate_limit)),
        "no-store, no-transform",
    );
    let auth_unthrottled =
        with_no_store_headers(auth::unthrottled_routes(), "no-store, no-transform");

    let rate_limited_email = with_default_no_store_headers(
        admin::email_send_routes().layer(GovernorLayer::new(email_rate_limit)),
    );
    let rate_limited_claims = with_default_no_store_headers(
        portal::claims_routes().layer(GovernorLayer::new(claims_rate_limit)),
    );
    let rate_limited_heavy = with_default_no_store_headers(
        Router::new()
            .merge(payroll::heavy_routes())
            .merge(employees::heavy_routes())
            .merge(admin::heavy_routes())
            .layer(GovernorLayer::new(heavy_job_rate_limit)),
    );
    let rate_limited_exports = with_no_store_headers(
        Router::new()
            .merge(admin::export_routes())
            .merge(employees::export_routes())
            .merge(merit::export_routes())
            .merge(portal::export_routes())
            .merge(payroll::export_routes())
            .merge(attendance::export_routes())
            .layer(GovernorLayer::new(export_rate_limit)),
        "no-store, private, no-transform",
    )
    .layer(SetResponseHeaderLayer::overriding(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ));
    let rate_limited_uploads = with_default_no_store_headers(
        portal::upload_routes().layer(GovernorLayer::new(upload_rate_limit)),
    );
    let rate_limited_imports = with_default_no_store_headers(
        Router::new()
            .merge(employees::import_routes())
            .merge(attendance::import_routes())
            .merge(approvals::import_routes())
            .merge(payroll::import_routes())
            .layer(GovernorLayer::new(import_rate_limit)),
    );

    let api = Router::new()
        .route("/health", get(|| async { "ok" }))
        .merge(rate_limited_health)
        .merge(rate_limited_auth)
        .merge(rate_limited_forgot)
        .merge(rate_limited_oauth2)
        .merge(rate_limited_kiosk)
        .merge(rate_limited_session_auth_only)
        .merge(rate_limited_session_ops)
        .merge(rate_limited_admin_step_up)
        .merge(rate_limited_claims)
        .merge(rate_limited_email)
        .merge(rate_limited_heavy)
        .merge(rate_limited_exports)
        .merge(rate_limited_uploads)
        .merge(rate_limited_imports)
        .merge(auth_unthrottled)
        .merge(with_default_no_store_headers(
            Router::new()
                .merge(auth::reference_routes())
                .merge(admin::routes())
                .merge(employees::routes())
                .merge(merit::routes())
                .merge(payroll::routes())
                .merge(portal::routes())
                .merge(approvals::routes())
                .merge(attendance::routes()),
        ));

    Router::new().nest("/api", api).with_state(state)
}
