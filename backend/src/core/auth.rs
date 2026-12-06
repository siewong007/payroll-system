use std::sync::{LazyLock, OnceLock};

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{
    app_state::AppState,
    error::{AppError, AppResult},
    permission,
};
use crate::repositories::reads::auth as auth_reads;

/// Registered `iss`/`aud` claim values. Validating these on decode rejects
/// tokens minted for a different service or audience even if they were signed
/// with the same secret.
pub const JWT_ISSUER: &str = "payroll-system";
pub const JWT_AUDIENCE: &str = "payroll-system-api";

static JWT_VALIDATION: LazyLock<Validation> = LazyLock::new(|| {
    let mut validation = Validation::default(); // HS256 + exp validation
    validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    validation.set_issuer(&[JWT_ISSUER]);
    validation.set_audience(&[JWT_AUDIENCE]);
    validation
});

static MFA_PENDING_VALIDATION: LazyLock<Validation> = LazyLock::new(|| {
    let mut validation = Validation::default();
    validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    validation.set_issuer(&[MFA_PENDING_ISSUER]);
    validation.set_audience(&[MFA_PENDING_AUDIENCE]);
    validation
});

static PRIMARY_DECODING_KEY: OnceLock<(String, DecodingKey)> = OnceLock::new();
static PRIMARY_ENCODING_KEY: OnceLock<(String, EncodingKey)> = OnceLock::new();

fn with_encoding_key<T>(
    secret: &str,
    key_err_prefix: &str,
    op: impl FnOnce(&EncodingKey) -> AppResult<T>,
) -> AppResult<T> {
    if let Some((cached_secret, cached_key)) = PRIMARY_ENCODING_KEY.get()
        && cached_secret == secret
    {
        return op(cached_key);
    }
    let key = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("{key_err_prefix}: {e}")))?;
    if PRIMARY_ENCODING_KEY.get().is_none() {
        let _ = PRIMARY_ENCODING_KEY.set((secret.to_string(), key));
        if let Some((cached_secret, cached_key)) = PRIMARY_ENCODING_KEY.get()
            && cached_secret == secret
        {
            return op(cached_key);
        }
        let fallback = EncodingKey::from_secret(secret.as_bytes())
            .map_err(|e| AppError::Internal(format!("{key_err_prefix}: {e}")))?;
        return op(&fallback);
    }
    op(&key)
}

fn with_decoding_key<T>(
    secret: &str,
    key_err_prefix: &str,
    op: impl FnOnce(&DecodingKey) -> AppResult<T>,
) -> AppResult<T> {
    if let Some((cached_secret, cached_key)) = PRIMARY_DECODING_KEY.get()
        && cached_secret == secret
    {
        return op(cached_key);
    }
    let key = DecodingKey::from_secret(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("{key_err_prefix}: {e}")))?;
    if PRIMARY_DECODING_KEY.get().is_none() {
        let _ = PRIMARY_DECODING_KEY.set((secret.to_string(), key));
        if let Some((cached_secret, cached_key)) = PRIMARY_DECODING_KEY.get()
            && cached_secret == secret
        {
            return op(cached_key);
        }
        let fallback = DecodingKey::from_secret(secret.as_bytes())
            .map_err(|e| AppError::Internal(format!("{key_err_prefix}: {e}")))?;
        return op(&fallback);
    }
    op(&key)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub sub: Uuid, // user ID
    pub email: String,
    pub roles: Vec<String>,
    pub company_id: Option<Uuid>,
    pub employee_id: Option<Uuid>,
    pub sid: Uuid,
    pub exp: i64,
    pub iat: i64,
    pub iss: String,
    pub aud: String,
}

