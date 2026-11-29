use std::env;
use std::process;

use aws_lc_rs::agreement::{ECDH_P256, EphemeralPrivateKey};
use aws_lc_rs::rand::SystemRandom;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration as ChronoDuration, Utc};
use payroll_system::core::auth::{AuthUser, Claims, JWT_AUDIENCE, JWT_ISSUER};
use payroll_system::core::crypto::hex_encode;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

/// Fixed UUIDv5 namespace for deterministic idempotent scenario keys.
pub(super) const SEED_NAMESPACE: Uuid = Uuid::from_bytes([
    0x74, 0x19, 0x62, 0x41, 0x9b, 0x5c, 0x4d, 0x8e, 0xa1, 0x22, 0x90, 0x0f, 0x53, 0xc8, 0x20, 0x26,
]);

pub(super) const SEED_PASSWORD_PLAIN: &str = "SeedPass!2026";

pub(super) const SEEDED_COMPANY_NAMES: &[&str] = &[
    "Aurelia Tech Sdn Bhd",
    "Selatan Manufacturing Sdn Bhd",
    "Merlion Digital Pte Ltd",
];

pub(super) const SEEDED_EMAIL_DOMAINS: &[&str] = &[
    "%@aureliatech.test",
    "%@selatanmfg.test",
    "%@merliondigital.test",
    "%@payrollmy.test",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scale {
    Standard,
    Perf,
}

pub(super) struct CliOpts {
    pub(super) reset: bool,
    pub(super) purge_test_junk: bool,
    pub(super) scale: Scale,
}

pub(super) fn parse_args() -> Result<CliOpts, String> {
    let mut opts = CliOpts {
        reset: false,
        purge_test_junk: false,
        scale: Scale::Standard,
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--reset" => opts.reset = true,
            "--purge-test-junk" => opts.purge_test_junk = true,
            "--scale=standard" => opts.scale = Scale::Standard,
            "--scale=perf" => opts.scale = Scale::Perf,
            "--scale" => match args.next().as_deref() {
                Some("standard") => opts.scale = Scale::Standard,
                Some("perf") => opts.scale = Scale::Perf,
                other => return Err(format!("invalid --scale value: {:?}", other)),
            },
            "-h" | "--help" => {
                println!(
                    "Usage: seed_scenarios [--reset] [--purge-test-junk] [--scale=standard|perf]"
                );
                process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(opts)
}

pub(super) fn det_id(key: &str) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(SEED_NAMESPACE.as_bytes());
    hasher.update(key.as_bytes());
    let hash = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub(super) fn backup_code_lookup_hash(
    encryption_key: &str,
    user_id: Uuid,
    normalized_code: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"totp-backup-lookup-v1:");
    hasher.update(encryption_key.as_bytes());
    hasher.update(b":");
    hasher.update(user_id.to_string().as_bytes());
    hasher.update(b":");
    hasher.update(normalized_code.as_bytes());
    hex_encode(&hasher.finalize())
}

pub(super) fn enforce_non_production_guards(database_url: &str) -> Result<(), String> {
    for var in ["APP_ENV", "RUST_ENV", "ENVIRONMENT"] {
        if let Ok(val) = env::var(var) {
            let norm = val.trim().to_ascii_lowercase();
            if norm == "production" || norm == "prod" {
                return Err(format!(
                    "Refusing to seed: {var}={val:?} indicates a production environment."
                ));
            }
        }
    }

    let parsed = Url::parse(database_url)
        .map_err(|e| format!("Invalid DATABASE_URL (details redacted): {e}"))?;
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    let is_local = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
    let allow_override = env::var("ALLOW_DEV_SEED")
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if let Ok(frontend_url) = env::var("FRONTEND_URL") {
        let trimmed_frontend = frontend_url.trim();
        if let Ok(parsed_frontend) = Url::parse(trimmed_frontend) {
            let fhost = parsed_frontend
                .host_str()
                .unwrap_or("")
                .trim_matches(|c| c == '[' || c == ']')
                .to_ascii_lowercase();
            let frontend_local = matches!(fhost.as_str(), "127.0.0.1" | "localhost" | "::1");
            if parsed_frontend.scheme().eq_ignore_ascii_case("https")
                && !frontend_local
                && !allow_override
            {
                return Err(format!(
                    "Refusing to seed: FRONTEND_URL points to non-local HTTPS origin '{fhost}'."
                ));
            }
        }
    }

    if !is_local && !allow_override {
        return Err(format!(
            "Refusing to seed non-local database host '{host}'. Set ALLOW_DEV_SEED=true only on isolated non-production environments."
        ));
    }
    Ok(())
}

pub(super) fn auth_for(
    user_id: Uuid,
    company_id: Option<Uuid>,
    email: &str,
    roles: &[&str],
) -> AuthUser {
    AuthUser(
        Claims {
            sub: user_id,
            email: email.to_string(),
            roles: roles.iter().map(|r| (*r).to_string()).collect(),
            company_id,
            employee_id: None,
            sid: det_id(&format!("claim-sid:{user_id}")),
            exp: (Utc::now() + ChronoDuration::hours(8)).timestamp(),
            iat: Utc::now().timestamp(),
            iss: JWT_ISSUER.into(),
            aud: JWT_AUDIENCE.into(),
        },
        Vec::new(),
    )
}

pub(super) fn synthetic_p256dh_and_auth(seed_idx: u8) -> (String, String) {
    let rng = SystemRandom::new();
    let priv_key = EphemeralPrivateKey::generate(&ECDH_P256, &rng).expect("generate P-256 keypair");
    let pub_bytes = priv_key.compute_public_key().expect("compute public key");
    let mut auth = [0u8; 16];
    for (i, byte) in auth.iter_mut().enumerate() {
        *byte = seed_idx
            .wrapping_mul(31)
            .wrapping_add(i as u8)
            .wrapping_add(7);
    }
    (
        URL_SAFE_NO_PAD.encode(pub_bytes.as_ref()),
        URL_SAFE_NO_PAD.encode(auth),
    )
}
