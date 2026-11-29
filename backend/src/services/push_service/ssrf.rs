use std::net::{IpAddr, SocketAddr};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use url::Url;

use crate::core::error::{AppError, AppResult};
use crate::core::http_client::is_blocked_ip;

pub(super) const MAX_ENDPOINT_LEN: usize = 2048;

/// Hosts that browsers actually hand out as Web Push endpoints. A subscription
/// endpoint is a URL the client supplies and the server later POSTs to, so
/// anything outside the real push services is refused outright: that closes the
/// request-forgery class without relying on the address checks alone. Matched
/// as the exact host or any subdomain of it.
///
/// - FCM: Chrome, Edge (Chromium), Opera, Samsung Internet, Brave.
/// - Mozilla autopush: Firefox (`updates.push.services.mozilla.com`).
/// - Apple: Safari / iOS home-screen apps (`web.push.apple.com`).
/// - WNS: legacy Edge on Windows (`*.notify.windows.com`).
pub(super) const ALLOWED_PUSH_HOSTS: &[&str] = &[
    "fcm.googleapis.com",
    "android.googleapis.com",
    "push.services.mozilla.com",
    "push.apple.com",
    "notify.windows.com",
];

pub(super) fn is_allowed_push_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ALLOWED_PUSH_HOSTS.iter().any(|allowed| {
        host == *allowed
            || host
                .strip_suffix(allowed)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

/// DNS resolver for the push client that drops every non-public address before
/// the connector sees it.
///
/// Checking addresses in a separate `lookup_host` and then letting reqwest
/// resolve the name again leaves a rebinding window: the second answer can be
/// internal. Doing the vetting *inside* the resolver means the addresses that
/// were checked are the only ones that can be dialed.
pub(super) struct PublicOnlyResolver;

impl reqwest::dns::Resolve for PublicOnlyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            // Port 0: reqwest substitutes the URL's port on the returned addrs.
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if addrs.is_empty() {
                return Err("push endpoint resolved to no addresses".into());
            }
            if addrs.iter().any(|addr| is_blocked_ip(addr.ip())) {
                return Err("push endpoint resolved to a non-public address".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

pub(super) fn decode_b64url(raw: &str) -> Result<Vec<u8>, String> {
    let trimmed = raw.trim().trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .map_err(|_| "invalid base64url encoding".to_string())
}

/// Validates a browser PushSubscription (`endpoint`, `p256dh`, `auth`) before
/// storing or sending. Rejects non-HTTPS endpoints, embedded credentials, raw IP
/// hosts, non-443 ports, hosts outside [`ALLOWED_PUSH_HOSTS`], and malformed
/// P-256 / auth keys.
pub fn validate_push_subscription(
    endpoint: &str,
    p256dh: &str,
    auth: &str,
) -> AppResult<(String, String, String)> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() || endpoint.len() > MAX_ENDPOINT_LEN {
        return Err(AppError::BadRequest(
            "Push subscription endpoint is invalid".into(),
        ));
    }

    let parsed = Url::parse(endpoint)
        .map_err(|_| AppError::BadRequest("Push subscription endpoint is invalid".into()))?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !matches!(parsed.port(), None | Some(443))
    {
        return Err(AppError::BadRequest(
            "Push subscription endpoint must use standard HTTPS".into(),
        ));
    }

    let Some(host) = parsed.host_str() else {
        return Err(AppError::BadRequest(
            "Push subscription endpoint must include a host".into(),
        ));
    };
    let host_lower = host.to_ascii_lowercase();
    if host.parse::<IpAddr>().is_ok()
        || host_lower.starts_with('[')
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err(AppError::BadRequest(
            "Push subscription endpoint host is not allowed".into(),
        ));
    }
    if !is_allowed_push_host(&host_lower) {
        return Err(AppError::BadRequest(
            "Push subscription endpoint is not a recognised push service".into(),
        ));
    }

    let ua_pub = decode_b64url(p256dh)
        .map_err(|_| AppError::BadRequest("Invalid push p256dh key".into()))?;
    if ua_pub.len() != 65 || ua_pub[0] != 0x04 {
        return Err(AppError::BadRequest(
            "Push p256dh key must be a 65-byte uncompressed P-256 point".into(),
        ));
    }

    let auth_bytes =
        decode_b64url(auth).map_err(|_| AppError::BadRequest("Invalid push auth secret".into()))?;
    if auth_bytes.len() != 16 {
        return Err(AppError::BadRequest(
            "Push auth secret must be 16 bytes".into(),
        ));
    }

    Ok((
        parsed.to_string(),
        URL_SAFE_NO_PAD.encode(&ua_pub),
        URL_SAFE_NO_PAD.encode(&auth_bytes),
    ))
}

/// Pre-flight policy for a stored endpoint. The address check itself happens in
/// [`PublicOnlyResolver`] at connect time; this re-applies the string-level rules
/// so rows stored before the host allow-list existed cannot be dialed either.
pub(super) fn ensure_endpoint_safe_to_dial(
    parsed: &Url,
    allow_test_http: bool,
) -> Result<(), String> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Endpoint must not contain userinfo".into());
    }
    if allow_test_http && parsed.scheme() == "http" {
        return Ok(());
    }
    if parsed.scheme() != "https" || !matches!(parsed.port(), None | Some(443)) {
        return Err("Endpoint must use standard HTTPS".into());
    }
    let host = parsed.host_str().ok_or("Endpoint host missing")?;
    if host.parse::<IpAddr>().is_ok() || host.starts_with('[') {
        return Err("Raw IP endpoints are blocked".into());
    }
    if !is_allowed_push_host(host) {
        return Err("Endpoint is not a recognised push service".into());
    }
    Ok(())
}
