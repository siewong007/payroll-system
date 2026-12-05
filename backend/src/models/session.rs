use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserSession {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
    pub created_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct UserSessionResponse {
    pub id: Uuid,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub last_seen_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    pub current: bool,
}

impl UserSessionResponse {
    pub fn from_session(session: UserSession, current_session_id: Uuid) -> Self {
        Self {
            id: session.id,
            user_agent: session.user_agent,
            ip_address: session.ip_address,
            created_at: session.created_at,
            last_seen_at: session.last_seen_at,
            expires_at: session.expires_at,
            current: session.id == current_session_id,
        }
    }
}

// ─── Password Reset ───

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PasswordResetRequest {
    pub id: Uuid,
    pub user_id: Uuid,
    pub status: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub requested_at: OffsetDateTime,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub reset_token_hash: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reset_token_expires_at: Option<OffsetDateTime>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
}

// ─── Request/Response DTOs ───

#[derive(Serialize)]
pub struct LoginResponseWithRefresh {
    pub token: String,
    pub refresh_token: String,
    pub user: super::user::UserResponse,
}

impl std::fmt::Debug for LoginResponseWithRefresh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginResponseWithRefresh")
            .field("token", &"***")
            .field("refresh_token", &"***")
            .field("user", &self.user.id)
            .finish()
    }
}

/// Result of a primary authentication step (password, passkey, or Google
/// OAuth). When the account has TOTP 2FA enabled, no JWT is issued yet —
/// callers must complete the second factor via `/auth/2fa/verify` before a
/// real session is minted.
pub enum LoginOutcome {
    Session(LoginResponseWithRefresh),
    MfaRequired { mfa_token: String },
}

impl std::fmt::Debug for LoginOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Session(s) => f.debug_tuple("Session").field(&s.user.id).finish(),
            Self::MfaRequired { .. } => f
                .debug_struct("MfaRequired")
                .field("mfa_token", &"***")
                .finish(),
        }
    }
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct ForgotPasswordRequest {
    #[validate(email(message = "must be a valid email address"))]
    pub email: String,
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

#[derive(Deserialize, validator::Validate)]
pub struct ResetPasswordRequest {
    #[validate(length(min = 1, message = "token is required"))]
    pub token: String,
    #[validate(length(min = 8, max = 72, message = "must be between 8 and 72 characters"))]
    pub new_password: String,
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

impl std::fmt::Debug for ResetPasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResetPasswordRequest")
            .field("token", &"***")
            .field("new_password", &"***")
            .finish()
    }
}

#[derive(Deserialize, validator::Validate)]
pub struct ValidateResetTokenRequest {
    #[validate(length(min = 1, message = "Token is required"))]
    pub token: String,
}

impl std::fmt::Debug for ValidateResetTokenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ValidateResetTokenRequest")
            .field("token", &"***")
            .finish()
    }
}
