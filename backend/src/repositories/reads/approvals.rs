//! Read models for the approval inboxes (leave / claim / overtime): request rows
//! joined to employee identity for the admin review lists, plus the shared
//! employee+company lookup used when emailing approval notices.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::approval::{
    ApprovalFilter, ClaimWithEmployee, EmployeeEmailInfo, LeaveRequestWithEmployee,
    OvertimeWithEmployee,
};

pub async fn list_pending_leave(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<LeaveRequestWithEmployee>> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    list_leave_filtered(executor, company_id, &filter, limit, offset).await
}

pub async fn list_leave_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<LeaveRequestWithEmployee>> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let requests = sqlx::query_as!(
        LeaveRequestWithEmployee,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?",
            e.full_name AS "employee_name?",
            e.employee_number AS "employee_number?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        JOIN employees e ON lr.employee_id = e.id AND e.archived_at IS NULL
        WHERE lr.company_id = $1
        AND ($2::text IS NULL OR lr.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR lt.name ILIKE $3 ESCAPE '\' OR COALESCE(lr.reason, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR lr.end_date >= $5)
        AND ($6::date IS NULL OR lr.start_date <= $6)
        AND ($7::text IS NULL OR lr.leave_type_id::text = $7 OR LOWER(lt.name) = LOWER($7))
        AND ($10::uuid[] IS NULL OR e.manager_id = ANY($10))
        ORDER BY lr.created_at DESC, lr.id DESC
        LIMIT $8 OFFSET $9"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        limit,
        offset,
        manager_employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(requests)
}

/// Total leave requests matching the inbox filter.
pub async fn count_leave(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
) -> AppResult<i64> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    count_leave_filtered(executor, company_id, &filter).await
}

