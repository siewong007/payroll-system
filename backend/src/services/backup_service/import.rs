use std::collections::{HashMap, HashSet};

use chrono::Utc;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::files;
use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::core::upload_path;
use crate::models::audit::AuditRequestMeta;
use crate::models::backup::{CompanyBackup, ImportResult};
use crate::repositories::{
    backup as backup_repo, companies, mfa_challenges, refresh_tokens, user_companies,
    user_sessions, users,
};
use crate::services::audit_service;

const MAX_EMPLOYEE_NUMBER_CHARS: usize = 50;

/// Archive format versions this importer understands. `1.1` added the
/// attendance configuration; `1.0` archives are still restorable and are simply
/// unable to speak to it.
const SUPPORTED_FORMAT_VERSIONS: [&str; 2] = ["1.0", "1.1"];

/// `companies.geofence_mode` values permitted by `companies_geofence_mode_check`.
const GEOFENCE_MODES: [&str; 3] = ["none", "warn", "enforce"];

/// `companies.attendance_network_mode` values permitted by
/// `companies_attendance_network_mode_check`.
const NETWORK_MODES: [&str; 4] = ["none", "learn", "warn", "enforce"];

/// `companies.attendance_method` values permitted by
/// `companies_attendance_method_check`. NULL is also legal (nothing configured).
const ATTENDANCE_METHODS: [&str; 3] = ["qr_code", "face_id", "qr_and_face_id"];
const DEVICE_MODES: [&str; 3] = ["none", "warn", "enforce"];
const PHOTO_MODES: [&str; 3] = ["none", "optional", "required"];

