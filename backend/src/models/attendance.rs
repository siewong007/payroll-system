use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

// ─── QR Token ───

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceQrToken {
    pub id: Uuid,
    pub company_id: Uuid,
    pub token: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    pub used: bool,
    pub kiosk_credential_id: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceQrTokenClaim {
    pub id: Uuid,
    pub company_id: Uuid,
    pub token_id: Uuid,
    pub employee_id: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub claimed_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub consumed_at: Option<OffsetDateTime>,
}

#[derive(Debug, Deserialize)]
pub struct ClaimQrRequest {
    pub token: String,
}

#[derive(Debug, Serialize)]
pub struct ClaimQrResponse {
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    pub ttl_seconds: i64,
}

// ─── Attendance Record ───

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub check_in_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_at: Option<OffsetDateTime>,
    pub method: String,
    pub status: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub checkout_latitude: Option<f64>,
    pub checkout_longitude: Option<f64>,
    pub notes: Option<String>,
    pub qr_token_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub hours_worked: Option<rust_decimal::Decimal>,
    pub overtime_hours: Option<rust_decimal::Decimal>,
    pub is_outside_geofence: Option<bool>,
    /// Whether the check-in came from outside the company's approved networks.
    /// `None` means the network was never evaluated — the mode was off or only
    /// learning — which must stay distinguishable from "checked, and on-network".
    pub is_offsite_network: Option<bool>,
    pub check_in_session_id: Option<Uuid>,
    pub check_out_session_id: Option<Uuid>,
    pub check_in_device_id: Option<Uuid>,
    pub check_out_device_id: Option<Uuid>,
    pub check_in_cookie_id: Option<Uuid>,
    pub check_out_cookie_id: Option<Uuid>,
    pub check_in_passkey_id: Option<Uuid>,
    pub check_in_user_agent: Option<String>,
    pub check_out_user_agent: Option<String>,
    pub is_untrusted_device: Option<bool>,
    pub anomaly_flags: Vec<String>,
    pub check_in_photo_url: Option<String>,
    pub check_out_photo_url: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_in_photo_purged_at: Option<OffsetDateTime>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_photo_purged_at: Option<OffsetDateTime>,
    /// Set when the nightly closer ended a stale open session. No hours were
    /// recorded for it; HR must supply the real check-out.
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub auto_closed_at: Option<OffsetDateTime>,
    /// Minutes the session ended before the effective shift end, beyond grace.
    pub early_leave_minutes: Option<i32>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl AttendanceRecord {
    /// Strip internal anti-buddy-punching forensic metadata before returning
    /// attendance records to the employee portal.
    pub fn redact_for_employee(&mut self) {
        self.check_in_session_id = None;
        self.check_out_session_id = None;
        self.check_in_cookie_id = None;
        self.check_out_cookie_id = None;
        self.is_untrusted_device = None;
        self.anomaly_flags.clear();
    }
}

/// Extended record that includes employee details for admin list views
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AttendanceRecordWithEmployee {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub check_in_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_at: Option<OffsetDateTime>,
    pub method: String,
    pub status: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub checkout_latitude: Option<f64>,
    pub checkout_longitude: Option<f64>,
    pub notes: Option<String>,
    pub hours_worked: Option<rust_decimal::Decimal>,
    pub overtime_hours: Option<rust_decimal::Decimal>,
    pub is_outside_geofence: Option<bool>,
    pub is_offsite_network: Option<bool>,
    pub check_in_device_id: Option<Uuid>,
    pub check_out_device_id: Option<Uuid>,
    pub check_in_device_label: Option<String>,
    pub check_out_device_label: Option<String>,
    pub check_in_passkey_id: Option<Uuid>,
    pub check_in_user_agent: Option<String>,
    pub check_out_user_agent: Option<String>,
    pub is_untrusted_device: Option<bool>,
    pub anomaly_flags: Vec<String>,
    pub check_in_photo_url: Option<String>,
    pub check_out_photo_url: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_in_photo_purged_at: Option<OffsetDateTime>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_photo_purged_at: Option<OffsetDateTime>,
    /// Set when the nightly closer ended a stale open session. No hours were
    /// recorded for it; HR must supply the real check-out.
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub auto_closed_at: Option<OffsetDateTime>,
    /// Minutes the session ended before the effective shift end, beyond grace.
    pub early_leave_minutes: Option<i32>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

// ─── Requests ───

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceProofRequest {
    pub device_id: Uuid,
    pub challenge_id: Uuid,
    pub signature: String,
}

#[derive(Debug, Deserialize)]
pub struct CheckInQrRequest {
    /// The raw token value from scanning the QR code
    pub token: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[serde(default)]
    pub device_proof: Option<DeviceProofRequest>,
    #[serde(default)]
    pub photo_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CheckInFaceIdRequest {
    /// Challenge issued by `POST /attendance/check-in/face-id/begin`
    pub challenge_id: Uuid,
    /// The WebAuthn assertion — verified server-side against the employee's
    /// registered passkeys before the check-in is recorded.
    pub credential: webauthn_rs::prelude::PublicKeyCredential,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[serde(default)]
    pub device_proof: Option<DeviceProofRequest>,
    #[serde(default)]
    pub photo_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CheckInQrFaceIdRequest {
    pub token: String,
    pub challenge_id: Uuid,
    pub credential: webauthn_rs::prelude::PublicKeyCredential,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[serde(default)]
    pub device_proof: Option<DeviceProofRequest>,
    #[serde(default)]
    pub photo_base64: Option<String>,
}

/// Response for `POST /attendance/check-in/face-id/begin`
#[derive(Debug, Serialize)]
pub struct FaceIdBeginResponse {
    pub challenge_id: Uuid,
    pub options: webauthn_rs::prelude::RequestChallengeResponse,
}

#[derive(Debug, Deserialize)]
pub struct CheckOutRequest {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[serde(default)]
    pub device_proof: Option<DeviceProofRequest>,
    #[serde(default)]
    pub photo_base64: Option<String>,
    #[serde(default)]
    pub expected_record_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ManualAttendanceRequest {
    pub employee_id: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub check_in_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_at: Option<OffsetDateTime>,
    pub status: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceListQuery {
    pub employee_id: Option<Uuid>,
    pub date_from: Option<Date>,
    pub date_to: Option<Date>,
    pub status: Option<String>,
    pub method: Option<String>,
    /// Only sessions that were never checked out (stale-session triage)
    pub open_only: Option<bool>,
    /// Only check-ins recorded outside the geofence (off-site triage).
    ///
    /// The flag was already stored and rendered per row, but with no predicate
    /// the only way to find off-site check-ins was to page through the whole
    /// list looking for the warning icon.
    pub outside_geofence_only: Option<bool>,
    /// Only check-ins recorded off the company's approved networks. Same
    /// triage need as `outside_geofence_only`: the flag is stored and rendered
    /// per row, and without a predicate the only way to find these is to page
    /// through the whole list looking for the icon.
    pub offsite_network_only: Option<bool>,
    /// Only records carrying one or more anti-buddy-punching anomaly flags.
    pub flagged_only: Option<bool>,
    /// Filter records by whether an attendance verification photo was attached.
    pub has_photo: Option<bool>,
    /// Only sessions the nightly closer ended, awaiting an HR check-out fix.
    pub auto_closed_only: Option<bool>,
    /// Only sessions that ended before the shift end (beyond grace).
    pub early_leave_only: Option<bool>,
    /// Page number (1-based, default 1)
    pub page: Option<i64>,
    /// Items per page (default 50, max 200)
    pub per_page: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct PaginatedAttendance<T: Serialize> {
    pub data: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAttendanceRecordRequest {
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_in_at: Option<OffsetDateTime>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub check_out_at: Option<OffsetDateTime>,
    pub status: Option<String>,
    pub notes: Option<String>,
    /// Explicitly clear the check-out (reopen the session). `check_out_at: None`
    /// alone means "keep existing" — this flag is the unambiguous clear.
    pub clear_check_out: Option<bool>,
    /// Explicitly clear the notes. Same tri-state rationale as `clear_check_out`.
    pub clear_notes: Option<bool>,
    /// Why the record is being corrected. Required; persisted to the audit
    /// trail (not to the record itself).
    pub reason: String,
}

#[derive(Deserialize)]
pub struct SetAttendanceMethodRequest {
    /// "qr_code" or "face_id"
    pub method: String,
    /// whether admins can override the global setting
    pub allow_company_override: Option<bool>,
    #[serde(default)]
    pub actor_password: Option<String>,
    #[serde(default)]
    pub actor_totp_code: Option<String>,
}

impl std::fmt::Debug for SetAttendanceMethodRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetAttendanceMethodRequest")
            .field("method", &self.method)
            .field("allow_company_override", &self.allow_company_override)
            .field(
                "actor_password",
                &self.actor_password.as_ref().map(|_| "***"),
            )
            .field(
                "actor_totp_code",
                &self.actor_totp_code.as_ref().map(|_| "***"),
            )
            .finish()
    }
}

#[derive(Debug, Deserialize)]
pub struct SetCompanyAttendanceMethodRequest {
    /// "qr_code" or "face_id" or null to use platform default
    pub method: Option<String>,
}

/// Response returned when a QR token is generated
#[derive(Debug, Serialize)]
pub struct QrTokenResponse {
    pub token: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    /// The full URL the QR code should encode (employee scans this)
    pub scan_url: String,
    /// Token lifetime in seconds — clients use this for progress bar calculations
    pub ttl_seconds: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub festive_theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub festive_motion_enabled: Option<bool>,
}

// ─── Summary ───

#[derive(Debug, Deserialize)]
pub struct AttendanceSummaryQuery {
    pub date_from: Date,
    pub date_to: Date,
    pub employee_id: Option<Uuid>,
    pub department: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AttendanceSummaryItem {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub present_days: i64,
    pub late_days: i64,
    pub absent_days: i64,
    pub half_days: i64,
    pub total_hours: rust_decimal::Decimal,
    pub overtime_hours: rust_decimal::Decimal,
    pub unchecked_out_days: i64,
    /// Days with at least one session that ended early (beyond grace).
    pub early_leave_days: i64,
    /// Days with a session the nightly closer ended; awaiting HR review.
    pub auto_closed_days: i64,
}

// ─── Export ───

#[derive(Debug, Deserialize)]
pub struct AttendanceExportQuery {
    pub date_from: Option<Date>,
    pub date_to: Option<Date>,
    pub employee_id: Option<Uuid>,
    pub status: Option<String>,
    /// Mirrors the table's method filter; without it an export taken while the
    /// filter was active silently contained every method.
    pub method: Option<String>,
    pub open_only: Option<bool>,
    pub outside_geofence_only: Option<bool>,
    pub offsite_network_only: Option<bool>,
    pub flagged_only: Option<bool>,
    pub has_photo: Option<bool>,
}

/// Response for the effective attendance method of a company. Also carries the
/// geofence mode (so clients skip the GPS wait when it is 'none') and the
/// company timezone (so clients compute "today" on the company calendar).
#[derive(Debug, Serialize)]
pub struct AttendanceMethodResponse {
    pub method: String,
    pub allow_company_override: bool,
    pub is_company_override: bool,
    /// "none" | "warn" | "enforce"
    pub geofence_mode: String,
    /// "none" | "learn" | "warn" | "enforce". Lets the check-in screen say up
    /// front that office Wi-Fi is required, instead of only after a rejection.
    pub network_mode: String,
    /// "none" | "warn" | "enforce"
    pub device_mode: String,
    pub device_auto_approve_first: bool,
    /// "none" | "optional" | "required"
    pub photo_mode: String,
    pub photo_retention_days: i32,
    pub allow_split_shifts: bool,
    /// IANA timezone the company's attendance days are bucketed in
    pub timezone: String,
    /// Advisory default shift start time (`HH:MM:SS`) for employee check-in UI
    pub shift_start_time: Option<String>,
    /// Advisory default shift grace period in minutes
    pub grace_minutes: Option<i32>,
}

/// Request for the admin backfill of auto-absent marking
#[derive(Debug, Deserialize)]
pub struct AbsentRunRequest {
    /// Local calendar date (company timezone) to mark absences for
    pub date: Date,
}

// ─── Anti-Buddy-Punching: Device Binding, Kiosk Pass, Security & Anomalies ───

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendancePersonalQrToken {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub action: String,
    pub device_id: Option<Uuid>,
    pub cookie_device_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub passkey_id: Option<Uuid>,
    pub user_agent: Option<String>,
    pub used: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreatePersonalQrRequest {
    /// Optional explicit action ("check_in" or "check_out"); inferred from open session if omitted.
    pub action: Option<String>,
    #[serde(default)]
    pub device_proof: Option<DeviceProofRequest>,
}

#[derive(Debug, Serialize)]
pub struct PersonalQrResponse {
    pub token: String,
    pub qr_payload: String,
    pub action: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
    pub ttl_seconds: i64,
}

#[derive(Debug, Deserialize)]
pub struct KioskCheckInRequest {
    pub personal_token: String,
    #[serde(default)]
    pub photo_base64: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct KioskCheckInResponse {
    pub action: String,
    pub employee_name: String,
    pub employee_number: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub timestamp: OffsetDateTime,
    pub status: String,
    pub photo_captured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceSecuritySettings {
    pub device_mode: String,
    pub device_auto_approve_first: bool,
    pub photo_mode: String,
    pub photo_retention_days: i32,
    pub allow_split_shifts: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAttendanceSecuritySettingsRequest {
    pub device_mode: Option<String>,
    pub device_auto_approve_first: Option<bool>,
    pub photo_mode: Option<String>,
    pub photo_retention_days: Option<i32>,
    #[serde(default)]
    pub allow_split_shifts: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DeviceChallengeRequest {
    /// "check_in" | "check_out" | "personal_qr"
    pub purpose: String,
}

#[derive(Debug, Serialize)]
pub struct DeviceChallengeResponse {
    pub challenge_id: Uuid,
    pub nonce: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct EnrollDeviceRequest {
    /// Older browsers enroll P-256 keys without an algorithm identifier.
    pub key_algorithm: Option<String>,
    /// Base64url-encoded 65-byte uncompressed SEC1 P-256 public key
    pub public_key_raw: String,
    pub device_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeAttendanceDevice {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub key_algorithm: String,
    pub public_key_raw: String,
    pub public_key_fingerprint: String,
    pub device_label: String,
    pub user_agent: Option<String>,
    pub cookie_device_id: Option<Uuid>,
    pub status: String,
    pub approved_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub approved_at: Option<OffsetDateTime>,
    pub revoked_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
    pub revoke_reason: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct EmployeeAttendanceDeviceWithEmployee {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub device_label: String,
    pub public_key_fingerprint: String,
    pub user_agent: Option<String>,
    pub status: String,
    pub approved_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub approved_at: Option<OffsetDateTime>,
    pub revoked_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
    pub revoke_reason: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Default, Deserialize)]
pub struct RevokeDeviceRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceAnomaliesQuery {
    pub date_from: Option<Date>,
    pub date_to: Option<Date>,
}

#[derive(Debug, Serialize)]
pub struct AnomalyReportSummary {
    pub flagged_records: i64,
    pub shared_device_incidents: i64,
    pub paired_clusters: i64,
    pub pending_devices: i64,
}

#[derive(Debug, Serialize)]
pub struct SharedDeviceEmployeeEntry {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub check_in_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct SharedDeviceEvent {
    pub local_date: Date,
    pub device_tag: String,
    pub employee_count: i64,
    pub employees: Vec<SharedDeviceEmployeeEntry>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PairedCheckInCluster {
    pub employee_a_id: Uuid,
    pub employee_a_number: String,
    pub employee_a_name: String,
    pub employee_b_id: Uuid,
    pub employee_b_number: String,
    pub employee_b_name: String,
    pub paired_days: i64,
    pub paired_checkout_days: i64,
    pub co_located_days: i64,
    pub avg_gap_seconds: i64,
    pub last_paired_date: Date,
}

#[derive(Debug, Serialize)]
pub struct AttendanceAnomaliesReport {
    pub date_from: Date,
    pub date_to: Date,
    pub summary: AnomalyReportSummary,
    pub shared_device_events: Vec<SharedDeviceEvent>,
    pub paired_checkins: Vec<PairedCheckInCluster>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceBreak {
    pub id: Uuid,
    pub company_id: Uuid,
    pub attendance_record_id: Uuid,
    pub employee_id: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
    pub break_type: String,
    pub notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Default, Deserialize)]
pub struct StartBreakRequest {
    pub break_type: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CurrentBreaksResponse {
    pub attendance_record_id: Option<Uuid>,
    pub open_break: Option<AttendanceBreak>,
    pub breaks: Vec<AttendanceBreak>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceAnomalyDismissal {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_a_id: Uuid,
    pub employee_b_id: Uuid,
    pub employee_a_name: Option<String>,
    pub employee_a_number: Option<String>,
    pub employee_b_name: Option<String>,
    pub employee_b_number: Option<String>,
    pub reason: String,
    pub dismissed_by: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub dismissed_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateAnomalyDismissalRequest {
    pub employee_a_id: Uuid,
    pub employee_b_id: Uuid,
    pub reason: String,
    pub valid_days: Option<i32>,
}