pub async fn count_leave_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
) -> AppResult<i64> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        JOIN employees e ON e.id = lr.employee_id AND e.archived_at IS NULL
        WHERE lr.company_id = $1
        AND ($2::text IS NULL OR lr.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR lt.name ILIKE $3 ESCAPE '\' OR COALESCE(lr.reason, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR lr.end_date >= $5)
        AND ($6::date IS NULL OR lr.start_date <= $6)
        AND ($7::text IS NULL OR lr.leave_type_id::text = $7 OR LOWER(lt.name) = LOWER($7))
        AND ($8::uuid[] IS NULL OR e.manager_id = ANY($8))"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        manager_employee_ids,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Employee name/email plus company name, for composing approval emails.
pub async fn employee_email_info(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<Option<EmployeeEmailInfo>> {
    let info = sqlx::query_as!(
        EmployeeEmailInfo,
        r#"SELECT e.full_name, e.email, COALESCE(c.name, '') AS "company_name!"
        FROM employees e
        JOIN companies c ON e.company_id = c.id
        WHERE e.id = $1"#,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(info)
}

/// A single overtime application joined to employee identity, or `None`.
pub async fn overtime_with_employee_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    overtime_id: Uuid,
) -> AppResult<Option<OvertimeWithEmployee>> {
    let ot = sqlx::query_as!(
        OvertimeWithEmployee,
        r#"SELECT oa.*,
            e.full_name AS "employee_name?",
            e.employee_number AS "employee_number?"
        FROM overtime_applications oa
        JOIN employees e ON oa.employee_id = e.id AND e.archived_at IS NULL
        WHERE oa.id = $1 AND oa.company_id = $2"#,
        overtime_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(ot)
}

/// Up to 100 most-recent overtime applications for the admin inbox, optionally
/// filtered by status.
/// One page of overtime applications for the admin inbox. See
/// [`list_pending_leave`] for why this pages rather than truncating.
pub async fn list_pending_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<OvertimeWithEmployee>> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    list_overtime_filtered(executor, company_id, &filter, limit, offset).await
}

pub async fn list_overtime_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<OvertimeWithEmployee>> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let apps = sqlx::query_as!(
        OvertimeWithEmployee,
        r#"SELECT oa.*,
            e.full_name AS "employee_name?",
            e.employee_number AS "employee_number?"
        FROM overtime_applications oa
        JOIN employees e ON oa.employee_id = e.id AND e.archived_at IS NULL
        WHERE oa.company_id = $1
        AND ($2::text IS NULL OR oa.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR COALESCE(oa.reason, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR oa.ot_date >= $5)
        AND ($6::date IS NULL OR oa.ot_date <= $6)
        AND ($7::text IS NULL OR LOWER(oa.ot_type) = LOWER($7))
        AND ($10::uuid[] IS NULL OR e.manager_id = ANY($10))
        ORDER BY oa.created_at DESC, oa.id DESC
        LIMIT $8 OFFSET $9"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        limit,
        offset,
        manager_employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(apps)
}

/// Total overtime applications matching the inbox filter.
pub async fn count_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
) -> AppResult<i64> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    count_overtime_filtered(executor, company_id, &filter).await
}

pub async fn count_overtime_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
) -> AppResult<i64> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM overtime_applications oa
        JOIN employees e ON e.id = oa.employee_id AND e.archived_at IS NULL
        WHERE oa.company_id = $1
        AND ($2::text IS NULL OR oa.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR COALESCE(oa.reason, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR oa.ot_date >= $5)
        AND ($6::date IS NULL OR oa.ot_date <= $6)
        AND ($7::text IS NULL OR LOWER(oa.ot_type) = LOWER($7))
        AND ($8::uuid[] IS NULL OR e.manager_id = ANY($8))"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        manager_employee_ids,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// A single claim joined to employee identity, or `None`.
pub async fn claim_with_employee_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    claim_id: Uuid,
) -> AppResult<Option<ClaimWithEmployee>> {
    let claim = sqlx::query_as!(
        ClaimWithEmployee,
        r#"SELECT c.*,
            e.full_name AS "employee_name?",
            e.employee_number AS "employee_number?"
        FROM claims c
        JOIN employees e ON c.employee_id = e.id AND e.archived_at IS NULL
        WHERE c.id = $1 AND c.company_id = $2"#,
        claim_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(claim)
}

/// Up to 100 most-recent claims for the admin inbox, optionally filtered by status.
/// One page of claims for the admin inbox. See [`list_pending_leave`] for why
/// this pages rather than truncating.
pub async fn list_pending_claims(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<ClaimWithEmployee>> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    list_claims_filtered(executor, company_id, &filter, limit, offset).await
}

pub async fn list_claims_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<ClaimWithEmployee>> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let claims = sqlx::query_as!(
        ClaimWithEmployee,
        r#"SELECT c.*,
            e.full_name AS "employee_name?",
            e.employee_number AS "employee_number?"
        FROM claims c
        JOIN employees e ON c.employee_id = e.id AND e.archived_at IS NULL
        WHERE c.company_id = $1
        AND ($2::text IS NULL OR c.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR c.title ILIKE $3 ESCAPE '\' OR COALESCE(c.description, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR c.expense_date >= $5)
        AND ($6::date IS NULL OR c.expense_date <= $6)
        AND ($7::text IS NULL OR LOWER(COALESCE(c.category, '')) = LOWER($7))
        AND ($10::uuid[] IS NULL OR e.manager_id = ANY($10))
        ORDER BY c.created_at DESC, c.id DESC
        LIMIT $8 OFFSET $9"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        limit,
        offset,
        manager_employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(claims)
}

/// Total claims matching the inbox filter.
pub async fn count_claims(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
) -> AppResult<i64> {
    let filter = ApprovalFilter {
        status: status.map(ToOwned::to_owned),
        ..Default::default()
    };
    count_claims_filtered(executor, company_id, &filter).await
}

pub async fn count_claims_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    filter: &ApprovalFilter,
) -> AppResult<i64> {
    let status = filter.status.as_deref();
    let search = filter.search_like_pattern();
    let department = filter.department.as_deref();
    let date_from: Option<Date> = filter.date_from;
    let date_to: Option<Date> = filter.date_to;
    let item_type = filter.item_type.as_deref();
    let manager_employee_ids = filter.manager_employee_ids.as_deref();
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM claims c
        JOIN employees e ON e.id = c.employee_id AND e.archived_at IS NULL
        WHERE c.company_id = $1
        AND ($2::text IS NULL OR c.status = $2)
        AND ($3::text IS NULL OR e.full_name ILIKE $3 ESCAPE '\' OR e.employee_number ILIKE $3 ESCAPE '\' OR c.title ILIKE $3 ESCAPE '\' OR COALESCE(c.description, '') ILIKE $3 ESCAPE '\')
        AND ($4::text IS NULL OR LOWER(COALESCE(e.department, '')) = LOWER($4))
        AND ($5::date IS NULL OR c.expense_date >= $5)
        AND ($6::date IS NULL OR c.expense_date <= $6)
        AND ($7::text IS NULL OR LOWER(COALESCE(c.category, '')) = LOWER($7))
        AND ($8::uuid[] IS NULL OR e.manager_id = ANY($8))"#,
        company_id,
        status,
        search.as_deref(),
        department,
        date_from,
        date_to,
        item_type,
        manager_employee_ids,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}
