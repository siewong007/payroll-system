use std::collections::HashSet;
use uuid::Uuid;

use super::files;
use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::models::backup::CompanyBackup;

pub(super) const MAX_EMPLOYEE_NUMBER_CHARS: usize = 50;

/// Archive format versions this importer understands. `1.1` added the
/// attendance configuration; `1.2` added Wave 1–4 tables (TP1/CP38/opening balances,
/// shift templates/schedules/dated overrides/off days, holiday exceptions, merit,
/// networks, and user groups). Older archives remain restorable.
pub(super) const SUPPORTED_FORMAT_VERSIONS: [&str; 3] = ["1.0", "1.1", "1.2"];

/// `companies.geofence_mode` values permitted by `companies_geofence_mode_check`.
pub(super) const GEOFENCE_MODES: [&str; 3] = ["none", "warn", "enforce"];

/// `companies.attendance_network_mode` values permitted by
/// `companies_attendance_network_mode_check`.
const NETWORK_MODES: [&str; 4] = ["none", "learn", "warn", "enforce"];

/// `companies.attendance_method` values permitted by
/// `companies_attendance_method_check`. NULL is also legal (nothing configured).
pub(super) const ATTENDANCE_METHODS: [&str; 3] = ["qr_code", "face_id", "qr_and_face_id"];
const DEVICE_MODES: [&str; 3] = ["none", "warn", "enforce"];
const PHOTO_MODES: [&str; 3] = ["none", "optional", "required"];
const PAYSLIP_PDF_PASSWORD_MODES: [&str; 2] = ["none", "ic_last6"];
const FESTIVE_THEMES: [&str; 8] = [
    "inherit",
    "none",
    "auto",
    "christmas",
    "new_year",
    "chinese_new_year",
    "hari_raya",
    "deepavali",
];

