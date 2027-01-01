mod auto_absent;
mod auto_close;
mod checkin;
mod monthly;
mod photo;
mod qr_kiosk;
mod records;
mod settings;
#[cfg(test)]
mod tests;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::models::attendance::DeviceProofRequest;

pub use auto_absent::{
    mark_absent_for_company_date, mark_absent_for_date, run_auto_absent_catchup,
    run_auto_absent_catchup_with_health,
};
pub use auto_close::{
    SHIFT_END_BUFFER_HOURS, STALE_OPEN_HOURS, close_for_company, run_stale_checkin_closer,
    run_stale_checkin_closer_with_options,
};
#[cfg(test)]
pub(crate) use checkin::determine_checkin_status;
pub(crate) use checkin::redact_attendance_for_audit;
pub use checkin::{
    check_in_face_id, check_in_face_id_with_context, check_in_qr, check_in_qr_face_id,
    check_in_qr_with_context, check_out, check_out_with_context, face_id_begin, face_id_verify,
};
pub use monthly::{
    MonthlyAttendance, MonthlyAttendanceQuery, monthly_attendance, monthly_attendance_xlsx,
};
pub use photo::purge_expired_attendance_photos;
pub use qr_kiosk::{
    QR_EXPIRED_MSG, QR_INVALID_OR_USED_MSG, QR_REASON_NOT_ENABLED, claim_qr_token,
    claim_qr_token_at, classify_qr_checkin_reject_reason, create_kiosk_credential,
    create_kiosk_credential_with_pin, create_personal_qr_token, generate_qr_token,
    generate_qr_via_kiosk, kiosk_camera_check_in, list_kiosk_credentials, log_qr_rejection,
    qr_token_prefix, qr_wrong_company_msg, revoke_kiosk_credential, validate_qr_token,
    validate_qr_token_at, validate_qr_token_for_employee, verify_kiosk_pin,
};
#[cfg(test)]
pub(crate) use records::{MAX_EXPORT_RANGE_DAYS, export_attendance_csv_bounded};
pub use records::{
    export_attendance_csv, get_attendance_anomalies, get_attendance_summary, get_my_attendance,
    get_today_checkin, list_attendance, manual_attendance, update_attendance_record,
};
pub use settings::{
    EffectiveMethod, get_attendance_bootstrap, get_effective_method, get_platform_allow_override,
    get_platform_attendance_method, set_company_attendance_method, set_platform_attendance_method,
};
pub(crate) use settings::{company_today, get_company_timezone};

// ─── QR Token TTLs & Photo Limits ───
pub(super) const KIOSK_QR_TOKEN_TTL_SECONDS: i64 = 30;
pub(super) const CONSOLE_QR_TOKEN_TTL_SECONDS: i64 = 60;
pub(super) const QR_TOKEN_ROTATION_GRACE_SECONDS: i64 = 10;
/// Upper bound on a kiosk token's life, including rotation grace.
pub(super) const QR_TOKEN_MAX_LIFETIME_SECONDS: i64 = 45;
/// How long a decode-time claim keeps a token reserved for one employee.
pub(super) const QR_TOKEN_CLAIM_TTL_SECONDS: i64 = 30;
pub(super) const PERSONAL_QR_TOKEN_TTL_SECONDS: i64 = 60;
pub const ATTENDANCE_PHOTO_MAX_BYTES: usize = 512 * 1024;
pub(super) const MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY: i64 = 6;
pub(super) const MAX_ANOMALY_RANGE_DAYS: i64 = 90;

#[derive(Debug, Default, Clone)]
pub struct CheckInContext {
    pub user_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub cookie_device_id: Option<Uuid>,
    pub user_agent: Option<String>,
    pub passkey_id: Option<Uuid>,
    pub passkey_is_synced: bool,
    pub device_proof: Option<DeviceProofRequest>,
    pub photo_base64: Option<String>,
    pub expected_record_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy)]
pub struct FaceIdVerification {
    pub passkey_id: Uuid,
    pub is_synced: bool,
}

pub(super) fn normalize_absent_check_out(
    status: &str,
    check_in_at: OffsetDateTime,
    check_out_at: Option<OffsetDateTime>,
) -> Option<OffsetDateTime> {
    if status == "absent" {
        Some(check_in_at)
    } else {
        check_out_at
    }
}
