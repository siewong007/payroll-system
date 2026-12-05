use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct OAuth2Account {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: String,
    pub provider_user_id: String,
    pub provider_email: Option<String>,
    pub provider_name: Option<String>,
    pub avatar_url: Option<String>,
    pub access_token_hash: Option<String>,
    pub refresh_token_hash: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub token_expires_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// Google's userinfo response
#[derive(Debug, Deserialize)]
pub struct GoogleUserInfo {
    pub sub: String,
    pub email: Option<String>,
    pub email_verified: Option<bool>,
    pub name: Option<String>,
    pub picture: Option<String>,
}

/// Google's token exchange response
#[derive(Deserialize)]
pub struct GoogleTokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: Option<i64>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
}

impl std::fmt::Debug for GoogleTokenResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleTokenResponse")
            .field("access_token", &"***")
            .field("token_type", &self.token_type)
            .field("expires_in", &self.expires_in)
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "***"))
            .field("id_token", &self.id_token.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Deserialize)]
pub struct OAuth2CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

impl std::fmt::Debug for OAuth2CallbackQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuth2CallbackQuery")
            .field("code", &self.code.as_ref().map(|_| "***"))
            .field("state", &self.state)
            .field("error", &self.error)
            .finish()
    }
}

#[derive(Debug, Deserialize)]
pub struct OAuth2AuthorizeRequest {
    /// `link` aims the Google redirect at the account-linking SPA route
    /// instead of the login callback.
    pub flow: Option<String>,
    pub turnstile_token: Option<String>,
}

#[derive(Deserialize, validator::Validate)]
pub struct LinkGoogleRequest {
    #[validate(length(min = 1, message = "code is required"))]
    pub code: String,
    #[validate(length(min = 1, message = "state is required"))]
    pub state: String,
    #[validate(length(min = 1, message = "password is required"))]
    pub password: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

impl std::fmt::Debug for LinkGoogleRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkGoogleRequest")
            .field("code", &"***")
            .field("state", &self.state)
            .field("password", &"***")
            .field("totp_code", &self.totp_code.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Deserialize, validator::Validate)]
pub struct UnlinkOAuth2Request {
    #[validate(length(min = 1, message = "password is required"))]
    pub password: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

impl std::fmt::Debug for UnlinkOAuth2Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnlinkOAuth2Request")
            .field("password", &"***")
            .field("totp_code", &self.totp_code.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Response for OAuth2 providers listing
#[derive(Debug, Serialize)]
pub struct OAuth2ProviderInfo {
    pub provider: String,
    pub enabled: bool,
    pub authorize_url: Option<String>,
}

/// Response showing linked OAuth2 accounts for a user
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct LinkedAccount {
    pub id: Uuid,
    pub provider: String,
    pub provider_email: Option<String>,
    pub provider_name: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub linked_at: OffsetDateTime,
}
