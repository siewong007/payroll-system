//! The two filesystem sinks of the backup workflow.
//!
//! Both used to build a path by joining a string that came out of (export) or
//! straight from (import) client-controlled JSON. Neither trusts a supplied name
//! any more: the export reads only what [`upload_path::local_upload_path`]
//! resolves, and the restore ignores the archive's key entirely and writes each
//! blob under a server-generated name, rewriting the rows to match.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use base64::Engine;

use crate::core::error::AppResult;
use crate::core::upload_path;
use crate::models::backup::{ClaimExport, DocumentExport, LeaveRequestExport};
use crate::repositories::uploaded_files;

/// Per-file warnings are the point — a link silently vanishing from a restored
/// tenant is the failure class this pass exists to stop — but an archive can
/// carry thousands of blobs and `ImportResult` is a JSON response, so the tail
/// is summarized instead of listed.
const MAX_LISTED_WARNINGS: usize = 25;

/// Archive keys and document titles are attacker-controlled free text that is
/// echoed back in warnings, so they are bounded before they reach the response.
pub(super) fn short_label(value: &str) -> String {
    const MAX_LABEL_CHARS: usize = 100;

    if value.chars().count() <= MAX_LABEL_CHARS {
        return value.to_owned();
    }
    let head: String = value.chars().take(MAX_LABEL_CHARS).collect();
    format!("{head}…")
}

/// Keep at most [`MAX_LISTED_WARNINGS`] individual lines, then say how many
/// more there were. `noun` completes "… and 12 more <noun>.".
pub(super) fn cap_warnings(mut lines: Vec<String>, noun: &str) -> Vec<String> {
    if lines.len() > MAX_LISTED_WARNINGS {
        let remaining = lines.len() - MAX_LISTED_WARNINGS;
        lines.truncate(MAX_LISTED_WARNINGS);
        lines.push(format!("… and {remaining} more {noun}."));
    }
    lines
}

/// Hard cap on total raw bytes of local attachments embedded into a single
/// company backup archive (70 MiB), matching the upload/archive budget.
const MAX_BACKUP_EXPORT_BLOB_BYTES: usize = 70 * 1024 * 1024;

/// Read every locally stored attachment the export references, base64-encoded
/// by stored URL. Draft claims are omitted so staging files never bloat archives.
///
/// A value that claims to be a local upload but does not name a safe one is
/// skipped, never read. The result is embedded in the JSON archive the caller
/// downloads, so reading whatever path such a value names would hand it the
/// contents of that file — the exfiltration half of the traversal defect.
#[cfg(test)]
pub(super) async fn collect_backup_files(
    documents: &[DocumentExport],
    leave_requests: &[LeaveRequestExport],
    claims: &[ClaimExport],
) -> HashMap<String, String> {
    collect_backup_files_inner(None, documents, leave_requests, claims)
        .await
        .0
}

async fn collect_backup_files_inner(
    company_logo_url: Option<&String>,
    documents: &[DocumentExport],
    leave_requests: &[LeaveRequestExport],
    claims: &[ClaimExport],
) -> (HashMap<String, String>, Vec<String>) {
    let mut urls: Vec<&String> = Vec::new();
    if let Some(url) = company_logo_url {
        urls.push(url);
    }
    for document in documents {
        urls.push(&document.file_url);
    }
    for leave_request in leave_requests {
        if let Some(url) = leave_request.attachment_url.as_ref() {
            urls.push(url);
        }
    }
    for claim in claims {
        if claim.status == "draft" {
            continue;
        }
        if let Some(url) = claim.receipt_url.as_ref() {
            urls.push(url);
        }
    }

    let mut files = HashMap::new();
    let mut warnings = Vec::new();
    let mut total_bytes: usize = 0;
    let b64 = base64::engine::general_purpose::STANDARD;

    for url in urls {
        if files.contains_key(url) {
            continue;
        }
        match upload_path::local_upload_path(url) {
            Ok(Some(path)) => match upload_path::confine_existing_file(&path) {
                Ok(confined) => match tokio::fs::read(&confined).await {
                    Ok(data) => {
                        if total_bytes.saturating_add(data.len()) > MAX_BACKUP_EXPORT_BLOB_BYTES {
                            tracing::warn!(
                                file_url = %short_label(url),
                                size_bytes = data.len(),
                                "skipping backup attachment after reaching 70 MiB archive blob cap"
                            );
                            warnings.push(format!(
                                "Skipped attachment \"{}\" because embedding it would exceed the 70 MiB archive cap.",
                                short_label(url)
                            ));
                            continue;
                        }
                        total_bytes += data.len();
                        files.insert(url.clone(), b64.encode(&data));
                    }
                    Err(_) => {
                        warnings.push(format!(
                            "Attachment \"{}\" could not be read on disk and was omitted.",
                            short_label(url)
                        ));
                    }
                },
                Err(_) => {
                    warnings.push(format!(
                        "Attachment \"{}\" is missing on disk and was omitted.",
                        short_label(url)
                    ));
                }
            },
            // An external link: there is no local file to embed.
            Ok(None) => {}
            Err(_) => {
                tracing::warn!(
                    file_url = %short_label(url),
                    "refusing to export a stored file URL that does not name a safe upload"
                );
                warnings.push(format!(
                    "Skipped unsafe attachment path \"{}\".",
                    short_label(url)
                ));
            }
        }
    }

    (files, warnings)
}

