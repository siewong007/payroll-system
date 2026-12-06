//! In-process Server-Sent Events broadcast hub for real-time notifications.
//!
//! Each worker emits `NotificationStreamEvent`s whenever an in-app notification
//! is created or a user's unread count changes. Active SSE connections filter
//! the stream by `(company_id, user_id)` so tenants and users never see each
//! other's events.

use std::sync::{Arc, OnceLock};

use tokio::sync::broadcast;
use uuid::Uuid;

use crate::models::notification::Notification;

const HUB_CAPACITY: usize = 512;

#[derive(Debug, Clone)]
pub enum NotificationStreamEvent {
    Created {
        company_id: Uuid,
        user_id: Uuid,
        notification: Box<Notification>,
    },
    UnreadCountChanged {
        company_id: Uuid,
        user_id: Uuid,
    },
    RevokeUser {
        user_id: Uuid,
    },
    RevokeSession {
        session_id: Uuid,
    },
    RevokeOtherSessions {
        user_id: Uuid,
        keep_session_id: Uuid,
    },
    RevokeCompanyUser {
        company_id: Uuid,
        user_id: Uuid,
    },
}

#[derive(Clone)]
pub struct NotificationHub {
    tx: Arc<broadcast::Sender<NotificationStreamEvent>>,
}

static GLOBAL_HUB: OnceLock<NotificationHub> = OnceLock::new();

impl NotificationHub {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(HUB_CAPACITY);
        Self { tx: Arc::new(tx) }
    }

    pub fn global() -> Self {
        GLOBAL_HUB.get_or_init(Self::new).clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NotificationStreamEvent> {
        self.tx.subscribe()
    }

    pub fn publish_created(&self, notification: Notification) {
        let _ = self.tx.send(NotificationStreamEvent::Created {
            company_id: notification.company_id,
            user_id: notification.user_id,
            notification: Box::new(notification),
        });
    }

    pub fn publish_unread_changed(&self, company_id: Uuid, user_id: Uuid) {
        let _ = self.tx.send(NotificationStreamEvent::UnreadCountChanged {
            company_id,
            user_id,
        });
    }

    pub fn publish_revoke_user(&self, user_id: Uuid) {
        let _ = self
            .tx
            .send(NotificationStreamEvent::RevokeUser { user_id });
    }

    pub fn publish_revoke_session(&self, session_id: Uuid) {
        let _ = self
            .tx
            .send(NotificationStreamEvent::RevokeSession { session_id });
    }

    pub fn publish_revoke_other_sessions(&self, user_id: Uuid, keep_session_id: Uuid) {
        let _ = self.tx.send(NotificationStreamEvent::RevokeOtherSessions {
            user_id,
            keep_session_id,
        });
    }

    pub fn publish_revoke_company_user(&self, company_id: Uuid, user_id: Uuid) {
        let _ = self.tx.send(NotificationStreamEvent::RevokeCompanyUser {
            company_id,
            user_id,
        });
    }
}

impl Default for NotificationHub {
    fn default() -> Self {
        Self::new()
    }
}
