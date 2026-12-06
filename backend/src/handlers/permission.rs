//! Exposes the authorization model so the frontend can consume it instead of
//! restating it.
//!
//! Before this existed, the frontend held two independent hand-maintained
//! copies of the backend's rules — the allow-lists in `lib/roles.ts` and the
//! Role Management table — and both had drifted out of agreement with the API
//! and with each other. Neither had any mechanism that would catch the drift.

use std::sync::OnceLock;

use axum::{extract::State, http::HeaderMap, response::Response};
use serde::Serialize;

use crate::core::app_state::AppState;
use crate::core::auth::AuthUser;
use crate::core::cache::{CachedJsonEntry, cached_json_response};
use crate::core::error::AppResult;
use crate::core::permission::{ALL_ROLES, Permission, role_permissions};

static PERMISSION_MATRIX_CACHE: OnceLock<CachedJsonEntry> = OnceLock::new();

#[derive(Debug, Serialize)]
pub struct PermissionDescriptor {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RoleDescriptor {
    pub key: &'static str,
    pub permissions: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct PermissionMatrix {
    pub permissions: Vec<PermissionDescriptor>,
    pub roles: Vec<RoleDescriptor>,
}

/// The full role-to-permission matrix rendered by the Role Management screen.
///
/// The caller's *own* permissions are not served here — they ride along on
/// `UserResponse`, so route guards can decide synchronously instead of
/// awaiting a second request.
///
/// Gated on `ViewUserDirectory` — the same permission that reveals who holds
/// which role — since the matrix is what makes that roster meaningful.
pub async fn matrix(
    State(_state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> AppResult<Response> {
    auth.require_permission(Permission::ViewUserDirectory)?;

    let entry = if let Some(cached) = PERMISSION_MATRIX_CACHE.get() {
        cached
    } else {
        let matrix = PermissionMatrix {
            permissions: Permission::ALL
                .iter()
                .map(|p| PermissionDescriptor {
                    key: p.as_str(),
                    label: p.label(),
                    group: p.group(),
                })
                .collect(),
            roles: ALL_ROLES
                .iter()
                .map(|role| RoleDescriptor {
                    key: role,
                    permissions: role_permissions(role).iter().map(|p| p.as_str()).collect(),
                })
                .collect(),
        };
        let built = CachedJsonEntry::from_static_json(&matrix)?;
        let _ = PERMISSION_MATRIX_CACHE.set(built);
        PERMISSION_MATRIX_CACHE
            .get()
            .expect("permission matrix cache initialized")
    };

    Ok(cached_json_response(&headers, entry, "private, no-cache"))
}