/// Export variant that also collects `companies.logo_url` under the shared 70 MiB
/// cap and filters out any local upload whose `uploaded_files` ownership belongs
/// to another company.
pub(super) async fn collect_backup_files_for_company(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    company_logo_url: Option<&String>,
    documents: &[DocumentExport],
    leave_requests: &[LeaveRequestExport],
    claims: &[ClaimExport],
) -> AppResult<(HashMap<String, String>, Vec<String>)> {
    let (files, mut warnings) =
        collect_backup_files_inner(company_logo_url, documents, leave_requests, claims).await;

    let mut checked = HashMap::with_capacity(files.len());
    for (url, encoded) in files {
        if let Some(stored_name) = url.strip_prefix(upload_path::UPLOAD_URL_PREFIX)
            && let Some(owner) = uploaded_files::find_by_stored_name(pool, stored_name).await?
            && owner.company_id != company_id
        {
            tracing::warn!(
                file_url = %short_label(&url),
                "refusing to export uploaded file owned by another company"
            );
            warnings.push(format!(
                "Skipped attachment \"{}\" because it belongs to another company.",
                short_label(&url)
            ));
            continue;
        }
        checked.insert(url, encoded);
    }

    Ok((checked, cap_warnings(warnings, "skipped export file(s)")))
}

/// Where each archived blob will be written — and which ones will not be.
///
/// Decided up front so the rows can be pointed at the server-generated names in
/// the same pass, before the restore transaction opens.
#[derive(Debug, Default)]
pub(super) struct RestorePlan {
    /// Archive key → the `/api/uploads/<generated name>` URL its blob is written under.
    rewrites: HashMap<String, String>,
    /// Archive keys carrying no allow-listed extension. Sorted, so the warning
    /// text is stable across restores of the same archive.
    dropped: BTreeSet<String>,
}

impl RestorePlan {
    /// The URL a row referencing `archive_key` must be rewritten to.
    pub(super) fn rewritten_url(&self, archive_key: &str) -> Option<&str> {
        self.rewrites.get(archive_key).map(String::as_str)
    }

    /// Whether the archive carried this blob but it will not be restored.
    pub(super) fn is_dropped(&self, archive_key: &str) -> bool {
        self.dropped.contains(archive_key)
    }

    /// Retain only entries whose target stored name passed decode & magic-byte validation,
    /// marking rejected ones as dropped so `rewrite_attachment_urls` never persists dead links.
    pub(super) fn retain_only_validated(&mut self, validated_blobs: &[(String, Vec<u8>)]) {
        let valid_names: HashSet<&str> = validated_blobs
            .iter()
            .map(|(stored_name, _)| stored_name.as_str())
            .collect();
        let mut rejected_keys = Vec::new();
        self.rewrites.retain(|archive_key, rewritten_url| {
            let keep = rewritten_url
                .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
                .is_some_and(|name| valid_names.contains(name));
            if !keep {
                rejected_keys.push(archive_key.clone());
            }
            keep
        });
        for key in rejected_keys {
            self.dropped.insert(key);
        }
    }
}

/// Assign every blob in the archive a server-generated destination, optionally
/// skipping unreferenced blobs.
pub(super) fn plan_restore_referenced(
    files: &HashMap<String, String>,
    referenced_keys: Option<&HashSet<&str>>,
) -> RestorePlan {
    let mut plan = RestorePlan::default();

    for archive_key in files.keys() {
        if let Some(referenced) = referenced_keys
            && !referenced.contains(archive_key.as_str())
        {
            continue;
        }
        match upload_path::generated_stored_name(archive_key) {
            Some(name) => {
                plan.rewrites.insert(
                    archive_key.clone(),
                    format!("{}{name}", upload_path::UPLOAD_URL_PREFIX),
                );
            }
            None => {
                plan.dropped.insert(archive_key.clone());
            }
        }
    }

    plan
}

