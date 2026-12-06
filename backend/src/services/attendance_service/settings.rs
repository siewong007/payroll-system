use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::models::attendance::AttendanceMethodResponse;
use crate::repositories::{companies, company_work_schedules, platform_settings};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{attendance_device_service, attendance_network_service, geofence_service};

// ─── Platform Settings ───

/// The company's effective attendance method, resolved from platform settings
/// and the optional company override. Lighter than the client-facing
/// `AttendanceMethodResponse` — the check-in hot path only needs these.
pub struct EffectiveMethod {
    pub method: String,
    pub allow_company_override: bool,
    pub is_company_override: bool,
}

pub async fn get_platform_attendance_method(pool: &PgPool) -> AppResult<String> {
    let method = platform_settings::get_attendance_method(pool).await?;
    Ok(method.unwrap_or_else(|| "qr_code".to_string()))
}

pub async fn get_platform_allow_override(pool: &PgPool) -> AppResult<bool> {
    let val = platform_settings::get_allow_override(pool).await?;
    Ok(val.map(|v| v == "true").unwrap_or(false))
}

pub async fn set_platform_attendance_method(
    pool: &PgPool,
    method: &str,
    allow_override: bool,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    if !matches!(method, "qr_code" | "face_id" | "qr_and_face_id") {
        return Err(AppError::BadRequest(
            "Method must be 'qr_code', 'face_id', or 'qr_and_face_id'".into(),
        ));
    }

    let old_method = get_platform_attendance_method(pool).await?;
    let old_allow_override = get_platform_allow_override(pool).await?;

    platform_settings::set_attendance_method(pool, method, updated_by).await?;
    platform_settings::set_allow_override(
        pool,
        if allow_override { "true" } else { "false" },
        updated_by,
    )
    .await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        None, // Platform-level setting, not scoped to a company
        Some(updated_by),
        "update",
        "platform_attendance_method",
        None,
        Some(serde_json::json!({
            "method": old_method,
            "allow_company_override": old_allow_override,
        })),
        Some(serde_json::json!({
            "method": method,
            "allow_company_override": allow_override,
        })),
        Some("Platform attendance method updated"),
        audit_meta,
    )
    .await;

    Ok(())
}

/// Get the effective attendance method for a company (company override > platform default)
pub async fn get_effective_method(pool: &PgPool, company_id: Uuid) -> AppResult<EffectiveMethod> {
    let mut conn = pool.acquire().await?;
    get_effective_method_on(&mut conn, company_id).await
}

pub async fn get_effective_method_on(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
) -> AppResult<EffectiveMethod> {
    let (platform_method, allow_override_raw) =
        platform_settings::get_attendance_settings(&mut *conn).await?;
    let platform_method = platform_method.unwrap_or_else(|| "qr_code".to_string());
    let allow_override = allow_override_raw.map(|v| v == "true").unwrap_or(false);

    // Check if company has an override
    let company_method = companies::get_attendance_method(&mut *conn, company_id).await?;

    let (method, is_override) = if allow_override {
        if let Some(m) = company_method {
            (m, true)
        } else {
            (platform_method, false)
        }
    } else {
        (platform_method, false)
    };

    Ok(EffectiveMethod {
        method,
        allow_company_override: allow_override,
        is_company_override: is_override,
    })
}

/// Client-facing attendance bootstrap: the effective method plus the geofence
/// mode (clients skip the GPS wait when it is 'none') and the company
/// timezone (clients compute "today" on the company calendar).
pub async fn get_attendance_bootstrap(
    pool: &PgPool,
    company_id: Uuid,
) -> AppResult<AttendanceMethodResponse> {
    let effective = get_effective_method(pool, company_id).await?;
    let geofence_mode = geofence_service::get_geofence_mode(pool, company_id).await?;
    let network_mode = attendance_network_service::get_mode(pool, company_id).await?;
    let security = attendance_device_service::get_security_settings(pool, company_id).await?;
    let default_schedule = company_work_schedules::get_default(pool, company_id).await?;
    let timezone = timezone::sanitize(default_schedule.as_ref().map(|s| s.timezone.clone()));
    let shift_start_time = default_schedule
        .as_ref()
        .map(|s| crate::core::datetime::format_hms(s.start_time));
    let grace_minutes = default_schedule.map(|s| s.grace_minutes);

    Ok(AttendanceMethodResponse {
        method: effective.method,
        allow_company_override: effective.allow_company_override,
        is_company_override: effective.is_company_override,
        geofence_mode,
        network_mode,
        device_mode: security.device_mode,
        device_auto_approve_first: security.device_auto_approve_first,
        photo_mode: security.photo_mode,
        photo_retention_days: security.photo_retention_days,
        allow_split_shifts: security.allow_split_shifts,
        timezone,
        shift_start_time,
        grace_minutes,
    })
}

pub async fn set_company_attendance_method(
    pool: &PgPool,
    company_id: Uuid,
    method: Option<&str>,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    // Verify overrides are allowed
    let allow_override = get_platform_allow_override(pool).await?;
    if !allow_override {
        return Err(AppError::Forbidden(
            "Company-level attendance method override is disabled by super admin".into(),
        ));
    }

    if let Some(m) = method
        && !matches!(m, "qr_code" | "face_id" | "qr_and_face_id")
    {
        return Err(AppError::BadRequest(
            "Method must be 'qr_code', 'face_id', or 'qr_and_face_id'".into(),
        ));
    }

    let old_method = companies::get_attendance_method(pool, company_id).await?;

    companies::set_attendance_method(pool, company_id, method).await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update",
        "company_attendance_method",
        Some(company_id),
        Some(serde_json::json!({ "method": old_method })),
        Some(serde_json::json!({ "method": method })),
        Some("Company attendance method updated"),
        audit_meta,
    )
    .await;

    Ok(())
}

/// Get the timezone for a company from its work schedule (fallback to default)
///
/// `pub(crate)` so the dashboard can bucket its exception window on the same
/// calendar the attendance screens use — a "last 7 days" count that disagreed
/// with the list it links to would be worse than no count.
/// Sanitized, not trusted: the column predates the write-side validator, so a
/// value already stored that no longer parses degrades to the default here
/// rather than reaching `AT TIME ZONE` and 500-ing every check-in, summary and
/// export for that tenant until an operator edits the row by hand.
pub(crate) async fn get_company_timezone(pool: &PgPool, company_id: Uuid) -> String {
    timezone::sanitize(
        company_work_schedules::find_default_timezone(pool, company_id)
            .await
            .unwrap_or(None),
    )
}

/// Current calendar date in the company's configured timezone.
pub(crate) async fn company_today(pool: &PgPool, company_id: Uuid) -> time::Date {
    let tz = get_company_timezone(pool, company_id).await;
    let zone = timezone::parse(&tz).unwrap_or_else(timezone::default_zone);
    timezone::local_date(time::OffsetDateTime::now_utc(), &zone)
}