#[allow(clippy::too_many_arguments)]
pub fn create_token(
    user_id: Uuid,
    email: &str,
    roles: &[String],
    company_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    session_id: Uuid,
    secret: &str,
    expiry_hours: i64,
) -> AppResult<String> {
    let exp = (OffsetDateTime::now_utc() + Duration::hours(expiry_hours)).unix_timestamp();
    create_token_with_exp(
        user_id,
        email,
        roles,
        company_id,
        employee_id,
        session_id,
        secret,
        exp,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn create_token_with_exp(
    user_id: Uuid,
    email: &str,
    roles: &[String],
    company_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    session_id: Uuid,
    secret: &str,
    exp: i64,
) -> AppResult<String> {
    let now = OffsetDateTime::now_utc();
    let claims = Claims {
        sub: user_id,
        email: email.to_string(),
        roles: normalized_roles(roles),
        company_id,
        employee_id,
        sid: session_id,
        exp,
        iat: now.unix_timestamp(),
        iss: JWT_ISSUER.to_string(),
        aud: JWT_AUDIENCE.to_string(),
    };

    with_encoding_key(secret, "Failed to create token key", |encoding_key| {
        encode(&Header::default(), &claims, encoding_key)
            .map_err(|e| AppError::Internal(format!("Failed to create token: {}", e)))
    })
}

fn normalized_roles(roles: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for role in roles {
        if !normalized.iter().any(|existing| existing == role) {
            normalized.push(role.clone());
        }
    }
    normalized
}

pub fn verify_token(token: &str, secret: &str) -> AppResult<Claims> {
    with_decoding_key(secret, "Invalid JWT decoding key", |decoding_key| {
        decode::<Claims>(token, decoding_key, &JWT_VALIDATION)
            .map(|data| data.claims)
            .map_err(|e| AppError::SessionInvalid(format!("Invalid token: {}", e)))
    })
}

/// Registered `iss`/`aud` for the short-lived token issued between primary
/// auth (password/passkey/Google) and completing a TOTP 2FA challenge. The
/// distinct issuer/audience — checked by `verify_mfa_pending_token`, never by
/// `verify_token`/`AuthUser` — means this token structurally cannot be used
/// as a bearer token anywhere else in the API.
pub const MFA_PENDING_ISSUER: &str = "payroll-system-mfa-pending";
pub const MFA_PENDING_AUDIENCE: &str = "payroll-system-mfa";
pub const MFA_PENDING_EXPIRY_MINUTES: i64 = 5;

#[derive(Debug, Serialize, Deserialize, Clone)]
struct MfaPendingClaims {
    sub: Uuid,
    jti: Uuid,
    exp: i64,
    iat: i64,
    iss: String,
    aud: String,
}

pub fn create_mfa_pending_token(user_id: Uuid, secret: &str) -> AppResult<(String, Uuid)> {
    let now = OffsetDateTime::now_utc();
    let jti = Uuid::new_v4();
    let claims = MfaPendingClaims {
        sub: user_id,
        jti,
        exp: (now + Duration::minutes(MFA_PENDING_EXPIRY_MINUTES)).unix_timestamp(),
        iat: now.unix_timestamp(),
        iss: MFA_PENDING_ISSUER.to_string(),
        aud: MFA_PENDING_AUDIENCE.to_string(),
    };

    let token = with_encoding_key(secret, "Failed to create MFA token key", |encoding_key| {
        encode(&Header::default(), &claims, encoding_key)
            .map_err(|e| AppError::Internal(format!("Failed to create MFA token: {}", e)))
    })?;
    Ok((token, jti))
}

/// Verifies an MFA-pending token and returns `(user_id, jti)`.
pub fn verify_mfa_pending_token(token: &str, secret: &str) -> AppResult<(Uuid, Uuid)> {
    with_decoding_key(secret, "Invalid MFA decoding key", |decoding_key| {
        decode::<MfaPendingClaims>(token, decoding_key, &MFA_PENDING_VALIDATION)
            .map(|data| (data.claims.sub, data.claims.jti))
            .map_err(|e| AppError::Unauthorized(format!("Invalid or expired MFA token: {}", e)))
    })
}

/// Extractor for authenticated user claims from JWT.
///
/// The second field holds permissions granted by group membership in the
/// active company, resolved per request rather than baked into the token: a
/// group edit must take effect immediately, and a JWT lives long enough that
/// revoking access through it would be a lie. It stays a tuple struct so the
/// ~100 existing `auth.0.…` call sites keep working.
#[derive(Debug, Clone)]
pub struct AuthUser(pub Claims, pub Vec<Permission>);

pub use super::permission::Permission;

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| AppError::SessionInvalid("Missing authorization header".to_string()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::SessionInvalid("Invalid authorization format".to_string()))?;

        let secret = parts
            .extensions
            .get::<JwtSecret>()
            .ok_or_else(|| AppError::Internal("JWT secret not configured".to_string()))?;

        let mut claims = verify_token(token, &secret.0)?;
        let ctx = auth_reads::resolve_request_context(
            &state.pool,
            claims.sub,
            claims.sid,
            claims.company_id,
        )
        .await?;

        if !ctx.user_active {
            return Err(AppError::SessionInvalid(
                "User account is no longer active".into(),
            ));
        }
        if ctx.employee_id != claims.employee_id {
            return Err(AppError::SessionInvalid(
                "Employee profile linkage has changed; please sign in again".into(),
            ));
        }
        if ctx.employee_id.is_some() && !matches!(ctx.employee_active, Some(true)) {
            return Err(AppError::SessionInvalid(
                "Employee account has been deleted".into(),
            ));
        }
        if !ctx.session_active {
            return Err(AppError::SessionInvalid(
                "Session has expired or was revoked".into(),
            ));
        }
        if claims.company_id.is_some() && !ctx.company_member {
            return Err(AppError::SessionInvalid(
                "Session company access has been revoked".into(),
            ));
        }

        // Hydrate live DB identity/roles on every request so role or email edits
        // take effect immediately rather than trusting stale JWT claims.
        if let Some(live_roles) = ctx.roles {
            claims.roles = normalized_roles(&live_roles);
        }
        if let Some(live_email) = ctx.email {
            claims.email = live_email;
        }
        claims.employee_id = ctx.employee_id;
        if ctx.must_change_password {
            let path = parts.uri.path();
            let allowed = matches!(
                path,
                "/api/auth/me"
                    | "/api/auth/change-password"
                    | "/api/auth/logout"
                    | "/auth/me"
                    | "/auth/change-password"
                    | "/auth/logout"
            );
            if !allowed {
                return Err(AppError::Forbidden(
                    "Password change required before accessing this resource".into(),
                ));
            }
        }

        // Group grants are scoped to the active company, so a user with access
        // to several companies does not carry one company's groups into
        // another. Skipped entirely when there is no company context — there is
        // nothing a group could be scoped to.
        let group_permissions = if claims.company_id.is_some() {
            crate::core::permission::filter_group_permissions_for_roles(
                &claims.roles,
                &ctx.group_permissions,
            )
        } else {
            Vec::new()
        };

        Ok(AuthUser(claims, group_permissions))
    }
}