/// The canonical spelling of `value` if it is one of `allowed`, else `None`.
///
/// Both columns are CHECK-constrained, so an archive carrying anything else
/// would abort the restore with a bare 23514 — a 500 the admin cannot act on.
pub(super) fn sanitize_choice(value: &str, allowed: &[&'static str]) -> Option<&'static str> {
    allowed.iter().copied().find(|choice| *choice == value)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum AccountImportOutcome {
    Created,
    LinkedExisting,
    SkippedDeleted,
    SkippedConflicting,
}

pub(super) fn normalize_employee_number_for_import(
    employee_number: &str,
    is_deleted: bool,
    employee_index: usize,
) -> AppResult<String> {
    let normalized = if is_deleted {
        employee_number
            .rsplit_once("_DEL_")
            .filter(|(_, suffix)| Uuid::parse_str(suffix).is_ok())
            .map_or(employee_number, |(original, _)| original)
    } else {
        employee_number
    };

    if normalized.chars().count() > MAX_EMPLOYEE_NUMBER_CHARS {
        return Err(AppError::BadRequest(format!(
            "Invalid backup: employees[{employee_index}].employee_number exceeds the {MAX_EMPLOYEE_NUMBER_CHARS}-character limit"
        )));
    }

    Ok(normalized.to_owned())
}

/// Bring the archive's attendance configuration inside what the database will
/// accept, naming every value that had to be replaced.
///
/// Three guards stand between an archive and these columns: migration 1015's
/// `assert_valid_timezone` trigger on both `companies` and
/// `company_work_schedules`, and the two CHECK constraints on `companies`. A
/// hand-edited archive — or an honest one written before a zone was retired from
/// tzdata — would otherwise surface as a bare 500 mid-restore. Falling back is
/// the right failure mode for a restore, but it must not be silent: the tenant
/// would be quietly relocated to MYT and would have no way to know.
///
/// `None` is left as `None` throughout. It means "this archive predates capture",
/// which the caller treats quite differently from a value it rejected.
pub(super) fn sanitize_attendance_config(backup: &mut CompanyBackup, warnings: &mut Vec<String>) {
    let company = &mut backup.company;

    if let Some(stored) = company.timezone.as_deref()
        && timezone::parse(stored).is_none()
    {
        warnings.push(format!(
            "Backup timezone \"{stored}\" is not a recognised IANA zone; the restored company uses {} instead.",
            timezone::DEFAULT_TIMEZONE
        ));
        company.timezone = Some(timezone::DEFAULT_TIMEZONE.to_owned());
    }

    if let Some(stored) = company.geofence_mode.as_deref()
        && sanitize_choice(stored, &GEOFENCE_MODES).is_none()
    {
        warnings.push(format!(
            "Backup geofence mode \"{stored}\" is not one of none/warn/enforce; geofencing is left off on the restored company."
        ));
        company.geofence_mode = Some("none".to_owned());
    }

    if let Some(stored) = company.attendance_network_mode.as_deref()
        && sanitize_choice(stored, &NETWORK_MODES).is_none()
    {
        warnings.push(format!(
            "Backup attendance network mode \"{stored}\" is not one of none/learn/warn/enforce; network binding is left off on the restored company."
        ));
        company.attendance_network_mode = Some("none".to_owned());
    }

    if let Some(stored) = company.attendance_method.as_deref()
        && sanitize_choice(stored, &ATTENDANCE_METHODS).is_none()
    {
        warnings.push(format!(
            "Backup attendance method \"{stored}\" is not one of qr_code/face_id/qr_and_face_id; the restored company has no attendance method set."
        ));
        company.attendance_method = None;
    }

    if let Some(stored) = company.attendance_device_mode.as_deref()
        && sanitize_choice(stored, &DEVICE_MODES).is_none()
    {
        warnings.push(format!(
            "Backup attendance device mode \"{stored}\" is not one of none/warn/enforce; device binding is left off on the restored company."
        ));
        company.attendance_device_mode = Some("none".to_owned());
    }

    if let Some(stored) = company.attendance_photo_mode.as_deref()
        && sanitize_choice(stored, &PHOTO_MODES).is_none()
    {
        warnings.push(format!(
            "Backup attendance photo mode \"{stored}\" is not one of none/optional/required; photo audit is left off on the restored company."
        ));
        company.attendance_photo_mode = Some("none".to_owned());
    }

    if let Some(days) = company.attendance_photo_retention_days
        && !(7..=90).contains(&days)
    {
        warnings.push(format!(
            "Backup attendance photo retention ({days} days) is out of range (7–90); reset to 30 days."
        ));
        company.attendance_photo_retention_days = Some(30);
    }

    if let Some(stored) = company.payslip_pdf_password_mode.as_deref()
        && sanitize_choice(stored, &PAYSLIP_PDF_PASSWORD_MODES).is_none()
    {
        warnings.push(format!(
            "Backup payslip PDF password mode \"{stored}\" is invalid; reset to none."
        ));
        company.payslip_pdf_password_mode = Some("none".to_owned());
    }

    if let Some(stored) = company.festive_theme.as_deref()
        && sanitize_choice(stored, &FESTIVE_THEMES).is_none()
    {
        warnings.push(format!(
            "Backup festive theme \"{stored}\" is invalid; reset to inherit."
        ));
        company.festive_theme = Some("inherit".to_owned());
    }

    if let Some(url) = company.logo_url.as_deref()
        && !url.is_empty()
    {
        let valid_upload = url
            .strip_prefix("/api/uploads/")
            .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'));
        let valid_https = url.len() > 8 && url[..8].eq_ignore_ascii_case("https://");
        if url.contains("..") || url.contains('\\') || (!valid_upload && !valid_https) {
            warnings.push(
                "Backup company logo_url failed scheme/path validation and was cleared.".to_owned(),
            );
            company.logo_url = None;
        }
    }

    for schedule in &mut backup.company_work_schedules {
        if timezone::parse(&schedule.timezone).is_none() {
            warnings.push(format!(
                "Work schedule \"{}\" carries timezone \"{}\", which is not a recognised IANA zone; it is restored on {} instead.",
                files::short_label(&schedule.name),
                schedule.timezone,
                timezone::DEFAULT_TIMEZONE
            ));
            schedule.timezone = timezone::DEFAULT_TIMEZONE.to_owned();
        }
    }
}

pub(super) fn referenced_backup_file_keys(backup: &CompanyBackup) -> HashSet<&str> {
    let mut keys = HashSet::new();
    for d in &backup.documents {
        if !d.file_url.is_empty() {
            keys.insert(d.file_url.as_str());
        }
    }
    for lr in &backup.leave_requests {
        if let Some(url) = lr.attachment_url.as_deref()
            && !url.is_empty()
        {
            keys.insert(url);
        }
    }
    for c in &backup.claims {
        if let Some(url) = c.receipt_url.as_deref()
            && !url.is_empty()
        {
            keys.insert(url);
        }
    }
    if let Some(url) = backup.company.logo_url.as_deref()
        && !url.is_empty()
    {
        keys.insert(url);
    }
    keys
}

pub(super) fn validate_backup_row_caps(backup: &CompanyBackup) -> AppResult<()> {
    const MAX_EMPLOYEES: usize = 20_000;
    const MAX_TABLE_ROWS: usize = 100_000;
    const MAX_DETAIL_ROWS: usize = 500_000;
    const MAX_FILES: usize = 10_000;

    if backup.employees.len() > MAX_EMPLOYEES {
        return Err(AppError::BadRequest(format!(
            "Backup exceeds maximum supported employee count ({MAX_EMPLOYEES})"
        )));
    }
    if backup.files.len() > MAX_FILES {
        return Err(AppError::BadRequest(format!(
            "Backup exceeds maximum supported embedded file count ({MAX_FILES})"
        )));
    }
    for (name, len) in [
        ("payroll_groups", backup.payroll_groups.len()),
        ("employee_allowances", backup.employee_allowances.len()),
        ("salary_history", backup.salary_history.len()),
        ("tp3_records", backup.tp3_records.len()),
        ("leave_types", backup.leave_types.len()),
        ("leave_balances", backup.leave_balances.len()),
        ("leave_requests", backup.leave_requests.len()),
        ("claims", backup.claims.len()),
        ("overtime_applications", backup.overtime_applications.len()),
        ("payroll_runs", backup.payroll_runs.len()),
        ("payroll_items", backup.payroll_items.len()),
        ("payroll_entries", backup.payroll_entries.len()),
        ("document_categories", backup.document_categories.len()),
        ("documents", backup.documents.len()),
        ("teams", backup.teams.len()),
        ("team_members", backup.team_members.len()),
        ("holidays", backup.holidays.len()),
        ("working_day_config", backup.working_day_config.len()),
        ("email_templates", backup.email_templates.len()),
        ("company_settings", backup.company_settings.len()),
        (
            "company_work_schedules",
            backup.company_work_schedules.len(),
        ),
        ("company_locations", backup.company_locations.len()),
        ("code_items", backup.code_items.len()),
        ("pay_components", backup.pay_components.len()),
        ("employee_tp1_claims", backup.employee_tp1_claims.len()),
        (
            "employee_cp38_directives",
            backup.employee_cp38_directives.len(),
        ),
        (
            "payroll_opening_balance_batches",
            backup.payroll_opening_balance_batches.len(),
        ),
        (
            "employee_opening_balances",
            backup.employee_opening_balances.len(),
        ),
        ("shift_templates", backup.shift_templates.len()),
        (
            "employee_work_schedules",
            backup.employee_work_schedules.len(),
        ),
        (
            "employee_shift_off_days",
            backup.employee_shift_off_days.len(),
        ),
        ("employee_dated_shifts", backup.employee_dated_shifts.len()),
        ("holiday_exceptions", backup.holiday_exceptions.len()),
        ("merit_items", backup.merit_items.len()),
        ("merit_entries", backup.merit_entries.len()),
        ("company_networks", backup.company_networks.len()),
        ("user_groups", backup.user_groups.len()),
        (
            "user_group_permissions",
            backup.user_group_permissions.len(),
        ),
        ("approval_rules", backup.approval_rules.len()),
        ("approval_delegations", backup.approval_delegations.len()),
        (
            "employee_change_requests",
            backup.employee_change_requests.len(),
        ),
        ("shift_swaps", backup.shift_swaps.len()),
        (
            "attendance_anomaly_dismissals",
            backup.attendance_anomaly_dismissals.len(),
        ),
    ] {
        if len > MAX_TABLE_ROWS {
            return Err(AppError::BadRequest(format!(
                "Backup table '{name}' exceeds maximum supported row count ({MAX_TABLE_ROWS})"
            )));
        }
    }
    if backup.payroll_item_details.len() > MAX_DETAIL_ROWS {
        return Err(AppError::BadRequest(format!(
            "Backup table 'payroll_item_details' exceeds maximum supported row count ({MAX_DETAIL_ROWS})"
        )));
    }
    if let Some(divisor) = backup.company.unpaid_leave_divisor
        && !(1..=31).contains(&divisor)
    {
        return Err(AppError::BadRequest(format!(
            "Invalid backup: company.unpaid_leave_divisor ({divisor}) must be between 1 and 31"
        )));
    }
    for (index, pr) in backup.payroll_runs.iter().enumerate() {
        if let Some(mode) = pr.calculation_mode.as_deref() {
            match mode {
                "engine" => {}
                "external_verified" => {
                    let sys_ok = pr
                        .external_source_system
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty());
                    let sha_ok = pr.external_source_sha256.as_deref().is_some_and(|s| {
                        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                    });
                    if !sys_ok || !sha_ok {
                        return Err(AppError::BadRequest(format!(
                            "Invalid backup: payroll_runs[{index}] with calculation_mode 'external_verified' requires valid source system and sha256"
                        )));
                    }
                }
                _ => {
                    return Err(AppError::BadRequest(format!(
                        "Invalid backup: payroll_runs[{index}] has unsupported calculation_mode '{mode}'"
                    )));
                }
            }
        }
    }
    Ok(())
}
