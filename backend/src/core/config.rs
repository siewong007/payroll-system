use std::env;
use std::sync::LazyLock;

fn resolve_build_revision(runtime: Option<&str>, compile_time: Option<&str>) -> String {
    runtime
        .map(str::trim)
        .filter(|sha| !sha.is_empty())
        .or_else(|| compile_time.map(str::trim).filter(|sha| !sha.is_empty()))
        .unwrap_or("dev")
        .to_string()
}

/// Git commit SHA injected at runtime (`APP_BUILD_SHA` env in Docker Stage 3)
/// or compile time (`option_env!("APP_BUILD_SHA")`), falling back to `"dev"`.
pub static BUILD_REVISION: LazyLock<String> = LazyLock::new(|| {
    let runtime = env::var("APP_BUILD_SHA").ok();
    resolve_build_revision(runtime.as_deref(), option_env!("APP_BUILD_SHA"))
});

/// Package version from `Cargo.toml`.
pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub jwt_secret: String,
    /// Dedicated AES key material for encrypting TOTP secrets at rest.
    /// Deliberately separate from `jwt_secret` so rotating the JWT secret
    /// after a leak cannot lock every 2FA user out of their own accounts.
    pub totp_encryption_key: String,
    pub jwt_expiry_hours: i64,
    pub server_host: String,
    pub server_port: u16,
    pub frontend_url: String,
    /// The API's externally reachable origin, when it differs from the
    /// frontend's. Empty means same-origin (local dev, where Vite proxies
    /// /api). Split-origin deploys set this so Google's callback lands on
    /// the Axum host rather than the static site.
    pub api_public_url: String,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    // WebAuthn
    pub webauthn_rp_id: String,
    pub webauthn_rp_origin: String,
    // SMTP
    pub smtp_host: Option<String>,
    pub smtp_port: Option<u16>,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub smtp_from_email: Option<String>,
    pub smtp_from_name: Option<String>,
    /// Whether forwarded headers may be trusted for rate-limiting keys and
    /// client IP resolution. Enable only when a trusted proxy (e.g. Caddy /
    /// Cloudflare / ALB) is the sole path to the API.
    pub trust_proxy_headers: bool,
    /// Optional single HTTP header name to read client IP from when
    /// `trust_proxy_headers` is true (e.g. `cf-connecting-ip`).
    pub client_ip_header: Option<String>,
    /// Cloudflare Turnstile secret. Unset = verification skipped on every
    /// protected endpoint (local dev, CI). Set in production only.
    pub turnstile_secret_key: Option<String>,
    /// Operator escape hatch allowing production startup without Turnstile.
    /// Defaults to false so production deployments fail closed when
    /// `TURNSTILE_SECRET_KEY` is missing.
    pub allow_unconfigured_turnstile: bool,
    /// Operator-trusted verify endpoint; overridden only by tests pointing
    /// at an in-process stub. Never tenant-supplied, so no SSRF policy applies.
    pub turnstile_verify_url: String,
    // Web Push (VAPID)
    pub vapid_public_key: Option<String>,
    pub vapid_private_key: Option<String>,
    pub vapid_subject: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self {
            database_url: env::var("DATABASE_URL").expect("DATABASE_URL must be set"),
            jwt_secret: env::var("JWT_SECRET").expect("JWT_SECRET must be set"),
            totp_encryption_key: env::var("TOTP_ENCRYPTION_KEY")
                .expect("TOTP_ENCRYPTION_KEY must be set"),
            jwt_expiry_hours: env::var("JWT_EXPIRY_HOURS")
                .unwrap_or_else(|_| "1".to_string())
                .parse()
                .expect("JWT_EXPIRY_HOURS must be a number"),
            server_host: env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            server_port: env::var("SERVER_PORT")
                .unwrap_or_else(|_| "8080".to_string())
                .parse()
                .expect("SERVER_PORT must be a number"),
            frontend_url: env::var("FRONTEND_URL")
                .unwrap_or_else(|_| "http://localhost:5173".to_string())
                .trim()
                .trim_end_matches('/')
                .to_string(),
            webauthn_rp_id: env::var("WEBAUTHN_RP_ID").unwrap_or_else(|_| "localhost".to_string()),
            webauthn_rp_origin: env::var("WEBAUTHN_RP_ORIGIN")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
            api_public_url: env::var("API_PUBLIC_URL").unwrap_or_default(),
            google_client_id: env::var("GOOGLE_CLIENT_ID").ok().filter(|v| !v.is_empty()),
            google_client_secret: env::var("GOOGLE_CLIENT_SECRET")
                .ok()
                .filter(|v| !v.is_empty()),
            smtp_host: env::var("SMTP_HOST").ok().filter(|v| !v.is_empty()),
            smtp_port: env::var("SMTP_PORT").ok().and_then(|p| p.parse().ok()),
            smtp_username: env::var("SMTP_USERNAME").ok().filter(|v| !v.is_empty()),
            smtp_password: env::var("SMTP_PASSWORD").ok().filter(|v| !v.is_empty()),
            smtp_from_email: env::var("SMTP_FROM_EMAIL").ok().filter(|v| !v.is_empty()),
            smtp_from_name: env::var("SMTP_FROM_NAME").ok().filter(|v| !v.is_empty()),
            // Defaults to false: believing a forwarded header on a directly
            // reachable API lets anyone bypass the login rate limiter.
            trust_proxy_headers: env::var("TRUST_PROXY_HEADERS")
                .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                .unwrap_or(false),
            client_ip_header: env::var("CLIENT_IP_HEADER")
                .ok()
                .map(|v| v.trim().to_ascii_lowercase())
                .filter(|v| !v.is_empty()),
            turnstile_secret_key: env::var("TURNSTILE_SECRET_KEY")
                .ok()
                .filter(|v| !v.is_empty()),
            allow_unconfigured_turnstile: env::var("ALLOW_UNCONFIGURED_TURNSTILE")
                .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                .unwrap_or(false),
            turnstile_verify_url: env::var("TURNSTILE_VERIFY_URL").unwrap_or_else(|_| {
                "https://challenges.cloudflare.com/turnstile/v0/siteverify".to_string()
            }),
            vapid_public_key: env::var("VAPID_PUBLIC_KEY")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty()),
            vapid_private_key: env::var("VAPID_PRIVATE_KEY")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty()),
            vapid_subject: env::var("VAPID_SUBJECT")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty()),
        }
    }

    pub fn google_oauth_enabled(&self) -> bool {
        // Empty strings count as absent: compose renders unset optional vars
        // as "", and a Some("") would advertise a login that cannot work.
        self.google_client_id
            .as_deref()
            .is_some_and(|v| !v.is_empty())
            && self
                .google_client_secret
                .as_deref()
                .is_some_and(|v| !v.is_empty())
    }

    /// Fail closed on weak or placeholder secrets when running with an HTTPS
    /// origin or explicit production environment.
    pub fn validate_production_secrets(&self) -> Result<(), String> {
        let is_prod = self
            .frontend_url
            .to_ascii_lowercase()
            .starts_with("https://")
            || std::env::var("RUST_ENV").as_deref() == Ok("production");
        if !is_prod {
            return Ok(());
        }

        const WEAK_PREFIXES: &[&str] = &[
            "change-me",
            "secret",
            "your-",
            "payroll_secret",
            "replace-with",
        ];
        let is_weak = |val: &str| {
            let lower = val.to_ascii_lowercase();
            val.len() < 32 || WEAK_PREFIXES.iter().any(|p| lower.starts_with(p))
        };

        if is_weak(&self.jwt_secret) {
            return Err(
                "JWT_SECRET must be at least 32 characters and not a placeholder in production"
                    .into(),
            );
        }
        if is_weak(&self.totp_encryption_key) {
            return Err(
                "TOTP_ENCRYPTION_KEY must be at least 32 characters and not a placeholder in production"
                    .into(),
            );
        }
        if self.jwt_secret == self.totp_encryption_key {
            return Err("TOTP_ENCRYPTION_KEY must differ from JWT_SECRET in production".into());
        }
        if let Some(ref header_name) = self.client_ip_header
            && axum::http::HeaderName::from_bytes(header_name.as_bytes()).is_err()
        {
            return Err(format!(
                "CLIENT_IP_HEADER '{header_name}' is not a valid HTTP header name"
            ));
        }
        if self
            .turnstile_secret_key
            .as_deref()
            .is_none_or(str::is_empty)
        {
            let frontend_host_is_local = url::Url::parse(&self.frontend_url)
                .ok()
                .and_then(|u| {
                    u.host_str().map(|h| {
                        matches!(
                            h.to_ascii_lowercase().as_str(),
                            "localhost" | "127.0.0.1" | "::1"
                        )
                    })
                })
                .unwrap_or(false);
            let require_turnstile = (self
                .frontend_url
                .to_ascii_lowercase()
                .starts_with("https://")
                && !frontend_host_is_local)
                || std::env::var("RUST_ENV").as_deref() == Ok("production");
            if require_turnstile && !self.allow_unconfigured_turnstile {
                return Err(
                    "TURNSTILE_SECRET_KEY must be set in production (or set ALLOW_UNCONFIGURED_TURNSTILE=true explicitly)"
                        .into(),
                );
            }
            tracing::warn!(
                "TURNSTILE_SECRET_KEY is unset in production; CAPTCHA verification on auth endpoints is disabled"
            );
        } else if self.turnstile_secret_key.as_deref()
            == Some("1x0000000000000000000000000000000AA")
        {
            return Err(
                "TURNSTILE_SECRET_KEY must not use Cloudflare's dummy test key in production"
                    .into(),
            );
        }
        Ok(())
    }

    /// The URI Google redirects the browser to after a *login* consent: an
    /// Axum route, so it must be reachable on the API's own origin.
    pub fn google_redirect_uri(&self) -> String {
        let base = if self.api_public_url.is_empty() {
            &self.frontend_url
        } else {
            &self.api_public_url
        };
        format!(
            "{}/api/auth/oauth2/google/callback",
            base.trim_end_matches('/')
        )
    }

    /// The URI Google redirects the browser to after a *linking* consent: a
    /// SPA route, which then POSTs the code with the user's JWT attached.
    pub fn google_link_redirect_uri(&self) -> String {
        format!("{}/oauth2/link", self.frontend_url.trim_end_matches('/'))
    }

    pub fn smtp_enabled(&self) -> bool {
        self.smtp_host.as_deref().is_some_and(|v| !v.is_empty())
            && self
                .smtp_from_email
                .as_deref()
                .is_some_and(|v| !v.is_empty())
    }

    pub fn resolved_vapid_subject(&self) -> Option<String> {
        if let Some(sub) = self
            .vapid_subject
            .as_deref()
            .map(str::trim)
            .filter(|v| v.starts_with("mailto:") || v.starts_with("https://"))
        {
            return Some(sub.to_string());
        }
        let frontend = self.frontend_url.trim().trim_end_matches('/');
        if frontend.starts_with("https://") {
            return Some(frontend.to_string());
        }
        None
    }

    pub fn web_push_enabled(&self) -> bool {
        self.vapid_public_key
            .as_deref()
            .is_some_and(|v| !v.is_empty())
            && self
                .vapid_private_key
                .as_deref()
                .is_some_and(|v| !v.is_empty())
            && self.resolved_vapid_subject().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, resolve_build_revision};

    fn config() -> AppConfig {
        AppConfig {
            database_url: "postgres://localhost/test".into(),
            jwt_secret: "test-secret".into(),
            totp_encryption_key: "test-totp-encryption-key".into(),
            jwt_expiry_hours: 1,
            server_host: "0.0.0.0".into(),
            server_port: 8080,
            frontend_url: "http://localhost:5173".into(),
            api_public_url: String::new(),
            google_client_id: None,
            google_client_secret: None,
            webauthn_rp_id: "localhost".into(),
            webauthn_rp_origin: "http://localhost:5173".into(),
            smtp_host: None,
            smtp_port: None,
            smtp_username: None,
            smtp_password: None,
            smtp_from_email: None,
            smtp_from_name: None,
            trust_proxy_headers: false,
            client_ip_header: None,
            turnstile_secret_key: None,
            allow_unconfigured_turnstile: false,
            turnstile_verify_url: "https://challenges.cloudflare.com/turnstile/v0/siteverify"
                .into(),
            vapid_public_key: None,
            vapid_private_key: None,
            vapid_subject: None,
        }
    }

    #[test]
    fn google_oauth_needs_both_halves_of_the_credential() {
        let mut cfg = config();
        assert!(!cfg.google_oauth_enabled());

        cfg.google_client_id = Some("client-id".into());
        // A client id with no secret cannot complete the code exchange, so the
        // feature must stay off rather than half-advertise itself.
        assert!(!cfg.google_oauth_enabled());

        cfg.google_client_secret = Some("client-secret".into());
        assert!(cfg.google_oauth_enabled());

        cfg.google_client_id = None;
        assert!(!cfg.google_oauth_enabled());
    }

    #[test]
    fn google_oauth_treats_empty_credentials_as_absent() {
        // Compose renders unset optional vars as "" — a Some("") must not
        // turn the feature on, or the button renders against a dead client id.
        let mut cfg = config();
        cfg.google_client_id = Some(String::new());
        cfg.google_client_secret = Some(String::new());
        assert!(!cfg.google_oauth_enabled());
    }

    #[test]
    fn google_login_callback_uri_targets_the_api_origin() {
        let mut cfg = config();
        // Split-origin deploy: the SPA is static on payrollmy.com, Axum lives
        // on api.payrollmy.com. The callback is an Axum route — aimed at the
        // frontend it never reaches the server.
        cfg.api_public_url = "https://api.payrollmy.com".into();
        cfg.frontend_url = "https://payrollmy.com".into();

        assert_eq!(
            cfg.google_redirect_uri(),
            "https://api.payrollmy.com/api/auth/oauth2/google/callback"
        );
    }

    #[test]
    fn google_login_callback_uri_falls_back_to_the_frontend_origin() {
        // Empty api_public_url = same-origin deploy (local dev, where Vite
        // proxies /api). One variable fewer to configure.
        let cfg = config();
        assert_eq!(
            cfg.google_redirect_uri(),
            "http://localhost:5173/api/auth/oauth2/google/callback"
        );
    }

    #[test]
    fn google_link_redirect_uri_targets_the_spa() {
        // Linking must land the browser back in the SPA so the page can POST
        // the code with the user's JWT — a different destination from the
        // login callback even when the origins are split.
        let mut cfg = config();
        cfg.api_public_url = "https://api.payrollmy.com".into();
        cfg.frontend_url = "https://payrollmy.com/".into();

        assert_eq!(
            cfg.google_link_redirect_uri(),
            "https://payrollmy.com/oauth2/link"
        );
    }

    #[test]
    fn smtp_needs_both_a_host_and_a_from_address() {
        let mut cfg = config();
        assert!(!cfg.smtp_enabled());

        cfg.smtp_host = Some("smtp.example.test".into());
        assert!(!cfg.smtp_enabled());

        cfg.smtp_from_email = Some("payroll@example.test".into());
        assert!(cfg.smtp_enabled());

        cfg.smtp_host = None;
        assert!(!cfg.smtp_enabled());
    }

    #[test]
    fn optional_credentials_do_not_gate_the_features() {
        // Username/password are optional (an open relay or IP-allowlisted MTA),
        // so they must not decide whether SMTP is considered configured.
        let mut cfg = config();
        cfg.smtp_host = Some("smtp.example.test".into());
        cfg.smtp_from_email = Some("payroll@example.test".into());

        assert!(cfg.smtp_enabled());
        assert!(cfg.smtp_username.is_none());
        assert!(cfg.smtp_password.is_none());
    }

    #[test]
    fn production_secrets_must_be_strong_and_distinct() {
        let mut cfg = config();
        cfg.frontend_url = "https://payrollmy.com".into();
        cfg.jwt_secret = "change-me-too-short".into();
        cfg.totp_encryption_key = "0123456789abcdef0123456789abcdef".into();
        cfg.turnstile_secret_key = Some("live-turnstile-secret-0123456789abcdef".into());
        assert!(cfg.validate_production_secrets().is_err());

        cfg.jwt_secret = "0123456789abcdef0123456789abcdef".into();
        assert!(cfg.validate_production_secrets().is_err()); // reused key

        cfg.jwt_secret = "fedcba9876543210fedcba9876543210".into();
        assert!(cfg.validate_production_secrets().is_ok());

        cfg.turnstile_secret_key = Some("1x0000000000000000000000000000000AA".into());
        assert!(cfg.validate_production_secrets().is_err());

        cfg.turnstile_secret_key = None;
        assert!(cfg.validate_production_secrets().is_err());
        cfg.allow_unconfigured_turnstile = true;
        assert!(cfg.validate_production_secrets().is_ok());
    }

    #[test]
    fn production_secrets_reject_env_example_placeholders() {
        let mut cfg = config();
        cfg.frontend_url = "https://payrollmy.com".into();
        cfg.jwt_secret = "replace-with-at-least-32-random-characters".into();
        cfg.totp_encryption_key = "0123456789abcdef0123456789abcdef".into();
        assert!(cfg.validate_production_secrets().is_err());

        cfg.jwt_secret = "fedcba9876543210fedcba9876543210".into();
        cfg.totp_encryption_key = "replace-with-a-different-at-least-32-random-characters".into();
        assert!(cfg.validate_production_secrets().is_err());
    }

    #[test]
    fn resolve_build_revision_prefers_runtime_and_falls_back_to_dev() {
        assert_eq!(
            resolve_build_revision(Some("  abc123  "), Some("compile456")),
            "abc123"
        );
        assert_eq!(
            resolve_build_revision(Some("   "), Some("compile456")),
            "compile456"
        );
        assert_eq!(resolve_build_revision(None, Some("  ")), "dev");
        assert_eq!(resolve_build_revision(None, None), "dev");
    }
}
