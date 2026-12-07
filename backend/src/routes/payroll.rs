use axum::{
    Router,
    routing::{get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::{job, opening_balance, pay_component, payroll, report};

pub(super) fn session_ops_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/payroll/opening-balances/{id}/reconcile",
            post(opening_balance::reconcile_batch),
        )
        .route(
            "/employees/{id}/tp1-claims",
            get(opening_balance::list_tp1_claims).post(opening_balance::create_tp1_claim),
        )
        .route(
            "/employees/{id}/tp1-claims/{claim_id}",
            axum::routing::delete(opening_balance::delete_tp1_claim),
        )
        .route(
            "/employees/{id}/cp38-directives",
            get(opening_balance::list_cp38_directives).post(opening_balance::create_cp38_directive),
        )
        .route(
            "/employees/{id}/cp38-directives/{directive_id}/deactivate",
            post(opening_balance::deactivate_cp38_directive),
        )
}

pub(super) fn heavy_routes() -> Router<AppState> {
    Router::new()
        .route("/payroll/run", post(payroll::process))
        .route("/payroll/preview", post(payroll::preview))
        .route(
            "/payroll/runs/import-external",
            post(payroll::import_external_verified),
        )
}

pub(super) fn export_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/payroll/runs/{run_id}/payslips/pdf",
            get(payroll::download_run_payslips_pdf),
        )
        .route(
            "/payroll/runs/{run_id}/payslips/render-data",
            get(payroll::get_run_payslips_render_data),
        )
        .route(
            "/payroll/runs/{run_id}/items/{employee_id}/payslip.pdf",
            get(payroll::download_employee_payslip_pdf),
        )
        .route(
            "/payroll/runs/{run_id}/items/{employee_id}/payslip-render-data",
            get(payroll::get_employee_payslip_render_data),
        )
        .route(
            "/reports/statutory/preflight",
            get(report::statutory_preflight),
        )
        .route("/reports/statutory/epf-export", get(report::export_epf))
        .route("/reports/statutory/socso-export", get(report::export_socso))
        .route("/reports/statutory/eis-export", get(report::export_eis))
        .route("/reports/statutory/pcb-export", get(report::export_pcb))
        .route(
            "/reports/statutory/lindung-24h-export",
            get(report::export_lindung_24h),
        )
        .route("/reports/statutory/hrdf-export", get(report::export_hrdf))
        .route("/reports/statutory/cp8d-export", get(report::export_cp8d))
        .route("/reports/ea-form/batch", get(report::get_ea_form_batch))
        .route(
            "/reports/ea-form/batch-render-data",
            get(report::get_ea_form_batch_render_data),
        )
        .route("/reports/ea-form", get(report::get_ea_form))
        .route(
            "/reports/ea-form/render-data",
            get(report::get_ea_form_render_data),
        )
        .route("/reports/form-e-pdf", get(report::get_form_e_pdf))
        .route(
            "/reports/form-e/render-data",
            get(report::get_form_e_render_data),
        )
        .route("/reports/cp22/{employee_id}", get(report::get_cp22_form))
        .route(
            "/reports/cp22/{employee_id}/render-data",
            get(report::get_cp22_render_data),
        )
        .route("/reports/cp22a/{employee_id}", get(report::get_cp22a_form))
        .route(
            "/reports/cp22a/{employee_id}/render-data",
            get(report::get_cp22a_render_data),
        )
        .route(
            "/payroll/runs/{id}/payment-file",
            get(payroll::download_payment_file),
        )
        .route(
            "/payroll/runs/{id}/gl-export",
            get(payroll::download_gl_export),
        )
}

pub(super) fn import_routes() -> Router<AppState> {
    Router::new().route(
        "/payroll/opening-balances",
        get(opening_balance::list_batches).post(opening_balance::import_batch),
    )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/payroll-groups",
            get(payroll::list_groups).post(payroll::create_group),
        )
        .route(
            "/payroll-groups/{id}",
            put(payroll::update_group).delete(payroll::delete_group),
        )
        .route(
            "/pay-components",
            get(pay_component::list).post(pay_component::create),
        )
        .route(
            "/pay-components/{id}",
            put(pay_component::update).delete(pay_component::remove),
        )
        .route(
            "/payroll/entries",
            get(payroll::list_entries).post(payroll::create_entry),
        )
        .route(
            "/payroll/entries/{id}",
            put(payroll::update_entry).delete(payroll::delete_entry),
        )
        .route(
            "/payroll/attendance-staging",
            get(payroll::attendance_staging_preview),
        )
        .route(
            "/payroll/attendance-staging/apply",
            post(payroll::apply_attendance_staging),
        )
        .route("/payroll/overview", get(payroll::overview))
        .route("/payroll/runs", get(payroll::list_runs))
        .route(
            "/payroll/tp1-catalog",
            get(opening_balance::get_tp1_catalog),
        )
        .route(
            "/payroll/runs/{id}",
            get(payroll::get_run).delete(payroll::delete_run),
        )
        .route(
            "/payroll/opening-balances/{id}",
            get(opening_balance::get_batch).delete(opening_balance::discard_batch),
        )
        .route(
            "/payroll/runs/{id}/parallel-validate",
            get(payroll::parallel_validate),
        )
        .route(
            "/payroll/runs/{id}/variance",
            get(payroll::get_run_variance),
        )
        .route("/payroll/simulate", post(payroll::simulate_compensation))
        .route("/payroll/runs/{id}/cancel", put(payroll::cancel_run))
        .route(
            "/payroll/runs/{id}/journal-preview",
            get(payroll::journal_preview),
        )
        .route(
            "/payroll/runs/{id}/audit-logs",
            get(payroll::list_run_audit_logs),
        )
        .route("/payroll/runs/{id}/items", get(payroll::get_items))
        .route(
            "/payroll/runs/{run_id}/items/{employee_id}/pcb",
            put(payroll::update_item_pcb),
        )
        .route(
            "/payroll/runs/{run_id}/items/{employee_id}/breakdown",
            get(payroll::get_payslip_breakdown),
        )
        .route(
            "/payroll/runs/{id}/submit-approval",
            put(payroll::submit_run_for_approval),
        )
        .route("/payroll/runs/{id}/approve", put(payroll::approve_run))
        .route(
            "/payroll/runs/{id}/return",
            put(payroll::return_run_for_changes),
        )
        .route("/payroll/runs/{id}/lock", put(payroll::lock_run))
        .route(
            "/payroll/runs/{id}/email-payslips",
            post(payroll::email_run_payslips),
        )
        .route("/payroll/runs/{id}/reverse", put(payroll::reverse_run))
        .route("/jobs/{id}", get(job::status))
        .route("/reports/periods", get(report::report_periods))
        .route("/reports/payroll-summary", get(report::payroll_summary))
        .route(
            "/reports/payroll-department",
            get(report::payroll_by_department),
        )
        .route("/reports/leave", get(report::leave_report))
        .route("/reports/claims", get(report::claims_report))
        .route("/reports/statutory", get(report::statutory_report))
        .route("/reports/ea-form/employees", get(report::list_ea_employees))
        .route("/reports/form-e", get(report::form_e_summary))
        .route("/reports/hrdf", get(report::hrdf_summary))
        .route("/reports/cp22-queue", get(report::list_cp22_queue))
}