/// Assign every blob in the archive a server-generated destination.
///
/// The key is used for one thing only: its extension. A key that carries no
/// allow-listed extension names nothing this system is willing to write, so its
/// blob is dropped rather than restored under some fallback name — which is
/// also what happens to every traversal payload, since `../../app/.env` and
/// `/etc/passwd` have no extension we accept.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn plan_restore(files: &HashMap<String, String>) -> RestorePlan {
    plan_restore_referenced(files, None)
}

/// Write every planned blob under the name the plan minted for it.
///
/// Returns the warnings to surface on `ImportResult`. Failures here are per file
/// and never fatal: the rows are already committed by the time this runs, so
/// aborting on one unwritable blob would only cost the tenant the rest of them.
/// Decode and magic-byte-validate all restorable blobs before opening/committing the DB tx.
pub(super) fn decode_and_validate_blobs(
    files: &HashMap<String, String>,
    plan: &RestorePlan,
) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let mut problems: Vec<String> = plan
        .dropped
        .iter()
        .map(|archive_key| {
            format!(
                "Attached file \"{}\" was not restored: its name carries no supported file extension.",
                short_label(archive_key)
            )
        })
        .collect();

    if plan.rewrites.is_empty() {
        problems.sort();
        return (Vec::new(), problems);
    }

    let b64 = base64::engine::general_purpose::STANDARD;
    let mut validated = Vec::new();

    for (archive_key, data_b64) in files {
        let Some(stored_name) = plan
            .rewritten_url(archive_key)
            .and_then(|url| url.strip_prefix(upload_path::UPLOAD_URL_PREFIX))
        else {
            continue;
        };
        if upload_path::stored_path(stored_name).is_err() {
            continue;
        }

        match b64.decode(data_b64) {
            Ok(data) => {
                if let Err(err) =
                    crate::services::upload_service::validate_upload_bytes(stored_name, &data)
                {
                    problems.push(format!(
                        "Attached file \"{}\" was not restored: {}.",
                        short_label(archive_key),
                        err.client_response().1
                    ));
                    continue;
                }
                validated.push((stored_name.to_string(), data));
            }
            Err(error) => problems.push(format!(
                "Attached file \"{}\" could not be decoded ({error}).",
                short_label(archive_key)
            )),
        }
    }

    problems.sort();
    (validated, problems)
}

/// Write previously decoded and validated blobs to the uploads directory.
pub(super) async fn write_validated_blobs(
    validated: Vec<(String, Vec<u8>)>,
    mut problems: Vec<String>,
) -> (Vec<String>, Vec<(String, i64)>) {
    if validated.is_empty() {
        problems.sort();
        return (cap_warnings(problems, "unrestored file(s)"), Vec::new());
    }

    let upload_dir = Path::new(upload_path::UPLOAD_DIR);
    if let Err(error) = tokio::fs::create_dir_all(upload_dir).await {
        problems.push(format!(
            "No attached files were restored: the uploads directory could not be created ({error})."
        ));
        problems.sort();
        return (cap_warnings(problems, "unrestored file(s)"), Vec::new());
    }

    let mut restored_files = Vec::with_capacity(validated.len());
    for (stored_name, data) in validated {
        let Ok(path) = upload_path::stored_path(&stored_name) else {
            continue;
        };
        let len = data.len() as i64;
        match tokio::fs::write(&path, &data).await {
            Ok(()) => restored_files.push((stored_name, len)),
            Err(error) => problems.push(format!(
                "Attached file \"{}\" could not be written ({error}).",
                short_label(&stored_name)
            )),
        }
    }

    problems.sort();
    let files_restored = restored_files.len();
    let mut warnings = cap_warnings(problems, "unrestored file(s)");
    if files_restored > 0 {
        warnings.insert(
            0,
            format!("{files_restored} file(s) restored to the uploads directory under new names."),
        );
    }
    (warnings, restored_files)
}

pub(super) async fn restore_backup_files_with_names(
    files: &HashMap<String, String>,
    plan: &RestorePlan,
) -> (Vec<String>, Vec<String>) {
    let (validated, problems) = decode_and_validate_blobs(files, plan);
    let (warnings, restored_files) = write_validated_blobs(validated, problems).await;
    let names = restored_files.into_iter().map(|(name, _)| name).collect();
    (warnings, names)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) async fn restore_backup_files(
    files: &HashMap<String, String>,
    plan: &RestorePlan,
) -> Vec<String> {
    restore_backup_files_with_names(files, plan).await.0
}

