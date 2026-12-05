use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;
use validator::Validate;

use crate::core::permission::{Permission, role_permissions};

#[derive(Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub full_name: String,
    pub roles: Vec<String>,
    pub company_id: Option<Uuid>,
    pub employee_id: Option<Uuid>,
    pub is_active: Option<bool>,
    pub must_change_password: bool,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub last_login: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(skip_serializing)]
    pub failed_login_attempts: i32,
    #[serde(skip_serializing)]
    pub login_locked_until: Option<OffsetDateTime>,
    #[serde(skip_serializing)]
    pub step_up_failed_attempts: i32,
    #[serde(skip_serializing)]
    pub step_up_locked_until: Option<OffsetDateTime>,
}

impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("email", &crate::core::redact::email(&self.email))
            .field("password_hash", &"***")
            .field("roles", &self.roles)
            .field("company_id", &self.company_id)
            .field("employee_id", &self.employee_id)
            .field("is_active", &self.is_active)
            .finish()
    }
}

#[derive(Deserialize, Validate)]
pub struct LoginRequest {
    #[validate(email(message = "must be a valid email address"))]
    pub email: String,
    #[validate(length(
        min = 1,
        max = 72,
        message = "password must be between 1 and 72 characters"
    ))]
    pub password: String,
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("email", &crate::core::redact::email(&self.email))
            .field("password", &"***")
            .finish()
    }
}

/// Passwordless sign-in with a TOTP authenticator code or a one-time backup
/// code. The code serves as both factors at once, so this endpoint exists
/// only for accounts with 2FA enabled — everyone else gets the same generic
/// rejection as a wrong code.
#[derive(Deserialize, Validate)]
pub struct CodeLoginRequest {
    #[validate(email(message = "must be a valid email address"))]
    pub email: String,
    #[validate(length(min = 1, max = 24, message = "code must be 1-24 characters"))]
    pub code: String,
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

impl std::fmt::Debug for CodeLoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeLoginRequest")
            .field("email", &crate::core::redact::email(&self.email))
            .field("code", &"***")
            .finish()
    }
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub user: UserResponse,
}

impl std::fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginResponse")
            .field("token", &"***")
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "***"))
            .field("user", &self.user.id)
            .finish()
    }
}

#[derive(Deserialize, Validate)]
pub struct ChangePasswordRequest {
    #[validate(length(
        min = 1,
        max = 72,
        message = "current_password must be between 1 and 72 characters"
    ))]
    pub current_password: String,
    #[validate(length(
        min = 1,
        max = 72,
        message = "new_password must be between 1 and 72 characters"
    ))]
    pub new_password: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

impl std::fmt::Debug for ChangePasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangePasswordRequest")
            .field("current_password", &"***")
            .field("new_password", &"***")
            .field("totp_code", &self.totp_code.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Debug, Serialize)]
pub struct UserResponse {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub roles: Vec<String>,
    pub company_id: Option<Uuid>,
    pub employee_id: Option<Uuid>,
    pub must_change_password: bool,
    pub two_factor_enabled: bool,
    /// Effective permissions, derived from `roles`.
    ///
    /// Shipped with the session rather than fetched separately so the frontend
    /// can decide what to render synchronously — a route guard that had to await
    /// a second request would either flash a 403 or block every navigation on a
    /// spinner. It is a *rendering* input only; every permission is re-checked
    /// server-side on the request that acts on it.
    pub permissions: Vec<&'static str>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct ExistingUser {
    pub id: Uuid,
    pub roles: Vec<String>,
    pub company_id: Option<Uuid>,
    pub is_deleted: bool,
}

#[derive(Debug)]
pub struct UserContact {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
}

impl From<User> for UserResponse {
    fn from(u: User) -> Self {
        Self::with_group_permissions(u, &[])
    }
}

impl UserResponse {
    pub fn with_group_permissions(u: User, group_permissions: &[Permission]) -> Self {
        let permissions = effective_permissions(&u.roles, group_permissions);
        Self {
            id: u.id,
            email: u.email,
            full_name: u.full_name,
            roles: u.roles,
            company_id: u.company_id,
            employee_id: u.employee_id,
            must_change_password: u.must_change_password,
            two_factor_enabled: false,
            permissions,
        }
    }

    pub fn with_two_factor(mut self, enabled: bool) -> Self {
        self.two_factor_enabled = enabled;
        self
    }
}

/// The union of every role's grants and active-company group grants,
/// de-duplicated, in `Permission::ALL` order so the response is stable.
fn effective_permissions(roles: &[String], group_permissions: &[Permission]) -> Vec<&'static str> {
    Permission::ALL
        .iter()
        .filter(|permission| {
            roles
                .iter()
                .any(|role| role_permissions(role).contains(permission))
                || group_permissions.contains(permission)
        })
        .map(|permission| permission.as_str())
        .collect()
}
