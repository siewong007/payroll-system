use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use tokio::net::TcpListener;

use axum::http::{HeaderName, HeaderValue, Method};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::CorsLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use url::Url;
use webauthn_rs::prelude::*;

use payroll_system::core::app_state::AppState;
use payroll_system::core::auth::JwtSecret;
use payroll_system::core::cache::ResponseCache;
use payroll_system::core::config::{AppConfig, BUILD_REVISION, BUILD_VERSION};
use payroll_system::core::db;
use payroll_system::core::notification_hub::NotificationHub;
use payroll_system::{routes, services, workers};

/// Response for a caught handler panic.
///
/// Mirrors `AppError`'s `{"error","status"}` shape so a client parsing our error
/// body needs no special case for a crash. The panic payload is logged and never
/// sent — it routinely contains internal state.
fn panic_response(err: Box<dyn std::any::Any + Send + 'static>) -> axum::response::Response {
    use axum::response::IntoResponse;

    let detail = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&'static str>().copied())
        .unwrap_or("non-string panic payload");
    tracing::error!(panic = detail, "Handler panicked — returning 500");

    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!({
            "error": "Internal server error",
            "code": "internal_error",
            "status": 500,
        })),
    )
        .into_response()
}

fn env_usize_or(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(default)
}

fn main() -> anyhow::Result<()> {
    // Load .env early so worker thread overrides are visible to runtime setup.
    dotenvy::dotenv().ok();
    let worker_threads = env_usize_or("TOKIO_WORKER_THREADS", 2).clamp(1, 16);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(worker_threads)
        .max_blocking_threads(16)
        .build()
        .context("failed to build Tokio runtime")?;
    runtime.block_on(async_main())
}

