use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;
use webauthn_rs::prelude::{
    CreationChallengeResponse, PublicKeyCredential, RegisterPublicKeyCredential,
    RequestChallengeResponse,
};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PasskeyCredential {
    pub id: Uuid,
    pub user_id: Uuid,
    pub credential_name: String,
    pub credential_json: serde_json::Value,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize)]
pub struct PasskeyInfo {
    pub id: Uuid,
    pub credential_name: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Debug, Deserialize)]
pub struct RenamePasskeyRequest {
    pub name: String,
}

#[derive(Deserialize, validator::Validate)]
pub struct RegistrationBeginRequest {
    #[validate(length(min = 1, message = "password is required"))]
    pub password: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

impl std::fmt::Debug for RegistrationBeginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegistrationBeginRequest")
            .field("password", &"***")
            .field("totp_code", &self.totp_code.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Deserialize, validator::Validate)]
pub struct DeletePasskeyRequest {
    #[validate(length(min = 1, message = "password is required"))]
    pub password: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

impl std::fmt::Debug for DeletePasskeyRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeletePasskeyRequest")
            .field("password", &"***")
            .field("totp_code", &self.totp_code.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Serialize)]
pub struct RegistrationBeginResponse {
    pub challenge_id: Uuid,
    pub options: CreationChallengeResponse,
}

#[derive(Deserialize)]
pub struct RegistrationCompleteRequest {
    pub challenge_id: Uuid,
    pub credential: RegisterPublicKeyCredential,
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub struct AuthCompleteRequest {
    pub challenge_id: Uuid,
    pub credential: PublicKeyCredential,
}

#[derive(Deserialize)]
pub struct DiscoverableAuthBeginRequest {
    #[serde(default)]
    pub turnstile_token: Option<String>,
}

#[derive(Serialize)]
pub struct DiscoverableAuthBeginResponse {
    pub challenge_id: Uuid,
    pub options: RequestChallengeResponse,
}

#[derive(Deserialize)]
pub struct CheckPasskeyRequest {
    pub email: String,
    #[serde(default)]
    pub turnstile_token: Option<String>,
}