/// The canonical spelling of `value` if it is one of `allowed`, else `None`.
///
/// Both columns are CHECK-constrained, so an archive carrying anything else
/// would abort the restore with a bare 23514 — a 500 the admin cannot act on.
fn sanitize_choice(value: &str, allowed: &[&'static str]) -> Option<&'static str> {
    allowed.iter().copied().find(|choice| *choice == value)
}

#[derive(Debug, PartialEq, Eq)]
enum AccountImportOutcome {
    Created,
    LinkedExisting,
    SkippedDeleted,
    SkippedConflicting,
}

fn importable_employee_email(
    email: Option<&str>,
    is_active: Option<bool>,
    is_deleted: bool,
) -> Option<&str> {
    if is_deleted || is_active == Some(false) {
        return None;
    }

    email.map(str::trim).filter(|email| !email.is_empty())
}

async fn provision_imported_employee_account_with_hash(
    conn: &mut PgConnection,
    employee_id: Uuid,
    company_id: Uuid,
    full_name: &str,
    email: &str,
    precomputed_hash: Option<&str>,
) -> AppResult<AccountImportOutcome> {
    if let Some(existing) = users::find_by_email(&mut *conn, email).await? {
        // A super-admin deletion is a tombstone, not an invitation for a backup
        // restore to recreate access.
        if existing.is_deleted {
            return Ok(AccountImportOutcome::SkippedDeleted);
        }

        // Only reconnect the employee-only account already owned by this exact
        // company. Never repurpose another company's account (or a privileged
        // account) because a backup happens to contain the same email address.
        if existing.roles.as_slice() != ["employee"] || existing.company_id != Some(company_id) {
            return Ok(AccountImportOutcome::SkippedConflicting);
        }

        users::link_to_employee(&mut *conn, employee_id, company_id, existing.id).await?;
        user_companies::insert(&mut *conn, existing.id, company_id).await?;
        return Ok(AccountImportOutcome::LinkedExisting);
    }

    // Backups intentionally exclude credentials. Give the account an unknowable,
    // random temporary secret and require the employee to use Forgot Password.
    let owned_hash;
    let password_hash = match precomputed_hash {
        Some(h) => h,
        None => {
            let temporary_secret = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
            owned_hash = crate::services::auth_service::hash_password(&temporary_secret).await?;
            &owned_hash
        }
    };
    let user_id = Uuid::now_v7();

    users::insert_employee_user(
        &mut *conn,
        user_id,
        email,
        password_hash,
        full_name,
        company_id,
        employee_id,
    )
    .await?;
    user_companies::insert(&mut *conn, user_id, company_id).await?;

    Ok(AccountImportOutcome::Created)
}

/// Resolve an archive-relative id to the id this restore minted for it.
///
/// Fail closed. An id that is absent from the archive is not "already correct" —
/// it names a row this restore does not own. Passing it through verbatim (the
/// old `unwrap_or(&old)`) let a hand-edited archive attach rows to another
/// tenant's employees, and `employee_allowances` in particular has no other
/// writer in the system: a recurring line appended there is picked up and paid
/// by the victim's next payroll run, because `recurring_allowance_totals`
/// filters on `employee_id` alone.
///
/// Type confusion is left to the database. `remap` is one flat namespace, so a
/// forged archive can still point `employee_allowances.employee_id` at an
/// exported *leave type* id; that resolves to a real minted id of the wrong
/// kind and is then rejected by the foreign key to `employees`.
fn remap_id(remap: &HashMap<Uuid, Uuid>, old: Uuid, field: &str) -> AppResult<Uuid> {
    remap.get(&old).copied().ok_or_else(|| {
        AppError::BadRequest(format!(
            "Invalid backup: {field} references {old}, which is not part of this backup"
        ))
    })
}

/// The URL a restored row should carry, or `None` when the link cannot be
/// honoured and has to be cleared.
///
/// Three cases. A local upload whose blob travelled with the archive is pointed
/// at the server-generated name that blob will be written under. An external
/// http(s) link survives verbatim — no file of ours is involved. Everything else
/// is dropped, including a `/api/uploads/<name>` whose blob is *absent*: uploads
/// share one flat directory, so keeping such a link would leave the restored
/// tenant pointing at whatever another tenant happens to have stored under that
/// name.
fn restored_attachment_url(plan: &files::RestorePlan, stored_url: &str) -> Option<String> {
    if let Some(rewritten) = plan.rewritten_url(stored_url) {
        return Some(rewritten.to_owned());
    }

    match upload_path::local_upload_path(stored_url) {
        Ok(None) if upload_path::validate_file_url(stored_url).is_ok() => {
            Some(stored_url.to_owned())
        }
        _ => None,
    }
}

/// Why a link was cleared, in terms the admin reading `ImportResult` can act on.
fn dropped_link_reason(plan: &files::RestorePlan, stored_url: &str) -> &'static str {
    if plan.is_dropped(stored_url) {
        "the file travelled with the backup but failed validation or carries an unsupported file extension"
    } else if stored_url.starts_with(upload_path::UPLOAD_URL_PREFIX) {
        "the file itself is not included in this backup"
    } else {
        "the stored link is neither an uploaded file nor an https:// address"
    }
}

/// Point every attachment-carrying row at the file this restore will actually
/// write, and report every link it has to break.
///
/// A cleared link is a visible loss for the tenant, so it is never silent — the
/// alternative was persisting an archive-supplied path, which is what let a
/// forged backup name any file on the host.
fn rewrite_attachment_urls(backup: &mut CompanyBackup, plan: &files::RestorePlan) -> Vec<String> {
    let mut broken = Vec::new();

    for (index, document) in backup.documents.iter_mut().enumerate() {
        // `documents.file_url` is NOT NULL, so a link that cannot be honoured
        // becomes an empty string. A row that already carried none stays silent:
        // only a link this restore actually breaks is worth reporting.
        if document.file_url.is_empty() {
            continue;
        }
        let stored_url = document.file_url.clone();
        match restored_attachment_url(plan, &stored_url) {
            Some(url) => document.file_url = url,
            None => {
                document.file_url = String::new();
                broken.push(format!(
                    "documents[{index}] \"{}\" lost its file link: {}.",
                    files::short_label(&document.title),
                    dropped_link_reason(plan, &stored_url)
                ));
            }
        }
    }

    for (index, leave_request) in backup.leave_requests.iter_mut().enumerate() {
        let Some(stored_url) = leave_request.attachment_url.clone() else {
            continue;
        };
        match restored_attachment_url(plan, &stored_url) {
            Some(url) => leave_request.attachment_url = Some(url),
            None => {
                leave_request.attachment_url = None;
                leave_request.attachment_name = None;
                broken.push(format!(
                    "leave_requests[{index}] lost its attachment: {}.",
                    dropped_link_reason(plan, &stored_url)
                ));
            }
        }
    }

    for (index, claim) in backup.claims.iter_mut().enumerate() {
        let Some(stored_url) = claim.receipt_url.clone() else {
            continue;
        };
        match restored_attachment_url(plan, &stored_url) {
            Some(url) => claim.receipt_url = Some(url),
            None => {
                claim.receipt_url = None;
                claim.receipt_file_name = None;
                broken.push(format!(
                    "claims[{index}] \"{}\" lost its receipt: {}.",
                    files::short_label(&claim.title),
                    dropped_link_reason(plan, &stored_url)
                ));
            }
        }
    }

    if let Some(stored_url) = backup.company.logo_url.clone() {
        if stored_url.is_empty() {
            backup.company.logo_url = None;
        } else {
            match restored_attachment_url(plan, &stored_url) {
                Some(url) => backup.company.logo_url = Some(url),
                None => {
                    backup.company.logo_url = None;
                    broken.push(format!(
                        "company.logo_url lost its file link: {}.",
                        dropped_link_reason(plan, &stored_url)
                    ));
                }
            }
        }
    }

    broken
}

fn normalize_employee_number_for_import(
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
fn sanitize_attendance_config(backup: &mut CompanyBackup, warnings: &mut Vec<String>) {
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

fn referenced_backup_file_keys(backup: &CompanyBackup) -> HashSet<&str> {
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

fn validate_backup_row_caps(backup: &CompanyBackup) -> AppResult<()> {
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
    Ok(())
}

pub async fn import_company(
    pool: &PgPool,
    mut backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    importing_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ImportResult> {
    if !SUPPORTED_FORMAT_VERSIONS.contains(&backup.metadata.format_version.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Unsupported backup format version: {}. Expected one of {}",
            backup.metadata.format_version,
            SUPPORTED_FORMAT_VERSIONS.join(", ")
        )));
    }
    validate_backup_row_caps(&backup)?;

    let mut warnings = Vec::new();

    // Validate and decode only blobs referenced by imported rows BEFORE rewriting
    // URLs so rejected blobs never leave dangling `/api/uploads/<name>` references.
    let mut file_plan = {
        let referenced = referenced_backup_file_keys(&backup);
        files::plan_restore_referenced(&backup.files, Some(&referenced))
    };
    let (validated_blobs, pre_blob_warnings) =
        files::decode_and_validate_blobs(&backup.files, &file_plan);
    file_plan.retain_only_validated(&validated_blobs);
    let broken_links = rewrite_attachment_urls(&mut backup, &file_plan);

    // Also above `pool.begin()`: every value the archive supplies for a
    // CHECK-constrained or trigger-guarded column is brought inside what the
    // database accepts before the transaction that would otherwise abort on it.
    sanitize_attendance_config(&mut backup, &mut warnings);

    for (index, employee) in backup.employees.iter_mut().enumerate() {
        employee.employee_number = normalize_employee_number_for_import(
            &employee.employee_number,
            employee.deleted_at.is_some(),
            index,
        )?;
    }

    let (new_company_id, new_company_name, is_overwrite) = match target_company_id {
        Some(target_company_id) => {
            let target_company_name = backup_repo::company_name(pool, target_company_id)
                .await?
                .ok_or_else(|| AppError::NotFound("Import target company not found".into()))?;
            (target_company_id, target_company_name, true)
        }
        None => {
            if backup_repo::company_name_exists(pool, &backup.company.name).await? {
                return Err(AppError::Conflict(format!(
                    "A company named \"{}\" already exists. Select it as the restore target to overwrite it.",
                    backup.company.name
                )));
            }
            (Uuid::now_v7(), backup.company.name.clone(), false)
        }
    };

    let mut remap = HashMap::new();
    remap.insert(backup.company.id, new_company_id);

    for pg in &backup.payroll_groups {
        remap.insert(pg.id, Uuid::now_v7());
    }
    for e in &backup.employees {
        remap.insert(e.id, Uuid::now_v7());
    }
    for a in &backup.employee_allowances {
        remap.insert(a.id, Uuid::now_v7());
    }
    for s in &backup.salary_history {
        remap.insert(s.id, Uuid::now_v7());
    }
    for t in &backup.tp3_records {
        remap.insert(t.id, Uuid::now_v7());
    }
    for lt in &backup.leave_types {
        remap.insert(lt.id, Uuid::now_v7());
    }
    for lb in &backup.leave_balances {
        remap.insert(lb.id, Uuid::now_v7());
    }
    for lr in &backup.leave_requests {
        remap.insert(lr.id, Uuid::now_v7());
    }
    for c in &backup.claims {
        remap.insert(c.id, Uuid::now_v7());
    }
    for o in &backup.overtime_applications {
        remap.insert(o.id, Uuid::now_v7());
    }
    for pr in &backup.payroll_runs {
        remap.insert(pr.id, Uuid::now_v7());
    }
    for pi in &backup.payroll_items {
        remap.insert(pi.id, Uuid::now_v7());
    }
    for pid in &backup.payroll_item_details {
        remap.insert(pid.id, Uuid::now_v7());
    }
    for pe in &backup.payroll_entries {
        remap.insert(pe.id, Uuid::now_v7());
    }
    for dc in &backup.document_categories {
        remap.insert(dc.id, Uuid::now_v7());
    }
    for d in &backup.documents {
        remap.insert(d.id, Uuid::now_v7());
    }
    for t in &backup.teams {
        remap.insert(t.id, Uuid::now_v7());
    }
    for tm in &backup.team_members {
        remap.insert(tm.id, Uuid::now_v7());
    }
    for h in &backup.holidays {
        remap.insert(h.id, Uuid::now_v7());
    }
    for w in &backup.working_day_config {
        remap.insert(w.id, Uuid::now_v7());
    }
    for et in &backup.email_templates {
        remap.insert(et.id, Uuid::now_v7());
    }
    for cs in &backup.company_settings {
        remap.insert(cs.id, Uuid::now_v7());
    }
    for ws in &backup.company_work_schedules {
        remap.insert(ws.id, Uuid::now_v7());
    }
    for loc in &backup.company_locations {
        remap.insert(loc.id, Uuid::now_v7());
    }

    // `remap` is complete from here on; every id the importer writes is either
    // minted above or `new_company_id`. The field label is what makes a
    // rejection diagnosable, so it names `<table>.<column>`. A rejection part-way
    // through the insert block propagates out before `tx.commit()`, so the
    // partial restore is rolled back and no files are written.
    let r = |old: Uuid, field: &str| -> AppResult<Uuid> { remap_id(&remap, old, field) };
    let ro = |old: Option<Uuid>, field: &str| -> AppResult<Option<Uuid>> {
        old.map(|id| remap_id(&remap, id, field)).transpose()
    };

    // Pre-hash one temporary locked portal password off-thread *before* starting
    // the DB tx (batched email check so N-employee restores take O(1) DB + CPU).
    let normalized_emails: Vec<String> = backup
        .employees
        .iter()
        .filter_map(|e| {
            importable_employee_email(e.email.as_deref(), e.is_active, e.deleted_at.is_some())
                .map(|email| email.to_ascii_lowercase())
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let existing_emails = users::find_existing_normalized_emails(pool, &normalized_emails).await?;
    let needs_any_new_account = normalized_emails
        .iter()
        .any(|email| !existing_emails.contains(email));
    let shared_placeholder_hash: Option<String> = if needs_any_new_account {
        Some(
            tokio::task::spawn_blocking(|| {
                let secret = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
                bcrypt::hash(&secret, 12)
                    .map_err(|e| AppError::Internal(format!("Failed to hash password: {e}")))
            })
            .await
            .map_err(|e| AppError::Internal(format!("Password hashing task failed: {e}")))??,
        )
    } else {
        None
    };

    let mut tx = pool.begin().await?;
    let mut accounts_created = 0usize;
    let mut accounts_linked = 0usize;
    let mut deleted_accounts_skipped = 0usize;
    let mut conflicting_accounts_skipped = 0usize;
    let now = Utc::now();

    // Captured before the wipe destroys the employee rows these point at, and
    // swept once the employee loop has had its chance to re-link them. Empty on
    // a restore-as-new: a company minted moments ago owns no logins.
    let orphan_candidates = if is_overwrite {
        backup_repo::employee_linked_login_ids(&mut *tx, new_company_id).await?
    } else {
        Vec::new()
    };
    let replaced_uploads = if is_overwrite {
        let locked_name = backup_repo::lock_company_for_update(&mut *tx, new_company_id)
            .await?
            .ok_or_else(|| AppError::NotFound("Import target company not found".into()))?;
        warnings.push(format!(
            "Target company \"{locked_name}\" data was overwritten from backup \"{}\".",
            backup.company.name,
        ));
        // The shared wipe order, not a second hand-maintained copy. The copy
        // this replaces deleted `email_templates` before `email_logs`, so an
        // overwrite restore raised 23503 on its second statement for any tenant
        // that had sent a templated letter. Routing through the shared helper
        // also clears `notifications` and `bulk_import_sessions`, neither of
        // which is in `CompanyBackup` and both of which point at entities being
        // replaced wholesale.
        let removed_uploads = companies::delete_company_data(&mut tx, new_company_id).await?;
        backup_repo::update_company(&mut *tx, new_company_id, &backup.company, now).await?;
        removed_uploads
    } else {
        backup.company.auto_absent_last_run_date = None;
        backup_repo::insert_company(&mut *tx, new_company_id, &backup.company).await?;
        Vec::new()
    };

    for pg in &backup.payroll_groups {
        backup_repo::insert_payroll_group(
            &mut *tx,
            r(pg.id, "payroll_groups.id")?,
            new_company_id,
            pg,
        )
        .await?;
    }
    for e in &backup.employees {
        let employee_id = r(e.id, "employees.id")?;
        backup_repo::insert_employee(
            &mut *tx,
            employee_id,
            new_company_id,
            ro(e.payroll_group_id, "employees.payroll_group_id")?,
            e,
        )
        .await?;

        if let Some(email) =
            importable_employee_email(e.email.as_deref(), e.is_active, e.deleted_at.is_some())
        {
            let normalized_email = email.to_ascii_lowercase();
            let pre_hash = if existing_emails.contains(&normalized_email) {
                None
            } else {
                shared_placeholder_hash.as_deref()
            };
            match provision_imported_employee_account_with_hash(
                &mut tx,
                employee_id,
                new_company_id,
                &e.full_name,
                email,
                pre_hash,
            )
            .await?
            {
                AccountImportOutcome::Created => accounts_created += 1,
                AccountImportOutcome::LinkedExisting => accounts_linked += 1,
                AccountImportOutcome::SkippedDeleted => deleted_accounts_skipped += 1,
                AccountImportOutcome::SkippedConflicting => conflicting_accounts_skipped += 1,
            }
        }
    }

    // The employee loop above is where surviving accounts get re-attached, so
    // the sweep runs after it: anything still unlinked belonged to an employee
    // this restore destroyed and did not bring back. Their live sessions and
    // refresh tokens are user-scoped and survive the wipe untouched, so an
    // already-signed-in orphan would otherwise keep refreshing indefinitely.
    let deactivated = backup_repo::deactivate_unlinked_logins(&mut *tx, &orphan_candidates).await?;
    for user_id in &deactivated {
        user_sessions::revoke_all_for_user(&mut *tx, *user_id).await?;
        refresh_tokens::revoke_all_for_user(&mut *tx, *user_id).await?;
        mfa_challenges::revoke_for_user(&mut *tx, *user_id).await?;
        crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, *user_id).await?;
    }

    for a in &backup.employee_allowances {
        backup_repo::insert_employee_allowance(
            &mut *tx,
            r(a.id, "employee_allowances.id")?,
            r(a.employee_id, "employee_allowances.employee_id")?,
            new_company_id,
            a,
        )
        .await?;
    }
    for s in &backup.salary_history {
        backup_repo::insert_salary_history(
            &mut *tx,
            r(s.id, "salary_history.id")?,
            r(s.employee_id, "salary_history.employee_id")?,
            new_company_id,
            s,
        )
        .await?;
    }
    for t in &backup.tp3_records {
        backup_repo::insert_tp3_record(
            &mut *tx,
            r(t.id, "tp3_records.id")?,
            r(t.employee_id, "tp3_records.employee_id")?,
            new_company_id,
            t,
        )
        .await?;
    }
    for lt in &backup.leave_types {
        backup_repo::insert_leave_type(&mut *tx, r(lt.id, "leave_types.id")?, new_company_id, lt)
            .await?;
    }
    let mut clamped_leave_balances = 0usize;
    for lb in &backup.leave_balances {
        let mut sanitized_lb = crate::models::backup::LeaveBalanceExport {
            id: lb.id,
            employee_id: lb.employee_id,
            leave_type_id: lb.leave_type_id,
            year: lb.year,
            entitled_days: lb.entitled_days,
            taken_days: lb.taken_days,
            pending_days: lb.pending_days,
            carried_forward: lb.carried_forward,
            created_at: lb.created_at,
            updated_at: lb.updated_at,
        };
        let mut clamped = false;
        for val in [
            &mut sanitized_lb.entitled_days,
            &mut sanitized_lb.taken_days,
            &mut sanitized_lb.pending_days,
            &mut sanitized_lb.carried_forward,
        ] {
            if *val < rust_decimal::Decimal::ZERO {
                *val = rust_decimal::Decimal::ZERO;
                clamped = true;
            }
        }
        if clamped {
            clamped_leave_balances += 1;
        }
        backup_repo::insert_leave_balance(
            &mut *tx,
            r(sanitized_lb.id, "leave_balances.id")?,
            r(sanitized_lb.employee_id, "leave_balances.employee_id")?,
            r(sanitized_lb.leave_type_id, "leave_balances.leave_type_id")?,
            &sanitized_lb,
        )
        .await?;
    }
    if clamped_leave_balances > 0 {
        warnings.push(format!(
            "Clamped negative day balance(s) to 0 in {clamped_leave_balances} legacy leave balance row(s)."
        ));
    }
    for lr in &backup.leave_requests {
        backup_repo::insert_leave_request(
            &mut *tx,
            r(lr.id, "leave_requests.id")?,
            r(lr.employee_id, "leave_requests.employee_id")?,
            new_company_id,
            r(lr.leave_type_id, "leave_requests.leave_type_id")?,
            lr,
        )
        .await?;
    }
    for pr in &backup.payroll_runs {
        backup_repo::insert_payroll_run(
            &mut *tx,
            r(pr.id, "payroll_runs.id")?,
            new_company_id,
            r(pr.payroll_group_id, "payroll_runs.payroll_group_id")?,
            pr,
        )
        .await?;
    }
    for cl in &backup.claims {
        backup_repo::insert_claim(
            &mut *tx,
            r(cl.id, "claims.id")?,
            r(cl.employee_id, "claims.employee_id")?,
            new_company_id,
            ro(cl.payroll_run_id, "claims.payroll_run_id")?,
            cl,
        )
        .await?;
    }
    for ot in &backup.overtime_applications {
        backup_repo::insert_overtime(
            &mut *tx,
            r(ot.id, "overtime_applications.id")?,
            r(ot.employee_id, "overtime_applications.employee_id")?,
            new_company_id,
            ro(ot.payroll_run_id, "overtime_applications.payroll_run_id")?,
            ot,
        )
        .await?;
    }
    let emp_by_old_id: HashMap<Uuid, &crate::models::backup::EmployeeExport> =
        backup.employees.iter().map(|e| (e.id, e)).collect();
    for pi in &backup.payroll_items {
        let (bank_name, bank_account_number, bank_account_type) =
            if pi.bank_name.is_none() && pi.bank_account_number.is_none() {
                match emp_by_old_id.get(&pi.employee_id) {
                    Some(e) => (
                        e.bank_name.as_deref(),
                        e.bank_account_number.as_deref(),
                        e.bank_account_type.as_deref(),
                    ),
                    None => (
                        pi.bank_name.as_deref(),
                        pi.bank_account_number.as_deref(),
                        pi.bank_account_type.as_deref(),
                    ),
                }
            } else {
                (
                    pi.bank_name.as_deref(),
                    pi.bank_account_number.as_deref(),
                    pi.bank_account_type.as_deref(),
                )
            };
        backup_repo::insert_payroll_item(
            &mut *tx,
            r(pi.id, "payroll_items.id")?,
            r(pi.payroll_run_id, "payroll_items.payroll_run_id")?,
            r(pi.employee_id, "payroll_items.employee_id")?,
            bank_name,
            bank_account_number,
            bank_account_type,
            pi,
        )
        .await?;
    }
    for pid in &backup.payroll_item_details {
        backup_repo::insert_payroll_item_detail(
            &mut *tx,
            r(pid.id, "payroll_item_details.id")?,
            r(pid.payroll_item_id, "payroll_item_details.payroll_item_id")?,
            pid,
        )
        .await?;
    }
    for pe in &backup.payroll_entries {
        backup_repo::insert_payroll_entry(
            &mut *tx,
            r(pe.id, "payroll_entries.id")?,
            r(pe.employee_id, "payroll_entries.employee_id")?,
            new_company_id,
            ro(pe.payroll_run_id, "payroll_entries.payroll_run_id")?,
            ro(
                pe.overtime_application_id,
                "payroll_entries.overtime_application_id",
            )?,
            ro(pe.leave_request_id, "payroll_entries.leave_request_id")?,
            pe,
        )
        .await?;
    }
    backup_repo::backfill_restored_overtime_runs(&mut tx, new_company_id).await?;
    for dc in &backup.document_categories {
        backup_repo::insert_document_category(
            &mut *tx,
            r(dc.id, "document_categories.id")?,
            new_company_id,
            dc,
        )
        .await?;
    }
    for d in &backup.documents {
        backup_repo::insert_document(
            &mut *tx,
            r(d.id, "documents.id")?,
            new_company_id,
            ro(d.employee_id, "documents.employee_id")?,
            ro(d.category_id, "documents.category_id")?,
            d,
        )
        .await?;
    }
    for t in &backup.teams {
        backup_repo::insert_team(&mut *tx, r(t.id, "teams.id")?, new_company_id, t).await?;
    }
    for tm in &backup.team_members {
        backup_repo::insert_team_member(
            &mut *tx,
            r(tm.id, "team_members.id")?,
            r(tm.team_id, "team_members.team_id")?,
            r(tm.employee_id, "team_members.employee_id")?,
            tm,
        )
        .await?;
    }
    for h in &backup.holidays {
        backup_repo::insert_holiday(&mut *tx, r(h.id, "holidays.id")?, new_company_id, h).await?;
    }
    for w in &backup.working_day_config {
        backup_repo::insert_working_day_config(
            &mut *tx,
            r(w.id, "working_day_config.id")?,
            new_company_id,
            w,
        )
        .await?;
    }
    for et in &backup.email_templates {
        let sanitized_et = crate::models::backup::EmailTemplateExport {
            id: et.id,
            company_id: et.company_id,
            name: et.name.clone(),
            letter_type: et.letter_type.clone(),
            subject: et.subject.clone(),
            body_html: crate::services::email_service::sanitize_email_html(&et.body_html),
            is_active: et.is_active,
            created_at: et.created_at,
            updated_at: et.updated_at,
        };
        backup_repo::insert_email_template(
            &mut *tx,
            r(et.id, "email_templates.id")?,
            new_company_id,
            &sanitized_et,
        )
        .await?;
    }
    for cs in &backup.company_settings {
        backup_repo::insert_company_setting(
            &mut *tx,
            r(cs.id, "company_settings.id")?,
            new_company_id,
            cs,
        )
        .await?;
    }

    // Attendance configuration. `company_work_schedules` and `company_locations`
    // are ON DELETE CASCADE from `companies`, and an overwrite keeps the
    // `companies` row, so `delete_company_data` never reaches them — the
    // target's own rows are still standing here and are replaced or not at all.
    //
    // Replace only when the archive actually carries rows. An empty vector is
    // ambiguous (a format-1.0 archive that could not capture them, or a tenant
    // that genuinely had none), and deleting on that ambiguity is the worse
    // error: restoring an old archive over a live Jakarta tenant would drop
    // their schedule and `provision_defaults` would hand them MYT back.
    if backup.company_work_schedules.is_empty() {
        warnings.push(format!(
            "This backup carries no work schedule, so the restored company keeps or receives the default 09:00-18:00 shift, 15-minute grace, 4.0 half-day hours and {}. Attendance day bucketing, lateness and half-day classification all follow it, so check Settings before the first attendance day. A backup does not carry per-employee shift overrides.",
            timezone::DEFAULT_TIMEZONE
        ));
    } else {
        backup_repo::delete_company_work_schedules(&mut *tx, new_company_id).await?;
        for ws in &backup.company_work_schedules {
            backup_repo::insert_company_work_schedule(
                &mut *tx,
                r(ws.id, "company_work_schedules.id")?,
                new_company_id,
                ws,
            )
            .await?;
        }
        warnings.push(
            "A backup does not carry per-employee shift overrides; check employee schedules if any overrides existed."
                .to_owned(),
        );
    }

    if backup.company_locations.is_empty() {
        // Only worth saying on an overwrite, where the target's own anchors
        // survive and now disagree with the archive. On a restore-as-new "no
        // locations in, no locations out" is exactly what was asked for.
        if is_overwrite {
            warnings.push(format!(
                "This backup carries no geofence locations, so \"{new_company_name}\" keeps the ones it already had."
            ));
        }
    } else {
        backup_repo::delete_company_locations(&mut *tx, new_company_id).await?;
        for loc in &backup.company_locations {
            backup_repo::insert_company_location(
                &mut *tx,
                r(loc.id, "company_locations.id")?,
                new_company_id,
                loc,
            )
            .await?;
        }
    }

    // An armed geofence with nothing to measure against blocks nobody, which
    // looks like protection and is not.
    if let Some(mode) = backup.company.geofence_mode.as_deref()
        && matches!(mode, "warn" | "enforce")
        && backup.company_locations.is_empty()
    {
        warnings.push(format!(
            "Geofencing is set to \"{mode}\" but this backup contains no locations, so nothing will be enforced until one is added."
        ));
    }

    if let Some(mode) = backup.company.attendance_network_mode.as_deref()
        && matches!(mode, "warn" | "enforce")
    {
        warnings.push(format!(
            "Attendance network binding is set to \"{mode}\", but company backups do not include approved office networks; nothing will be enforced until a network is added."
        ));
    }

    if let Some(mode) = backup.company.attendance_device_mode.as_deref()
        && matches!(mode, "warn" | "enforce")
    {
        warnings.push(format!(
            "Attendance device binding is set to \"{mode}\", but enrolled employee devices are excluded from backups; employees must re-enroll or an administrator must temporarily relax device binding."
        ));
    }

    // Older backup formats may omit one or more setup domains. Fill only
    // missing defaults before exposing the restored company. The partial unique
    // index on `(company_id) WHERE is_default` makes this ON CONFLICT DO NOTHING,
    // so a default schedule restored above is not clobbered.
    companies::provision_defaults(&mut *tx, new_company_id, Some(importing_user_id)).await?;

    // The audit row rides in the restore transaction: a whole-tenant overwrite
    // (bank accounts, ICs, TINs, every payslip) is exactly the action whose
    // trail must not be separable from its effect. Best-effort would let the
    // restore commit and the evidence vanish independently; this way either
    // both happen or neither.
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(new_company_id),
        Some(importing_user_id),
        "import",
        "company_backup",
        Some(new_company_id),
        None::<serde_json::Value>,
        Some(serde_json::json!({
            "mode": if is_overwrite { "overwrite" } else { "create_new" },
            "source_company_name": backup.company.name,
            "employees": backup.employees.len(),
            "payroll_runs": backup.payroll_runs.len(),
            "payroll_items": backup.payroll_items.len(),
            "documents": backup.documents.len(),
            "format_version": backup.metadata.format_version,
        })),
        Some("Company backup restored"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;

    let (mut file_warnings, restored_files) =
        files::write_validated_blobs(validated_blobs, pre_blob_warnings).await;
    let mut restored_names = Vec::with_capacity(restored_files.len());
    for (stored_name, size_bytes) in &restored_files {
        if let Err(err) = crate::repositories::uploaded_files::insert(
            pool,
            stored_name,
            new_company_id,
            None,
            *size_bytes,
        )
        .await
        {
            if let Ok(path) = upload_path::stored_path(stored_name) {
                let _ = tokio::fs::remove_file(&path).await;
            }
            tracing::warn!(stored_name = %stored_name, error = %err, "Failed to register restored upload ownership; unlinked restored file");
            file_warnings.push(format!(
                "Restored file \"{}\" could not be registered and was removed.",
                stored_name
            ));
        } else {
            restored_names.push(stored_name.clone());
        }
    }
    for old_name in replaced_uploads {
        if !restored_names.contains(&old_name)
            && let Ok(path) = upload_path::stored_path(&old_name)
        {
            let _ = tokio::fs::remove_file(&path).await;
        }
    }
    warnings.extend(file_warnings);
    warnings.extend(files::cap_warnings(
        broken_links,
        "row(s) whose file link was cleared",
    ));
    if accounts_created > 0 {
        warnings.push(format!(
            "Created {accounts_created} employee login account(s). Employees must use Forgot Password before signing in."
        ));
    }
    if deleted_accounts_skipped > 0 {
        warnings.push(format!(
            "Skipped {deleted_accounts_skipped} employee account(s) that were deleted by a super admin."
        ));
    }
    if conflicting_accounts_skipped > 0 {
        warnings.push(format!(
            "Skipped {conflicting_accounts_skipped} employee account(s) because their email belongs to an account outside this company or with a privileged role."
        ));
    }
    if !deactivated.is_empty() {
        // Linking an account back to an employee does not re-activate it, so
        // restoring an older backup and then a newer one leaves a swept account
        // relinked but inactive. That is deliberate: silently re-activating on
        // link would override an administrator's own decision to disable someone.
        warnings.push(format!(
            "Deactivated {} employee login(s) whose employee record is not in this backup. Re-activate them from Users if any should keep access.",
            deactivated.len()
        ));
    }

    let mut records_imported = HashMap::new();
    records_imported.insert("company".into(), 1usize);
    records_imported.insert("payroll_groups".into(), backup.payroll_groups.len());
    records_imported.insert("employees".into(), backup.employees.len());
    records_imported.insert("employee_accounts_created".into(), accounts_created);
    records_imported.insert("employee_accounts_linked".into(), accounts_linked);
    records_imported.insert(
        "employee_allowances".into(),
        backup.employee_allowances.len(),
    );
    records_imported.insert("salary_history".into(), backup.salary_history.len());
    records_imported.insert("tp3_records".into(), backup.tp3_records.len());
    records_imported.insert("leave_types".into(), backup.leave_types.len());
    records_imported.insert("leave_balances".into(), backup.leave_balances.len());
    records_imported.insert("leave_requests".into(), backup.leave_requests.len());
    records_imported.insert("claims".into(), backup.claims.len());
    records_imported.insert(
        "overtime_applications".into(),
        backup.overtime_applications.len(),
    );
    records_imported.insert("payroll_runs".into(), backup.payroll_runs.len());
    records_imported.insert("payroll_items".into(), backup.payroll_items.len());
    records_imported.insert(
        "payroll_item_details".into(),
        backup.payroll_item_details.len(),
    );
    records_imported.insert("payroll_entries".into(), backup.payroll_entries.len());
    records_imported.insert(
        "document_categories".into(),
        backup.document_categories.len(),
    );
    records_imported.insert("documents".into(), backup.documents.len());
    records_imported.insert("teams".into(), backup.teams.len());
    records_imported.insert("team_members".into(), backup.team_members.len());
    records_imported.insert("holidays".into(), backup.holidays.len());
    records_imported.insert("working_day_config".into(), backup.working_day_config.len());
    records_imported.insert("email_templates".into(), backup.email_templates.len());
    records_imported.insert("company_settings".into(), backup.company_settings.len());
    records_imported.insert(
        "company_work_schedules".into(),
        backup.company_work_schedules.len(),
    );
    records_imported.insert("company_locations".into(), backup.company_locations.len());
    records_imported.insert("employee_logins_deactivated".into(), deactivated.len());

    Ok(ImportResult {
        new_company_id,
        new_company_name,
        is_overwrite,
        records_imported,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use chrono::NaiveDate;

    use base64::Engine;

    use crate::models::backup::{DocumentExport, EmployeeAllowanceExport};
    use crate::tests::support::{
        seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
    };

    const TEST_UUID: &str = "6c2e7095-7995-44c1-9580-6a751e18ebef";

    /// Build the archive row a forger would append: a recurring, active earning
    /// line pointing at an employee the archive does not contain.
    fn forged_allowance(employee_id: Uuid) -> EmployeeAllowanceExport {
        EmployeeAllowanceExport {
            id: Uuid::new_v4(),
            employee_id,
            category: "earning".into(),
            name: "Injected allowance".into(),
            description: None,
            amount: 999_999,
            is_taxable: Some(true),
            is_recurring: Some(true),
            effective_from: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            effective_to: None,
            is_active: Some(true),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    /// A document row as it arrives in an archive: `file_url` is whatever the
    /// author of the file put there.
    fn document_export(title: &str, file_url: &str) -> DocumentExport {
        DocumentExport {
            id: Uuid::new_v4(),
            company_id: Uuid::new_v4(),
            employee_id: None,
            category_id: None,
            title: title.into(),
            description: None,
            file_name: "handbook.pdf".into(),
            file_url: file_url.into(),
            file_size: None,
            mime_type: None,
            status: "active".into(),
            issue_date: None,
            expiry_date: None,
            is_confidential: None,
            tags: None,
            deleted_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    async fn count_allowances_for_employee(pool: &PgPool, employee_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM employee_allowances WHERE employee_id = $1")
            .bind(employee_id)
            .fetch_one(pool)
            .await
            .expect("count allowances")
    }

    #[test]
    fn legacy_deleted_suffix_is_removed_before_length_validation() {
        let legacy_number = format!("EMPTEST001_DEL_{TEST_UUID}");
        assert!(legacy_number.chars().count() > MAX_EMPLOYEE_NUMBER_CHARS);

        let normalized = normalize_employee_number_for_import(&legacy_number, true, 0).unwrap();

        assert_eq!(normalized, "EMPTEST001");
    }

    #[test]
    fn active_employee_number_is_not_rewritten() {
        let number = format!("EMPTEST001_DEL_{TEST_UUID}");
        let error = normalize_employee_number_for_import(&number, false, 3).unwrap_err();

        assert!(matches!(
            error,
            AppError::BadRequest(message)
                if message.contains("employees[3].employee_number")
                    && message.contains("50-character limit")
        ));
    }

    #[test]
    fn invalid_legacy_suffix_is_rejected_with_field_context() {
        let number = format!("{}_DEL_not-a-uuid", "E".repeat(MAX_EMPLOYEE_NUMBER_CHARS));
        let error = normalize_employee_number_for_import(&number, true, 7).unwrap_err();

        assert!(matches!(
            error,
            AppError::BadRequest(message)
                if message.contains("employees[7].employee_number")
                    && message.contains("50-character limit")
        ));
    }

    #[test]
    fn employee_number_limit_counts_characters_not_bytes() {
        let number = "员".repeat(MAX_EMPLOYEE_NUMBER_CHARS);

        assert_eq!(
            normalize_employee_number_for_import(&number, false, 0).unwrap(),
            number
        );
    }

    #[test]
    fn only_active_non_deleted_employees_with_email_get_accounts() {
        assert_eq!(
            importable_employee_email(Some(" employee@example.com "), Some(true), false),
            Some("employee@example.com")
        );
        assert_eq!(
            importable_employee_email(Some("employee@example.com"), Some(false), false),
            None
        );
        assert_eq!(
            importable_employee_email(Some("employee@example.com"), Some(true), true),
            None
        );
        assert_eq!(importable_employee_email(Some("  "), None, false), None);
        assert_eq!(importable_employee_email(None, None, false), None);
    }

    /// The two CHECK-constrained columns the archive can name. Anything outside
    /// these lists reaches the database as a 23514 the admin cannot act on, so
    /// the importer has to recognise the whole permitted set and nothing else.
    #[test]
    fn only_the_documented_geofence_modes_and_attendance_methods_are_accepted() {
        for mode in ["none", "warn", "enforce"] {
            assert_eq!(sanitize_choice(mode, &GEOFENCE_MODES), Some(mode));
        }
        for rejected in ["lockdown", "None", "enforce ", "", "warn,enforce"] {
            assert_eq!(sanitize_choice(rejected, &GEOFENCE_MODES), None);
        }

        for method in ["qr_code", "face_id", "qr_and_face_id"] {
            assert_eq!(sanitize_choice(method, &ATTENDANCE_METHODS), Some(method));
        }
        for rejected in ["qr", "faceid", "FACE_ID", ""] {
            assert_eq!(sanitize_choice(rejected, &ATTENDANCE_METHODS), None);
        }
    }

    #[test]
    fn an_id_outside_the_archive_is_rejected_rather_than_passed_through() {
        let archived = Uuid::new_v4();
        let minted = Uuid::new_v4();
        let foreign = Uuid::new_v4();
        let remap = HashMap::from([(archived, minted)]);

        assert_eq!(
            remap_id(&remap, archived, "employee_allowances.employee_id").unwrap(),
            minted
        );

        let error = remap_id(&remap, foreign, "employee_allowances.employee_id").unwrap_err();
        assert!(
            matches!(
                error,
                AppError::BadRequest(message)
                    if message.contains("employee_allowances.employee_id")
                        && message.contains(&foreign.to_string())
            ),
            "an unmapped id must be reported, never returned as itself"
        );
    }

    #[test]
    fn a_blob_that_travelled_with_the_archive_is_relinked_to_a_generated_name() {
        let archive = HashMap::from([("/api/uploads/handbook.pdf".to_owned(), String::new())]);
        let plan = files::plan_restore(&archive);

        let restored = restored_attachment_url(&plan, "/api/uploads/handbook.pdf")
            .expect("a blob that travelled with the archive keeps its link");

        assert_ne!(
            restored, "/api/uploads/handbook.pdf",
            "the archive's own name must never be persisted"
        );
        let name = restored
            .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
            .expect("a restored link is served from the upload prefix");
        assert!(upload_path::sanitize_stored_name(name).is_ok());
    }

    #[test]
    fn an_external_link_survives_a_restore_and_everything_else_is_cleared() {
        let plan = files::plan_restore(&HashMap::new());

        assert_eq!(
            restored_attachment_url(&plan, "https://example.com/handbook.pdf").as_deref(),
            Some("https://example.com/handbook.pdf")
        );

        for cleared in [
            // Uploads share one flat directory, so a link with no blob behind it
            // would resolve to another tenant's file.
            "/api/uploads/absent.pdf",
            "/api/uploads/../../app/.env",
            "/api/uploads//etc/ssl/private/key.pem",
            "/uploads/handbook.pdf",
            "javascript:alert(1)",
            "",
        ] {
            assert!(
                restored_attachment_url(&plan, cleared).is_none(),
                "{cleared:?} must not survive a restore"
            );
        }
    }

    #[test]
    fn a_cleared_link_reports_which_of_the_three_reasons_applies() {
        let archive = HashMap::from([("/api/uploads/../../app/.env".to_owned(), String::new())]);
        let plan = files::plan_restore(&archive);

        assert!(
            dropped_link_reason(&plan, "/api/uploads/../../app/.env")
                .contains("unsupported file extension")
        );
        assert!(
            dropped_link_reason(&plan, "/api/uploads/absent.pdf")
                .contains("not included in this backup")
        );
        assert!(
            dropped_link_reason(&plan, "javascript:alert(1)").contains("neither an uploaded file")
        );
    }

    /// End-to-end proof of the restore half of the traversal defect: the four
    /// shapes a `file_url` can arrive in, and what each one is worth after a
    /// restore. The genuine attachment is re-linked and its blob written under a
    /// name the server chose; the traversal payload is dropped; the external link
    /// is left alone; the link with no blob behind it is cleared rather than
    /// pointed into the shared uploads directory.
    ///
    /// It also pins the ordering: the archive path is rewritten *before* the
    /// insert, so migration 1014's CHECK is never the thing that catches it.
    #[tokio::test]
    async fn a_restore_writes_files_under_generated_names_and_stores_no_archive_path() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let source_company = seed_company(&pool).await;
        let importing_user = seed_user(&pool, source_company, "admin").await;
        let b64 = base64::engine::general_purpose::STANDARD;

        let mut backup = crate::services::backup_service::export_company(&pool, source_company)
            .await
            .expect("export source company");
        backup.company.name = format!("Restored-{}", Uuid::new_v4());

        backup
            .documents
            .push(document_export("Genuine", "/api/uploads/handbook.pdf"));
        backup
            .documents
            .push(document_export("Traversal", "/api/uploads/../../app/.env"));
        backup.documents.push(document_export(
            "External",
            "https://example.com/handbook.pdf",
        ));
        backup
            .documents
            .push(document_export("Orphaned", "/api/uploads/absent.pdf"));
        backup.files.insert(
            "/api/uploads/handbook.pdf".to_owned(),
            b64.encode(b"%PDF-1.4\nhandbook"),
        );
        backup.files.insert(
            "/api/uploads/../../app/.env".to_owned(),
            b64.encode(b"SECRET=1"),
        );

        let result = import_company(&pool, backup, None, importing_user, None)
            .await
            .expect("a restore must not fail on hostile attachment urls");

        let stored: HashMap<String, String> =
            sqlx::query_as("SELECT title, file_url FROM documents WHERE company_id = $1")
                .bind(result.new_company_id)
                .fetch_all(&pool)
                .await
                .expect("read restored documents")
                .into_iter()
                .collect();

        let genuine = stored.get("Genuine").expect("genuine document restored");
        assert_ne!(genuine, "/api/uploads/handbook.pdf");
        let name = genuine
            .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
            .expect("restored link is served from the upload prefix");
        let path = upload_path::stored_path(name).expect("generated name is safe");
        assert_eq!(
            tokio::fs::read(&path).await.expect("restored blob on disk"),
            b"%PDF-1.4\nhandbook",
            "the blob must land under the name the server chose"
        );
        let _ = tokio::fs::remove_file(&path).await;

        assert_eq!(stored.get("Traversal").map(String::as_str), Some(""));
        assert_eq!(stored.get("Orphaned").map(String::as_str), Some(""));
        assert_eq!(
            stored.get("External").map(String::as_str),
            Some("https://example.com/handbook.pdf")
        );

        // Every loss is named. A link that disappears without a word is the
        // silent-failure class this pass exists to avoid.
        for expected in ["Traversal", "Orphaned", "../../app/.env"] {
            assert!(
                result.warnings.iter().any(|w| w.contains(expected)),
                "no warning mentioned {expected}: {:?}",
                result.warnings
            );
        }
    }

    #[tokio::test]
    async fn provisioning_creates_and_then_relinks_an_employee_account() {
        let Some(pool) = crate::tests::support::skip_if_no_db().await else {
            return;
        };
        let company_id = crate::tests::support::seed_company(&pool).await;
        let employee_id =
            crate::tests::support::seed_employee(&pool, company_id, None, 500_000).await;
        let email = format!("import-{}@example.invalid", Uuid::new_v4());
        let mut conn = pool.acquire().await.expect("acquire connection");

        let created = provision_imported_employee_account_with_hash(
            &mut conn,
            employee_id,
            company_id,
            "Imported Employee",
            &email,
            None,
        )
        .await
        .expect("create imported account");
        assert_eq!(created, AccountImportOutcome::Created);

        let account_id = users::find_by_email(&mut *conn, &email)
            .await
            .expect("find account")
            .expect("account exists")
            .id;
        let account = users::get_by_id(&mut *conn, account_id)
            .await
            .expect("load account")
            .expect("account exists");
        assert_eq!(account.employee_id, Some(employee_id));
        assert!(account.must_change_password);
        assert!(
            user_companies::user_has_company(&mut *conn, account_id, company_id)
                .await
                .expect("company membership")
        );

        let replacement_employee_id =
            crate::tests::support::seed_employee(&pool, company_id, None, 500_000).await;
        let linked = provision_imported_employee_account_with_hash(
            &mut conn,
            replacement_employee_id,
            company_id,
            "Imported Employee",
            &email,
            None,
        )
        .await
        .expect("relink imported account");
        assert_eq!(linked, AccountImportOutcome::LinkedExisting);

        let account = users::get_by_id(&mut *conn, account_id)
            .await
            .expect("reload account")
            .expect("account still exists");
        assert_eq!(account.employee_id, Some(replacement_employee_id));
    }

    /// The whole point of the fail-closed remap: an archive that names an
    /// employee it does not contain is refused, so nothing lands in the tenant
    /// that employee belongs to.
    ///
    /// `employee_allowances` has no writer in the system other than this
    /// importer, and `recurring_allowance_totals` selects on `employee_id`
    /// alone, so a row accepted here would be paid by the victim's next run.
    #[tokio::test]
    async fn a_forged_allowance_naming_another_tenant_is_refused() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let source_company = seed_company(&pool).await;
        seed_employee(&pool, source_company, None, 500_000).await;
        let victim_company = seed_company(&pool).await;
        let victim_employee = seed_employee(&pool, victim_company, None, 400_000).await;
        let importing_user = seed_user(&pool, source_company, "admin").await;

        let mut backup = crate::services::backup_service::export_company(&pool, source_company)
            .await
            .expect("export source company");
        let archive_name = format!("Forged-{}", Uuid::new_v4());
        backup.company.name = archive_name.clone();
        backup
            .employee_allowances
            .push(forged_allowance(victim_employee));

        let error = import_company(&pool, backup, None, importing_user, None)
            .await
            .expect_err("a forged reference must not restore");
        assert!(
            matches!(
                &error,
                AppError::BadRequest(message)
                    if message.contains("employee_allowances.employee_id")
                        && message.contains(&victim_employee.to_string())
            ),
            "the rejection must name the field and the offending id, got: {error:?}"
        );

        assert_eq!(
            count_allowances_for_employee(&pool, victim_employee).await,
            0,
            "the victim tenant must not gain a payable allowance line"
        );
        let restored: i64 = sqlx::query_scalar("SELECT count(*) FROM companies WHERE name = $1")
            .bind(&archive_name)
            .fetch_one(&pool)
            .await
            .expect("count restored companies");
        assert_eq!(restored, 0, "the partial restore must roll back entirely");
    }

    /// Fail-closed must not cost genuine restores anything. Every export read is
    /// company-scoped and unfiltered, so a real archive resolves every reference
    /// through the strict map.
    #[tokio::test]
    async fn an_unmodified_archive_still_restores_completely() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let source_company = seed_company(&pool).await;
        let group_id = seed_payroll_group(&pool, source_company).await;
        let employee_id = seed_employee(&pool, source_company, Some(group_id), 500_000).await;
        let importing_user = seed_user(&pool, source_company, "admin").await;

        sqlx::query(
            r#"INSERT INTO employee_allowances
                  (employee_id, company_id, category, name, amount, is_recurring, effective_from, is_active)
               VALUES ($1, $2, 'earning', 'Travel allowance', 30000, TRUE, '2020-01-01', TRUE)"#,
        )
        .bind(employee_id)
        .bind(source_company)
        .execute(&pool)
        .await
        .expect("seed allowance");
        sqlx::query(
            r#"INSERT INTO salary_history (employee_id, company_id, old_salary, new_salary, effective_date)
               VALUES ($1, $2, 0, 500000, '2020-01-01')"#,
        )
        .bind(employee_id)
        .bind(source_company)
        .execute(&pool)
        .await
        .expect("seed salary history");
        sqlx::query(
            r#"INSERT INTO tp3_records (employee_id, company_id, tax_year, previous_income_ytd)
               VALUES ($1, $2, 2024, 120000)"#,
        )
        .bind(employee_id)
        .bind(source_company)
        .execute(&pool)
        .await
        .expect("seed tp3 record");

        let mut backup = crate::services::backup_service::export_company(&pool, source_company)
            .await
            .expect("export source company");
        backup.company.name = format!("Restored-{}", Uuid::new_v4());

        let result = import_company(&pool, backup, None, importing_user, None)
            .await
            .expect("a genuine archive must still restore");

        for table in [
            "payroll_groups",
            "employees",
            "employee_allowances",
            "salary_history",
            "tp3_records",
        ] {
            assert_eq!(
                result.records_imported.get(table).copied(),
                Some(1),
                "{table} should have restored one row"
            );
        }

        for table in ["employee_allowances", "salary_history", "tp3_records"] {
            let statement = format!("SELECT count(*) FROM {table} WHERE company_id = $1");
            let restored: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(statement))
                .bind(result.new_company_id)
                .fetch_one(&pool)
                .await
                .expect("count restored child rows");
            assert_eq!(restored, 1, "{table} should be anchored to the new tenant");
        }

        assert_eq!(
            count_allowances_for_employee(&pool, employee_id).await,
            1,
            "the source tenant's own row must be untouched"
        );
    }

    /// The overwrite path clears the target first. A forged reference must still
    /// be refused *after* that delete, and the target's data must come back
    /// because the whole restore is one transaction.
    #[tokio::test]
    async fn an_overwrite_restore_rolls_back_the_target_wipe_when_a_reference_is_forged() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let source_company = seed_company(&pool).await;
        seed_employee(&pool, source_company, None, 500_000).await;
        let target_company = seed_company(&pool).await;
        let target_employee = seed_employee(&pool, target_company, None, 400_000).await;
        let importing_user = seed_user(&pool, source_company, "admin").await;

        sqlx::query(
            r#"INSERT INTO employee_allowances
                  (employee_id, company_id, category, name, amount, is_recurring, effective_from, is_active)
               VALUES ($1, $2, 'earning', 'Existing allowance', 10000, TRUE, '2020-01-01', TRUE)"#,
        )
        .bind(target_employee)
        .bind(target_company)
        .execute(&pool)
        .await
        .expect("seed target allowance");

        let mut backup = crate::services::backup_service::export_company(&pool, source_company)
            .await
            .expect("export source company");
        backup
            .employee_allowances
            .push(forged_allowance(target_employee));

        let error = import_company(&pool, backup, Some(target_company), importing_user, None)
            .await
            .expect_err("a forged reference must not restore");
        assert!(
            matches!(&error, AppError::BadRequest(message)
                if message.contains("employee_allowances.employee_id")),
            "unexpected error: {error:?}"
        );

        let surviving_employees: i64 =
            sqlx::query_scalar("SELECT count(*) FROM employees WHERE company_id = $1")
                .bind(target_company)
                .fetch_one(&pool)
                .await
                .expect("count target employees");
        assert_eq!(surviving_employees, 1, "the target wipe must roll back");
        assert_eq!(
            count_allowances_for_employee(&pool, target_employee).await,
            1,
            "the target keeps its own allowance and gains no forged one"
        );
    }

    /// The database backstop from migration 1009, pinned independently of the
    /// importer: pairing an employee with a company that does not own them is a
    /// foreign-key violation, not a stored row.
    #[tokio::test]
    async fn the_composite_foreign_key_refuses_a_cross_tenant_allowance() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let owning_company = seed_company(&pool).await;
        let employee_id = seed_employee(&pool, owning_company, None, 500_000).await;
        let other_company = seed_company(&pool).await;

        let error = sqlx::query(
            r#"INSERT INTO employee_allowances
                  (employee_id, company_id, category, name, amount, effective_from)
               VALUES ($1, $2, 'earning', 'Cross-tenant', 100, '2020-01-01')"#,
        )
        .bind(employee_id)
        .bind(other_company)
        .execute(&pool)
        .await
        .expect_err("employees(id, company_id) must reject a mismatched tenant");

        assert!(
            matches!(&error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23503")),
            "expected a foreign-key violation, got: {error:?}"
        );
    }
}
