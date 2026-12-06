use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditRequestMeta;
use crate::models::user::User;
use crate::repositories::{platform_settings, user_groups, users};
use crate::services::{audit_service, totp_service};

/// Roles whose holders can move tenant money, approve requests, or view/export
/// employee PII. Matches every role holding at least one permission in
/// [`TWO_FACTOR_REQUIRED_GROUP_PERMS`] so role grants and group grants cannot drift.
pub const TWO_FACTOR_REQUIRED_ROLES: &[&str] = &[
    "super_admin",
    "admin",
    "manager",
    "payroll_admin",
    "hr_manager",
    "finance",
    "exec",
];

pub(crate) const TWO_FACTOR_REQUIRED_GROUP_PERMS: &[&str] = &[
    "view_payroll",
    "manage_payroll_draft",
    "submit_payroll",
    "approve_payroll",
    "mark_payroll_paid",
    "view_employees",
    "manage_employees",
    "import_employees",
    "view_salary_history",
    "view_approvals",
    "manage_approvals",
    "view_reports",
    "view_statutory_exports",
    "view_documents",
    "manage_documents",
    "view_email_logs",
    "manage_email_templates",
    "send_letters",
    "manage_company_settings",
    "view_attendance",
    "manage_attendance",
    "generate_attendance_qr",
    "manage_attendance_networks",
    "manage_kiosks",
    "set_company_attendance_method",
    "manage_teams",
    "manage_calendar",
    "manage_work_schedules",
    "manage_geofence",
    "manage_company_groups",
    "manage_merit",
    "view_user_directory",
    "view_audit_log",
];

pub const ENFORCE_2FA_KEY: &str = "enforce_2fa";
pub const ENFORCE_2FA_GRACE_UNTIL_KEY: &str = "enforce_2fa_grace_until";

/// Whether platform 2FA enforcement is active AND any grace period has expired.
pub(crate) async fn is_hard_2fa_enforced(conn: &mut sqlx::PgConnection) -> AppResult<bool> {
    let settings: std::collections::HashMap<String, String> =
        platform_settings::get_values_for_keys(
            &mut *conn,
            &[ENFORCE_2FA_KEY, ENFORCE_2FA_GRACE_UNTIL_KEY],
        )
        .await?
        .into_iter()
        .collect();
    if settings.get(ENFORCE_2FA_KEY).map(String::as_str) != Some("true") {
        return Ok(false);
    }
    let grace = settings.get(ENFORCE_2FA_GRACE_UNTIL_KEY).cloned();
    if let Some(until) = parse_grace(grace)
        && time::OffsetDateTime::now_utc().date() <= until
    {
        return Ok(false);
    }
    Ok(true)
}

pub(super) async fn user_requires_two_factor<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    user: &User,
) -> AppResult<bool> {
    if user
        .roles
        .iter()
        .any(|r| TWO_FACTOR_REQUIRED_ROLES.contains(&r.as_str()))
    {
        return Ok(true);
    }

    let perms: Vec<String> = TWO_FACTOR_REQUIRED_GROUP_PERMS
        .iter()
        .map(|s| s.to_string())
        .collect();
    user_groups::user_has_any_active_permission(executor, user.id, &perms).await
}

/// Prevent disabling 2FA when platform 2FA enforcement is active for the user's
/// roles or delegated group capabilities.
pub async fn require_two_factor_not_enforced(pool: &PgPool, user: &User) -> AppResult<()> {
    let enabled = platform_settings_value(pool, ENFORCE_2FA_KEY)
        .await?
        .as_deref()
        == Some("true");
    if !enabled {
        return Ok(());
    }
    if user_requires_two_factor(pool, user).await? {
        return Err(AppError::Forbidden(
            "Two-factor authentication cannot be disabled while platform 2FA enforcement applies to your account".into(),
        ));
    }
    Ok(())
}

/// The enforcement check shared by every session-minting path.
///
/// Semantics: with `enforce_2fa` unset/false nothing changes — TOTP stays
/// opt-in exactly as today. Once enabled, a privileged role without an
/// enabled enrolment is refused at login with an actionable message, unless
/// `enforce_2fa_grace_until` (ISO date) names a day in the future: during the
/// grace window the login proceeds but every refusal-to-be is audit-warned,
/// so the operator can see who will be locked out on cutover. Enrollment
/// itself requires a session, so a hard cut without grace would lock out the
/// very people needed to fix it.
pub(crate) async fn enforce_two_factor_policy(pool: &PgPool, user: &User) -> AppResult<()> {
    let mut conn = pool.acquire().await?;
    enforce_two_factor_policy_with(&mut conn, user).await
}