async fn async_main() -> anyhow::Result<()> {
    // Init tracing
    // Structured JSON when running as a container (LOG_FORMAT=json); humans
    // get the pretty formatter locally (plan item 24). Without per-request
    // telemetry the deploy log documented its own blindness.
    let log_format = std::env::var("LOG_FORMAT").unwrap_or_else(|_| "pretty".into());
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .with_target(false);
    if log_format.eq_ignore_ascii_case("json") {
        subscriber.json().init();
    } else {
        subscriber.init();
    }

    // Load config
    let config = AppConfig::from_env();
    config
        .validate_production_secrets()
        .map_err(|msg| anyhow::anyhow!(msg))?;

    // Claim the configured address before running migrations or spawning background work.
    // This makes startup fail fast with an actionable error when another process owns the port.
    let addr: SocketAddr = format!("{}:{}", config.server_host, config.server_port)
        .parse()
        .with_context(|| {
            format!(
                "invalid API server address {}:{}; check SERVER_HOST and SERVER_PORT",
                config.server_host, config.server_port
            )
        })?;
    let listener = bind_api_listener(addr).await?;

    // Create DB pool + run migrations
    let pool = db::create_pool(&config.database_url).await;
    db::run_migrations(&pool).await;

    // Migrate any TOTP secrets still encrypted under the old JWT-derived key
    // to the dedicated TOTP_ENCRYPTION_KEY. Idempotent; no-op once every row
    // is under the dedicated key. Runs before serving so a login never has to
    // fall back to the legacy derivation.
    services::totp_service::reencrypt_all(&pool, &config.totp_encryption_key, &config.jwt_secret)
        .await?;

    // Fail every job the previous process left in-flight — the executor is
    // in-memory, so nothing else will ever finish them.
    services::job_service::recover_stale(&pool).await;

    tracing::info!(
        version = BUILD_VERSION,
        revision = BUILD_REVISION.as_str(),
        "Database connected; schema and reference data applied"
    );

    // CORS — restrict to configured frontend origin
    let frontend_origin: HeaderValue = config
        .frontend_url
        .parse()
        .expect("Invalid FRONTEND_URL for CORS origin");

    let cors = CorsLayer::new()
        .allow_origin(frontend_origin)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
            axum::http::header::IF_NONE_MATCH,
        ])
        .expose_headers([
            axum::http::header::CONTENT_DISPOSITION,
            axum::http::header::ETAG,
        ])
        .allow_credentials(true)
        .max_age(std::time::Duration::from_secs(7_200));

    // WebAuthn
    let rp_origin = Url::parse(&config.webauthn_rp_origin).expect("Invalid WEBAUTHN_RP_ORIGIN URL");
    let webauthn = WebauthnBuilder::new(&config.webauthn_rp_id, &rp_origin)
        .expect("Failed to build WebAuthn")
        .rp_name("PayrollMY")
        .build()
        .expect("Failed to build WebAuthn");

    // Shared SMTP transport + Web Push client + App state + shutdown broadcast
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let mailer = services::email_service::SharedMailer::from_config(&config);
    let push = services::push_service::SharedPushClient::from_config(&config);
    let state = AppState {
        pool: pool.clone(),
        config: config.clone(),
        webauthn: Arc::new(webauthn),
        mailer: mailer.clone(),
        push: push.clone(),
        notification_hub: NotificationHub::global(),
        cache: ResponseCache::new(),
        shutdown_rx: shutdown_rx.clone(),
    };

    // Build router
    let mut app = routes::create_router(state)
        // Innermost of the added layers, so it wraps the handlers themselves.
        // A panic in a handler otherwise kills the task and drops the
        // connection: the client sees a reset rather than a response, and
        // nothing distinguishes it from a network fault. Applied *inside* the
        // CORS layer so the 500 it synthesises still carries CORS headers and
        // the browser can read it.
        .layer(CatchPanicLayer::custom(panic_response))
        // Outermost request bound: a handler that cannot finish within this
        // budget returns 408/503-shaped failure instead of holding its worker,
        // its connection and possibly a DB slot forever. PDF/statutory export
        // routes stay comfortably inside it on the production host.
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            std::time::Duration::from_secs(30),
        ))
        .layer(cors)
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-frame-options"),
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("permissions-policy"),
            HeaderValue::from_static("camera=(), geolocation=(), microphone=()"),
        ))
        // Correlation IDs: honour an upstream x-request-id (CloudFront issues
        // one) or mint a UUID, and echo it back — so a user-reported timestamp
        // maps to exactly one log line across API and access logs.
        .layer(tower_http::request_id::PropagateRequestIdLayer::x_request_id())
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &axum::extract::Request| {
                    let request_id = request
                        .extensions()
                        .get::<tower_http::request_id::RequestId>()
                        .and_then(|id| id.header_value().to_str().ok())
                        .unwrap_or("-");
                    tracing::info_span!(
                        "http_request",
                        request_id = %request_id,
                        method = %request.method(),
                        uri = %request.uri().path(),
                    )
                })
                .on_response(
                    |response: &axum::response::Response,
                     latency: std::time::Duration,
                     _span: &tracing::Span| {
                        tracing::info!(
                            status = %response.status(),
                            latency_ms = latency.as_millis() as u64,
                            "request completed"
                        )
                    },
                ),
        )
        .layer(tower_http::request_id::SetRequestIdLayer::x_request_id(
            tower_http::request_id::MakeRequestUuid,
        ))
        .layer(axum::Extension(JwtSecret(config.jwt_secret.clone())))
        // Gzip-compress eligible responses (large JSON lists, CSV/report exports),
        // skipping `Cache-Control: no-store` responses (e.g. `/api/auth/*`) to mitigate
        // BREACH compression side-channels (L-10).
        .layer(routes::compression_layer());

    if config
        .frontend_url
        .to_ascii_lowercase()
        .starts_with("https://")
    {
        app = app.layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("strict-transport-security"),
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        ));
    }

    let background_workers = workers::spawn_all(&pool, &mailer, &push, &shutdown_rx);

    tracing::info!("Starting server on {}", addr);

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(shutdown_tx.clone()))
    .await
    .context("API server stopped unexpectedly")?;

    // Release the background loops so they stop between ticks instead of
    // dying mid-query when the runtime drops.
    let _ = shutdown_tx.send(true);
    background_workers.shutdown().await;
    services::job_service::wait_for_in_flight(std::time::Duration::from_secs(20)).await;

    tracing::info!("Shutting down — closing database pool...");
    pool.close().await;
    tracing::info!("Shutdown complete");

    Ok(())
}

async fn bind_api_listener(addr: SocketAddr) -> anyhow::Result<TcpListener> {
    match TcpListener::bind(addr).await {
        Ok(listener) => Ok(listener),
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            Err(anyhow::Error::new(error).context(format!(
                "cannot start API server on {addr}: port {} is already in use; stop the existing process or set SERVER_PORT to a free port",
                addr.port()
            )))
        }
        Err(error) => {
            Err(anyhow::Error::new(error).context(format!("failed to bind API server to {addr}")))
        }
    }
}

async fn shutdown_signal(shutdown_tx: tokio::sync::watch::Sender<bool>) {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => tracing::info!("Received SIGINT"),
        _ = terminate => tracing::info!("Received SIGTERM"),
    }
    let _ = shutdown_tx.send(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bind_api_listener_explains_address_conflicts() {
        let occupied_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let occupied_addr = occupied_listener.local_addr().unwrap();

        let error = bind_api_listener(occupied_addr).await.unwrap_err();
        let message = format!("{error:#}");

        assert!(message.contains(&occupied_addr.to_string()));
        assert!(message.contains("already in use"));
        assert!(message.contains("SERVER_PORT"));
    }
}
