//! Reverse lookup from an uploaded file's URL to the records that reference it.
//!
//! `/api/uploads/{filename}` is backed by a bare directory, not a table, so
//! there is no row to read an owner off. A file is reachable through exactly
//! three columns — `claims.receipt_url`, `leave_requests.attachment_url` and
//! `documents.file_url` — and authorizing a download means asking all three, in
//! the caller's company, which employee the file belongs to.
//!
//! Adding a fourth column that stores an upload URL means adding a branch here,
//! or the file it points at becomes unreadable.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::upload::{UploadReference, UploadReferenceKind};

/// Every record in `company_id` that references `file_url`.
///
/// Scoped to one company by construction: a caller can never learn that a file
/// exists in another tenant, because rows outside their company are never
/// considered. An empty result means "no record here points at this file",
/// which the service treats identically to "no such file".
pub async fn find_references(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    file_url: &str,
) -> AppResult<Vec<UploadReference>> {
    // The literals are cast explicitly: an uncast string literal is `unknown` to
    // Postgres, which the query macro cannot map to a Rust type.
    let rows = sqlx::query!(
        r#"SELECT 'claim'::text AS "kind!", c.employee_id AS "employee_id?", FALSE AS "is_confidential!",
                  COALESCE(e.archived_at IS NOT NULL, FALSE) AS "employee_archived!"
           FROM claims c
           LEFT JOIN employees e ON e.id = c.employee_id
           WHERE c.company_id = $1 AND c.receipt_url = $2
        UNION ALL
        SELECT 'leave_request'::text, lr.employee_id, FALSE,
                  COALESCE(e.archived_at IS NOT NULL, FALSE)
           FROM leave_requests lr
           LEFT JOIN employees e ON e.id = lr.employee_id
           WHERE lr.company_id = $1 AND lr.attachment_url = $2
        UNION ALL
        SELECT 'document'::text, d.employee_id, COALESCE(d.is_confidential, FALSE),
                  COALESCE(e.archived_at IS NOT NULL, FALSE)
           FROM documents d
           LEFT JOIN employees e ON e.id = d.employee_id
           WHERE d.company_id = $1 AND d.file_url = $2 AND d.deleted_at IS NULL
        UNION ALL
        SELECT 'company_logo'::text, NULL::uuid, FALSE, FALSE
           FROM companies
           WHERE id = $1 AND logo_url = $2
        UNION ALL
        SELECT 'attendance_photo'::text, ar.employee_id, FALSE,
                  COALESCE(e.archived_at IS NOT NULL, FALSE)
           FROM attendance_records ar
           LEFT JOIN employees e ON e.id = ar.employee_id
           WHERE ar.company_id = $1
             AND (ar.check_in_photo_url = $2 OR ar.check_out_photo_url = $2)"#,
        company_id,
        file_url,
    )
    .fetch_all(executor)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            UploadReferenceKind::from_wire(&row.kind).map(|kind| UploadReference {
                kind,
                employee_id: row.employee_id,
                is_confidential: row.is_confidential,
                employee_archived: row.employee_archived,
            })
        })
        .collect())
}