#[cfg(test)]
mod tests {
    use super::*;

    use time::OffsetDateTime;
    use uuid::Uuid;

    fn document_with_url(file_url: &str) -> DocumentExport {
        DocumentExport {
            id: Uuid::new_v4(),
            company_id: Uuid::new_v4(),
            employee_id: None,
            category_id: None,
            title: "Handbook".into(),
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
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
        }
    }

    fn archive(keys: &[&str]) -> HashMap<String, String> {
        keys.iter()
            .map(|key| ((*key).to_owned(), String::new()))
            .collect()
    }

    /// The export is base64-embedded in a JSON download, so a traversal value
    /// stored in `file_url` must not be read at all. `uploads/../Cargo.toml`
    /// resolves to a file that really exists next to the test process, which is
    /// what makes this a regression test rather than a vacuous one.
    #[tokio::test]
    async fn export_refuses_to_read_outside_the_upload_directory() {
        let documents = [
            document_with_url("/api/uploads/../Cargo.toml"),
            document_with_url("/api/uploads//etc/ssl/private/key.pem"),
            document_with_url("/api/uploads/../../proc/self/environ"),
            document_with_url("https://example.com/handbook.pdf"),
        ];

        let files = collect_backup_files(&documents, &[], &[]).await;

        assert!(
            files.is_empty(),
            "no file outside uploads/ may be embedded in an export: {files:?}"
        );
    }

    #[test]
    fn plan_mints_a_safe_name_for_every_restorable_blob() {
        let files = archive(&["/api/uploads/a.pdf", "/api/uploads/b.PNG", "receipt.jpeg"]);

        let plan = plan_restore(&files);

        for key in files.keys() {
            let url = plan
                .rewritten_url(key)
                .unwrap_or_else(|| panic!("no destination planned for {key}"));
            let name = url
                .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
                .expect("planned url is served from the upload prefix");
            assert!(
                upload_path::sanitize_stored_name(name).is_ok(),
                "planned name {name:?} is not a safe single component"
            );
            assert_ne!(
                url,
                key.as_str(),
                "the archive's own name must never be reused"
            );
            assert!(!plan.is_dropped(key));
        }
    }

    #[test]
    fn plan_gives_every_blob_its_own_destination() {
        let files = archive(&["/api/uploads/a.pdf", "/api/uploads/b.pdf"]);

        let plan = plan_restore(&files);

        let a = plan.rewritten_url("/api/uploads/a.pdf").unwrap();
        let b = plan.rewritten_url("/api/uploads/b.pdf").unwrap();
        assert_ne!(a, b, "two blobs must not be planned onto the same file");
    }

    #[test]
    fn plan_drops_traversal_payloads_rather_than_renaming_them() {
        let hostile = [
            "/api/uploads/../../app/.env",
            "/api/uploads//etc/ssl/private/key.pem",
            "/api/uploads/../../proc/self/environ",
            "payload.sh",
            "",
        ];
        let files = archive(&hostile);

        let plan = plan_restore(&files);

        for key in hostile {
            assert!(
                plan.rewritten_url(key).is_none(),
                "{key:?} must not be restored at all"
            );
            assert!(plan.is_dropped(key), "{key:?} must be reported as dropped");
        }
    }

    /// Nothing is written when the plan restores nothing, so this exercises the
    /// warning text without touching the filesystem.
    #[tokio::test]
    async fn every_dropped_blob_is_named_in_a_warning() {
        let files = archive(&["/api/uploads/../../app/.env"]);
        let plan = plan_restore(&files);

        let warnings = restore_backup_files(&files, &plan).await;

        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("../../app/.env") && warnings[0].contains("not restored"),
            "unexpected warning: {:?}",
            warnings[0]
        );
    }

    #[test]
    fn warning_lists_are_bounded() {
        let lines: Vec<String> = (0..MAX_LISTED_WARNINGS + 4)
            .map(|i| format!("line {i}"))
            .collect();

        let capped = cap_warnings(lines, "unrestored file(s)");

        assert_eq!(capped.len(), MAX_LISTED_WARNINGS + 1);
        assert!(capped.last().unwrap().contains("and 4 more unrestored"));
    }

    #[test]
    fn labels_are_bounded_too() {
        let short = short_label("a.pdf");
        assert_eq!(short, "a.pdf");

        let long = short_label(&"é".repeat(500));
        assert!(long.chars().count() <= 101, "label was not truncated");
    }
}
