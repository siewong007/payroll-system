use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

use super::ATTENDANCE_PHOTO_REQUEST_MAX_BYTES;
use crate::core::app_state::AppState;
use crate::handlers::{attendance, attendance_network, geofence, shift, work_schedule};

pub(super) fn kiosk_routes() -> Router<AppState> {
    Router::new()
        .route("/attendance/kiosk/qr", post(attendance::kiosk_qr))
        .route(
            "/attendance/kiosk/verify-pin",
            post(attendance::kiosk_verify_pin),
        )
        .route(
            "/attendance/kiosk/check-in",
            post(attendance::kiosk_check_in)
                .layer(DefaultBodyLimit::max(ATTENDANCE_PHOTO_REQUEST_MAX_BYTES)),
        )
}

pub(super) fn session_ops_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/attendance/qr/generate",
            post(attendance::generate_qr_token),
        )
        .route(
            "/attendance/check-in/qr/claim",
            post(attendance::claim_qr_token),
        )
        .route(
            "/attendance/check-in/qr",
            post(attendance::check_in_qr)
                .layer(DefaultBodyLimit::max(ATTENDANCE_PHOTO_REQUEST_MAX_BYTES)),
        )
        .route(
            "/attendance/check-in/face-id/begin",
            post(attendance::check_in_face_id_begin),
        )
        .route(
            "/attendance/check-in/face-id",
            post(attendance::check_in_face_id)
                .layer(DefaultBodyLimit::max(ATTENDANCE_PHOTO_REQUEST_MAX_BYTES)),
        )
        .route(
            "/attendance/check-in/qr-face-id",
            post(attendance::check_in_qr_face_id)
                .layer(DefaultBodyLimit::max(ATTENDANCE_PHOTO_REQUEST_MAX_BYTES)),
        )
        .route(
            "/attendance/check-out",
            post(attendance::check_out)
                .layer(DefaultBodyLimit::max(ATTENDANCE_PHOTO_REQUEST_MAX_BYTES)),
        )
        .route("/attendance/break/start", post(attendance::start_break))
        .route("/attendance/break/end", post(attendance::end_break))
        .route(
            "/attendance/devices/challenge",
            post(attendance::create_device_challenge),
        )
        .route(
            "/attendance/devices/enroll",
            post(attendance::enroll_device),
        )
        .route(
            "/attendance/personal-qr",
            post(attendance::create_personal_qr),
        )
        .route(
            "/attendance/devices/{id}/approve",
            post(attendance::approve_device),
        )
        .route(
            "/attendance/devices/{id}/revoke",
            post(attendance::revoke_device),
        )
        .route(
            "/attendance/security-settings",
            put(attendance::update_security_settings),
        )
}

pub(super) fn step_up_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/platform/attendance-method",
            get(attendance::get_platform_method).put(attendance::set_platform_method),
        )
        .route(
            "/attendance/kiosks",
            get(attendance::list_kiosk_credentials).post(attendance::create_kiosk_credential),
        )
        .route(
            "/attendance/kiosks/{id}",
            delete(attendance::revoke_kiosk_credential),
        )
}

