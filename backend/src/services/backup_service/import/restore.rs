use std::collections::HashMap;

use sqlx::PgConnection;
use uuid::Uuid;

use super::files;
use super::validate::AccountImportOutcome;
use crate::core::error::{AppError, AppResult};
use crate::core::upload_path;
use crate::models::backup::CompanyBackup;
use crate::repositories::{user_companies, users};

pub(super) fn importable_employee_email(
    email: Option<&str>,
    is_active: Option<bool>,
    is_deleted: bool,
    is_archived: bool,
) -> Option<&str> {
    if is_deleted || is_archived || is_active == Some(false) {
        return None;
    }

    email.map(str::trim).filter(|email| !email.is_empty())
}

pub(super) async fn provision_imported_employee_account_with_hash(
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
pub(super) fn remap_id(remap: &HashMap<Uuid, Uuid>, old: Uuid, field: &str) -> AppResult<Uuid> {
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
pub(super) fn restored_attachment_url(
    plan: &files::RestorePlan,
    stored_url: &str,
) -> Option<String> {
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

/// Strictly managed local upload URLs only (used for claims and leave requests,
/// matching `validate_managed_upload_url` at live write time).
pub(super) fn restored_managed_upload_url(
    plan: &files::RestorePlan,
    stored_url: &str,
) -> Option<String> {
    plan.rewritten_url(stored_url).map(str::to_owned)
}

/// Why a link was cleared, in terms the admin reading `ImportResult` can act on.
pub(super) fn dropped_link_reason(plan: &files::RestorePlan, stored_url: &str) -> &'static str {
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
pub(super) fn rewrite_attachment_urls(
    backup: &mut CompanyBackup,
    plan: &files::RestorePlan,
) -> Vec<String> {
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
        match restored_managed_upload_url(plan, &stored_url) {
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
        match restored_managed_upload_url(plan, &stored_url) {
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