pub(crate) async fn enforce_two_factor_policy_with(
    conn: &mut sqlx::PgConnection,
    user: &User,
) -> AppResult<()> {
    if !user_requires_two_factor(&mut *conn, user).await? {
        return Ok(());
    }

    let settings: std::collections::HashMap<String, String> =
        platform_settings::get_values_for_keys(
            &mut *conn,
            &[ENFORCE_2FA_KEY, ENFORCE_2FA_GRACE_UNTIL_KEY],
        )
        .await?
        .into_iter()
        .collect();

    if settings.get(ENFORCE_2FA_KEY).map(String::as_str) != Some("true") {
        return Ok(());
    }

    if totp_service::is_enabled(&mut *conn, user.id).await? {
        return Ok(());
    }

    let grace = settings.get(ENFORCE_2FA_GRACE_UNTIL_KEY).cloned();
    if let Some(until) = parse_grace(grace) {
        let now_utc_date = time::OffsetDateTime::now_utc().date();
        if now_utc_date <= until {
            let _ = crate::services::audit_service::log_action_with_metadata(
                &mut *conn,
                user.company_id,
                Some(user.id),
                "two_factor_overdue",
                "auth",
                Some(user.id),
                None::<serde_json::Value>,
                Some(serde_json::json!({ "grace_until": until.to_string() })),
                Some("Privileged account signed in without required 2FA during the grace window"),
                None,
            )
            .await;
            return Ok(());
        }
    }

    if let Some(user_grace_until) = users::get_two_factor_grace_until(&mut *conn, user.id).await?
        && time::OffsetDateTime::now_utc() <= user_grace_until
    {
        let _ = crate::services::audit_service::log_action_with_metadata(
            &mut *conn,
            user.company_id,
            Some(user.id),
            "two_factor_user_grace_login",
            "auth",
            Some(user.id),
            None::<serde_json::Value>,
            Some(serde_json::json!({ "grace_until": user_grace_until.to_string() })),
            Some("Privileged account signed in using temporary 2FA enrollment grace window"),
            None,
        )
        .await;
        return Ok(());
    }

    Err(AppError::Validation(format!(
        "Two-factor authentication is required for your role ({}) and no second factor is enrolled. Enrol via 2FA settings; the grace window (if any) has passed.",
        user.roles.join(", ")
    )))
}

/// Current enforcement policy plus the privileged accounts it would refuse —
/// the admin visibility half of plan item 36.
pub async fn get_two_factor_policy(
    pool: &PgPool,
) -> AppResult<crate::models::totp::TwoFactorPolicyResponse> {
    let enforce = platform_settings_value(pool, ENFORCE_2FA_KEY)
        .await?
        .as_deref()
        == Some("true");
    let grace_until =
        parse_grace(platform_settings_value(pool, ENFORCE_2FA_GRACE_UNTIL_KEY).await?);

    let required_roles: Vec<String> = TWO_FACTOR_REQUIRED_ROLES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let required_perms: Vec<String> = TWO_FACTOR_REQUIRED_GROUP_PERMS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let non_compliant =
        users::list_two_factor_non_compliant_emails(pool, &required_roles, &required_perms).await?;

    Ok(crate::models::totp::TwoFactorPolicyResponse {
        enforce,
        grace_until,
        non_compliant,
    })
}

/// Write the enforcement policy. Guardrails mirror `enforce_two_factor_policy`
/// semantics: a past date is meaningless, and a hard cut (`grace_until: null`)
/// is refused while any active privileged account still lacks an enrolment —
/// enrolment itself needs a session, so that cut would lock out exactly the
/// people needed to undo it.
pub async fn set_two_factor_policy(
    pool: &PgPool,
    req: crate::models::totp::TwoFactorPolicyRequest,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<crate::models::totp::TwoFactorPolicyResponse> {
    if req.enforce
        && let Some(until) = req.grace_until
        && until < time::OffsetDateTime::now_utc().date()
    {
        return Err(AppError::Validation(
            "grace_until must be today or a future date".into(),
        ));
    }

    let effective_grace = if req.enforce { req.grace_until } else { None };
    let status = get_two_factor_policy(pool).await?;
    if req.enforce && effective_grace.is_none() && !status.non_compliant.is_empty() {
        return Err(AppError::Validation(format!(
            "Cannot enable enforcement without a grace window: {} privileged account(s) still lack an enrolment ({})",
            status.non_compliant.len(),
            status.non_compliant.join(", ")
        )));
    }

    let mut tx = pool.begin().await?;
    crate::repositories::platform_settings::set_value(
        &mut *tx,
        ENFORCE_2FA_KEY,
        if req.enforce { "true" } else { "false" },
        Some(actor),
    )
    .await?;
    match effective_grace {
        Some(until) => {
            crate::repositories::platform_settings::set_value(
                &mut *tx,
                ENFORCE_2FA_GRACE_UNTIL_KEY,
                &until.to_string(),
                Some(actor),
            )
            .await?;
        }
        None => {
            crate::repositories::platform_settings::delete_key(
                &mut *tx,
                ENFORCE_2FA_GRACE_UNTIL_KEY,
            )
            .await?;
        }
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(actor),
        "two_factor_policy_updated",
        "platform_setting",
        None,
        Some(serde_json::json!({
            "enforce": status.enforce,
            "grace_until": status.grace_until.map(|d| d.to_string()),
        })),
        Some(serde_json::json!({
            "enforce": req.enforce,
            "grace_until": effective_grace.map(|d| d.to_string()),
        })),
        Some("Platform 2FA enforcement policy changed"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;

    get_two_factor_policy(pool).await
}

async fn platform_settings_value(pool: &PgPool, key: &str) -> AppResult<Option<String>> {
    crate::repositories::platform_settings::get_value(pool, key).await
}

fn parse_grace(raw: Option<String>) -> Option<time::Date> {
    raw.as_deref().and_then(crate::core::datetime::parse_ymd)
}