pub(super) fn export_routes() -> Router<AppState> {
    Router::new()
        .route("/attendance/export", get(attendance::export_attendance))
        .route("/attendance/anomalies", get(attendance::get_anomalies))
        .route(
            "/attendance/monthly/export",
            get(attendance::export_monthly_attendance),
        )
        .route(
            "/attendance/my/monthly/export",
            get(attendance::export_my_monthly_attendance),
        )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        // Effective method for caller's company (any auth)
        .route("/attendance/method", get(attendance::get_attendance_method))
        // Company-level override (admin)
        .route(
            "/attendance/company-method",
            put(attendance::set_company_method),
        )
        // Employee portal (check-in/out routes rate-limited above)
        .route("/attendance/my/today", get(attendance::my_today))
        .route("/attendance/my", get(attendance::my_attendance))
        .route(
            "/attendance/my/monthly",
            get(attendance::my_monthly_attendance),
        )
        .route(
            "/attendance/breaks/current",
            get(attendance::current_breaks),
        )
        .route("/attendance/devices/my", get(attendance::my_devices))
        // Bound devices & security settings (admin; mutations rate-limited above)
        .route("/attendance/devices", get(attendance::list_company_devices))
        .route(
            "/attendance/security-settings",
            get(attendance::get_security_settings),
        )
        // Summary (admin; CSV export & anomalies are in rate_limited_exports)
        .route("/attendance/summary", get(attendance::attendance_summary))
        .route("/attendance/monthly", get(attendance::monthly_attendance))
        // Admin management
        .route("/attendance/records", get(attendance::list_attendance))
        .route(
            "/attendance/records/{id}",
            put(attendance::update_attendance),
        )
        .route("/attendance/manual", post(attendance::manual_attendance))
        .route("/attendance/absent-run", post(attendance::absent_run))
        // Work Schedules
        .route("/work-schedules", get(work_schedule::list_schedules))
        .route(
            "/work-schedules/default",
            get(work_schedule::get_default_schedule).put(work_schedule::upsert_default_schedule),
        )
        .route("/work-schedules/{id}", put(work_schedule::update_schedule))
        // Per-employee shifts & shift templates
        .route(
            "/shift-templates",
            get(shift::list_templates).post(shift::create_template),
        )
        .route(
            "/shift-templates/{id}",
            put(shift::update_template).delete(shift::delete_template),
        )
        .route("/employee-shifts", get(shift::overview))
        .route("/employee-shifts/week", get(shift::week_roster))
        .route("/employee-shifts/dated", put(shift::set_dated_shifts))
        .route("/employee-shifts/copy-week", post(shift::copy_week))
        .route("/employee-shifts/off-days", put(shift::set_off_days))
        .route("/employee-shifts/bulk/preview", post(shift::preview_bulk))
        .route("/employee-shifts/bulk/publish", post(shift::publish_bulk))
        .route("/employee-shifts/swaps", get(shift::list_shift_swaps))
        .route(
            "/employee-shifts/swaps/{id}/approve",
            post(shift::approve_shift_swap),
        )
        .route(
            "/employee-shifts/swaps/{id}/reject",
            post(shift::reject_shift_swap),
        )
        .route(
            "/employee-shifts/{employee_id}",
            get(shift::get_employee).put(shift::save_employee),
        )
        .route(
            "/employee-shifts/{employee_id}/versions/{effective_from}",
            delete(shift::delete_employee_version),
        )
        // Geofencing
        .route(
            "/geofence/locations",
            get(geofence::list_locations).post(geofence::create_location),
        )
        .route(
            "/geofence/locations/{id}",
            put(geofence::update_location).delete(geofence::delete_location),
        )
        .route(
            "/geofence/mode",
            get(geofence::get_mode).put(geofence::set_mode),
        )
        // Attendance networks (gated on ManageAttendanceNetworks inside handler)
        .route(
            "/attendance/networks",
            get(attendance_network::list_networks).post(attendance_network::create_network),
        )
        .route(
            "/attendance/networks/{id}",
            put(attendance_network::update_network).delete(attendance_network::delete_network),
        )
        .route(
            "/attendance/networks/mode",
            get(attendance_network::get_mode).put(attendance_network::set_mode),
        )
        .route(
            "/attendance/networks/candidates",
            get(attendance_network::list_candidates),
        )
        .route(
            "/attendance/networks/candidates/approve",
            post(attendance_network::approve_candidate),
        )
        .route(
            "/attendance/anomalies/dismissals",
            get(attendance::list_anomaly_dismissals).post(attendance::create_anomaly_dismissal),
        )
        .route(
            "/attendance/anomalies/dismissals/{id}",
            delete(attendance::delete_anomaly_dismissal),
        )
        .route(
            "/attendance/networks/candidates/dismiss",
            post(attendance_network::dismiss_candidate),
        )
        .route(
            "/attendance/networks/whoami",
            get(attendance_network::whoami),
        )
}

pub(super) fn import_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/employee-shifts/import/template",
            get(shift::download_roster_template),
        )
        .route(
            "/employee-shifts/import/preview",
            post(shift::preview_roster_import).layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route(
            "/employee-shifts/import/publish",
            post(shift::publish_roster_import).layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
}