impl AuthUser {
    pub fn roles(&self) -> Vec<&str> {
        self.0.roles.iter().map(String::as_str).collect()
    }

    pub fn has_any_role(&self, roles: &[&str]) -> bool {
        self.0
            .roles
            .iter()
            .any(|role| roles.contains(&role.as_str()))
    }

    pub fn is_super_admin(&self) -> bool {
        self.has_any_role(&["super_admin"])
    }

    /// Returns the active company ID or rejects users without company context.
    pub fn company_id(&self) -> AppResult<Uuid> {
        self.0
            .company_id
            .ok_or_else(|| AppError::Forbidden("No company assigned".into()))
    }

    /// Returns the linked employee ID or rejects users without an employee profile.
    pub fn employee_id(&self) -> AppResult<Uuid> {
        self.0
            .employee_id
            .ok_or_else(|| AppError::Forbidden("No employee profile linked".into()))
    }

    /// Returns true if the role can access payroll and statutory data. Used by
    /// read paths that redact figures rather than refusing the request
    /// outright (the dashboard summary, report projections).
    pub fn is_payroll_privileged(&self) -> bool {
        self.can(Permission::ViewPayroll)
    }

    /// The caller's effective permissions — every role held, unioned with the
    /// grants of every group they belong to in the active company.
    pub fn permissions(&self) -> Vec<Permission> {
        let mut effective: Vec<Permission> = Vec::new();
        for role in &self.0.roles {
            for permission in permission::role_permissions(role) {
                if !effective.contains(permission) {
                    effective.push(*permission);
                }
            }
        }
        for permission in &self.1 {
            if !effective.contains(permission) {
                effective.push(*permission);
            }
        }
        effective
    }

    /// Whether the caller may perform `permission`.
    ///
    /// This is the only authorization predicate in the codebase. It replaced
    /// sixteen role allow-lists that had drifted apart; see
    /// [`crate::core::permission`] for the table it consults.
    ///
    /// Roles and groups are additive. Groups can only add, never subtract, so
    /// no ordering between the two sources can change the answer.
    pub fn can(&self, permission: Permission) -> bool {
        permission::roles_grant(&self.0.roles, permission) || self.1.contains(&permission)
    }

    /// Rejects the request unless the caller holds `permission`.
    pub fn require_permission(&self, permission: Permission) -> AppResult<()> {
        if !self.can(permission) {
            // Naming the capability makes a 403 diagnosable without reading
            // the handler; it reveals nothing the matrix endpoint does not.
            return Err(AppError::Forbidden(format!(
                "Not authorized: {} required",
                permission.label().to_lowercase()
            )));
        }
        Ok(())
    }

    /// Rejects the request unless the caller holds `permission`, returning the
    /// active company on success. Nearly every handler needs both, and pairing
    /// them means a permission check cannot be written without also scoping the
    /// query to a tenant.
    pub fn authorize(&self, permission: Permission) -> AppResult<Uuid> {
        self.require_permission(permission)?;
        self.company_id()
    }

    /// As [`Self::authorize`], additionally returning the acting user id for
    /// handlers that record `created_by` / `updated_by` or write an audit row.
    pub fn authorize_actor(&self, permission: Permission) -> AppResult<(Uuid, Uuid)> {
        let company_id = self.authorize(permission)?;
        Ok((self.0.sub, company_id))
    }
}

#[derive(Clone)]
pub struct JwtSecret(pub String);
