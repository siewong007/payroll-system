use std::sync::Arc;

use sqlx::PgPool;
use tokio::sync::watch;
use webauthn_rs::prelude::*;

use super::cache::ResponseCache;
use super::config::AppConfig;
use super::notification_hub::NotificationHub;
use crate::services::email_service::SharedMailer;
use crate::services::push_service::SharedPushClient;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: AppConfig,
    pub webauthn: Arc<Webauthn>,
    pub mailer: SharedMailer,
    pub push: SharedPushClient,
    pub notification_hub: NotificationHub,
    pub cache: ResponseCache,
    pub shutdown_rx: watch::Receiver<bool>,
}
