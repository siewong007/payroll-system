//! Approval workflows for leave / claim / overtime.
//!
//! Originally a single 1,875-line `approval_service.rs`. Split by domain to
//! keep each file navigable. The public API is unchanged — callers still
//! reference `approval_service::approve_leave` etc. via these re-exports.

mod claim;
mod common;
mod leave;
mod overtime;

pub use common::{
    Reviewer, ensure_overtime_hours_within_window, ensure_positive_amount, get_pending_counts,
    validate_overtime_type, validate_overtime_type_for_date,
};

pub use claim::{
    ClaimWithEmployee, approve_claim, approve_claim_with_mailer, approve_claim_with_mailer_checked,
    bulk_claims_action, cancel_claim_admin, create_claim_admin, delete_claim_admin,
    get_claim_with_employee_by_id, get_pending_claims, list_claims_filtered, reject_claim,
    reject_claim_with_mailer, update_claim_admin,
};
pub use leave::{
    LeaveRequestWithEmployee, approve_leave, approve_leave_with_mailer,
    approve_leave_with_mailer_checked, bulk_leave_action, cancel_leave_request_admin,
    create_leave_request_admin, delete_leave_request_admin, get_pending_leave_requests,
    list_leave_requests_filtered, reject_leave, reject_leave_with_mailer,
    update_leave_request_admin,
};
pub use overtime::{
    OvertimeWithEmployee, approve_overtime, approve_overtime_with_mailer,
    approve_overtime_with_mailer_checked, bulk_overtime_action, cancel_overtime_admin,
    create_overtime_admin, delete_overtime_admin, get_overtime_with_employee_by_id,
    get_pending_overtime, list_overtime_filtered, reject_overtime, reject_overtime_with_mailer,
    update_overtime_admin,
};
