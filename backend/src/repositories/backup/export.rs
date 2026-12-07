use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::backup::*;

// ─── Export reads (one company-scoped projection per table) ───
//
// Every list read is ordered by primary key. `id` is uuidv7, so the order is
// stable and time-correlated, which makes a re-export of an unchanged company
// byte-comparable and makes the ids a restore mints reproducible. Without it the
// row order — and hence the restore's id assignment — was whatever the planner
// happened to return.

pub async fn company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Option<CompanyExport>> {
    // `timezone` and `geofence_mode` are NOT NULL, but the export projects them
    // as nullable: the importer reads `None` as "this archive predates capture"
    // and must be able to express that for an archive it did not write.
    let company = sqlx::query_as!(
        CompanyExport,
        r#"SELECT id, name, registration_number, tax_number, epf_number, socso_code, eis_code,
                  hrdf_number, address_line1, address_line2, city, state, postcode, country,
                  phone, email, logo_url, hrdf_enabled, unpaid_leave_divisor, is_active,
                  created_at, updated_at,
                  attendance_method, timezone AS "timezone?", geofence_mode AS "geofence_mode?",
                  attendance_network_mode AS "attendance_network_mode?",
                  auto_absent_last_run_date,
                  attendance_device_mode AS "attendance_device_mode?",
                  attendance_device_auto_approve_first AS "attendance_device_auto_approve_first?",
                  attendance_photo_mode AS "attendance_photo_mode?",
                  attendance_photo_retention_days AS "attendance_photo_retention_days?",
                  bank_originator_code AS "bank_originator_code?",
                  payslip_mask_sensitive AS "payslip_mask_sensitive?",
                  payslip_pdf_password_mode AS "payslip_pdf_password_mode?",
                  allow_split_shifts AS "allow_split_shifts?",
                  festive_theme AS "festive_theme?",
                  festive_motion_enabled AS "festive_motion_enabled?"
           FROM companies WHERE id = $1"#,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(company)
}

pub async fn company_work_schedules(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CompanyWorkScheduleExport>> {
    let rows = sqlx::query_as!(
        CompanyWorkScheduleExport,
        r#"SELECT id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes,
                  half_day_hours, timezone, is_default, created_at, updated_at
           FROM company_work_schedules WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn company_locations(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CompanyLocationExport>> {
    let rows = sqlx::query_as!(
        CompanyLocationExport,
        r#"SELECT id, company_id, name, latitude, longitude, radius_meters, is_active,
                  created_at, updated_at
           FROM company_locations WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_groups(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollGroupExport>> {
    let rows = sqlx::query_as!(
        PayrollGroupExport,
        r#"SELECT id, company_id, name, description, cutoff_day, payment_day, is_active,
                  created_at, updated_at
           FROM payroll_groups WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employees(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeExport>> {
    let rows = sqlx::query_as!(
        EmployeeExport,
        r#"SELECT id, company_id, employee_number, full_name, ic_number, passport_number,
                  date_of_birth, gender::text AS "gender?", nationality, race::text AS "race?", residency_status::text AS "residency_status!", marital_status::text AS "marital_status?",
                  email, phone, address_line1, address_line2, city, state, postcode,
                  department, designation, cost_centre, branch, employment_type::text AS "employment_type!",
                  date_joined, probation_start, probation_end, confirmation_date,
                  date_resigned, resignation_reason,
                  basic_salary, hourly_rate, daily_rate,
                  bank_name, bank_account_number, bank_account_type,
                  tax_identification_number, epf_number, socso_number, eis_number,
                  working_spouse, num_children, epf_category,
                  lindung_24h_opted_out AS "lindung_24h_opted_out?",
                  socso_prior_contributor AS "socso_prior_contributor?",
                  eis_prior_contributor AS "eis_prior_contributor?",
                  is_tax_resident AS "is_tax_resident!",
                  is_disabled AS "is_disabled?",
                  spouse_disabled AS "spouse_disabled?",
                  num_disabled_children AS "num_disabled_children?",
                  num_children_18_plus_edu AS "num_children_18_plus_edu?",
                  bik_monthly_sen AS "bik_monthly_sen?",
                  vola_monthly_sen AS "vola_monthly_sen?",
                  is_muslim, zakat_eligible, zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount,
                  hrdf_contribution, payroll_group_id, salary_group,
                  is_active, deleted_at, created_at, updated_at, archived_at,
                  manager_id, attendance_device_enrolled_once
           FROM employees WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_allowances(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeAllowanceExport>> {
    let rows = sqlx::query_as!(
        EmployeeAllowanceExport,
        r#"SELECT ea.id, ea.employee_id, ea.pay_component_id, ea.category, ea.name, ea.description, ea.amount,
                  ea.is_taxable, ea.is_recurring, ea.effective_from, ea.effective_to,
                  ea.is_active, ea.created_at, ea.updated_at
           FROM employee_allowances ea
           JOIN employees e ON ea.employee_id = e.id
           WHERE e.company_id = $1 ORDER BY ea.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn salary_history(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<SalaryHistoryExport>> {
    let rows = sqlx::query_as!(
        SalaryHistoryExport,
        r#"SELECT sh.id, sh.employee_id, sh.old_salary, sh.new_salary,
                  sh.effective_date, sh.reason, sh.change_type, sh.notes,
                  sh.approved_by, sh.approved_at, sh.approval_status,
                  sh.rejected_by, sh.rejected_at, sh.review_notes, sh.created_at
           FROM salary_history sh
           JOIN employees e ON sh.employee_id = e.id
           WHERE e.company_id = $1 ORDER BY sh.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn tp3_records(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<Tp3RecordExport>> {
    let rows = sqlx::query_as!(
        Tp3RecordExport,
        r#"SELECT t.id, t.employee_id, t.tax_year, t.previous_employer_name,
                  t.previous_income_ytd, t.previous_epf_ytd, t.previous_pcb_ytd,
                  t.previous_socso_ytd, t.previous_zakat_ytd, t.created_at
           FROM tp3_records t
           JOIN employees e ON t.employee_id = e.id
           WHERE e.company_id = $1 ORDER BY t.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn leave_types(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<LeaveTypeExport>> {
    let rows = sqlx::query_as!(
        LeaveTypeExport,
        r#"SELECT id, company_id, name, description, default_days, is_paid, is_active,
                  max_carry_forward, carry_forward_expiry_months, is_system,
                  count_mode, prorate_mid_year, requires_attachment, tenure_tiers,
                  created_at, updated_at
           FROM leave_types WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn leave_balances(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<LeaveBalanceExport>> {
    let rows = sqlx::query_as!(
        LeaveBalanceExport,
        r#"SELECT lb.id, lb.employee_id, lb.leave_type_id, lb.year,
                  lb.entitled_days, lb.taken_days, lb.pending_days, lb.carried_forward,
                  lb.carry_forward_expires_at,
                  lb.created_at, lb.updated_at
           FROM leave_balances lb
           JOIN employees e ON lb.employee_id = e.id
           WHERE e.company_id = $1 ORDER BY lb.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn leave_requests(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<LeaveRequestExport>> {
    let rows = sqlx::query_as!(
        LeaveRequestExport,
        r#"SELECT id, employee_id, company_id, leave_type_id, start_date, end_date, days,
                  half_day_session, year_allocations,
                  reason, status, review_notes, attachment_url, attachment_name,
                  current_approval_level, required_approval_levels,
                  level1_reviewed_by, level1_reviewed_at, level1_review_notes,
                  escalate_role_snapshot, created_at, updated_at
           FROM leave_requests WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn claims(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ClaimExport>> {
    let rows = sqlx::query_as!(
        ClaimExport,
        r#"SELECT id, employee_id, company_id, title, description, amount, category,
                  receipt_url, receipt_file_name, expense_date, status,
                  submitted_at, payroll_run_id, review_notes,
                  current_approval_level, required_approval_levels,
                  level1_reviewed_by, level1_reviewed_at, level1_review_notes,
                  escalate_role_snapshot, created_at, updated_at
           FROM claims WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn overtime_applications(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<OvertimeExport>> {
    let rows = sqlx::query_as!(
        OvertimeExport,
        r#"SELECT id, employee_id, company_id, ot_date, start_time, end_time, hours,
                  ot_type, reason, status, payroll_run_id, review_notes,
                  current_approval_level, required_approval_levels,
                  level1_reviewed_by, level1_reviewed_at, level1_review_notes,
                  escalate_role_snapshot, created_at, updated_at
           FROM overtime_applications WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_runs(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollRunExport>> {
    let rows = sqlx::query_as!(
        PayrollRunExport,
        r#"SELECT id, company_id, payroll_group_id, period_year, period_month,
                  period_start, period_end, pay_date, status::text AS "status!",
                  total_gross, total_net, total_employer_cost,
                  total_epf_employee, total_epf_employer,
                  total_socso_employee, total_socso_employer,
                  total_eis_employee, total_eis_employer,
                  total_pcb, total_zakat, employee_count, version, notes,
                  cancelled_at, cancel_reason, calculation_snapshot,
                  tax_year::int4 AS "tax_year?",
                  contribution_year::int4 AS "contribution_year?",
                  contribution_month::int4 AS "contribution_month?",
                  total_lindung_24h_employee, total_cp38,
                  run_type AS "run_type?", run_sequence AS "run_sequence?", employee_ids AS "employee_ids?",
                  calculation_mode AS "calculation_mode?",
                  external_source_system, external_source_sha256, external_review_notes,
                  created_at, updated_at
           FROM payroll_runs WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_items(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollItemExport>> {
    let rows = sqlx::query_as!(
        PayrollItemExport,
        r#"SELECT pi.id, pi.payroll_run_id, pi.employee_id,
                  pi.basic_salary, pi.gross_salary, pi.taxable_gross, pi.total_allowances, pi.total_overtime,
                  pi.total_bonus, pi.total_commission, pi.total_claims,
                  pi.epf_employee, pi.epf_employer, pi.socso_employee, pi.socso_employer,
                  pi.eis_employee, pi.eis_employer, pi.lindung_24h_employee,
                  pi.pcb_amount, pi.cp38_amount, pi.zakat_amount,
                  pi.ptptn_amount, pi.tabung_haji_amount,
                  pi.total_loan_deductions, pi.total_other_deductions,
                  pi.unpaid_leave_deduction, pi.unpaid_leave_days,
                  pi.total_deductions, pi.net_salary, pi.employer_cost,
                  pi.ytd_gross, pi.ytd_epf_employee, pi.ytd_pcb, pi.ytd_cp38,
                  pi.ytd_socso_employee, pi.ytd_eis_employee, pi.ytd_lindung_24h_employee,
                  pi.ytd_zakat, pi.ytd_net,
                  pi.working_days, pi.days_worked, pi.is_prorated,
                  pi.epf_wage, pi.socso_wage, pi.eis_wage, pi.hrdf_wage, pi.hrdf_levy AS "hrdf_levy?",
                  pi.bank_name, pi.bank_account_number, pi.bank_account_type,
                  pi.created_at, pi.updated_at
           FROM payroll_items pi
           JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
           WHERE pr.company_id = $1 ORDER BY pi.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_item_details(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollItemDetailExport>> {
    let rows = sqlx::query_as!(
        PayrollItemDetailExport,
        r#"SELECT pid.id, pid.payroll_item_id, pid.pay_component_id, pid.category, pid.item_type,
                  pid.description, pid.amount, pid.is_taxable, pid.is_statutory, pid.created_at
           FROM payroll_item_details pid
           JOIN payroll_items pi ON pid.payroll_item_id = pi.id
           JOIN payroll_runs pr ON pi.payroll_run_id = pr.id
           WHERE pr.company_id = $1 ORDER BY pid.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_entries(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollEntryExport>> {
    let rows = sqlx::query_as!(
        PayrollEntryExport,
        r#"SELECT id, employee_id, company_id, pay_component_id, period_year, period_month,
                  category, item_type, description AS "description?", amount, quantity, rate,
                  is_taxable, is_processed, payroll_run_id,
                  overtime_application_id, leave_request_id,
                  created_at, updated_at
           FROM payroll_entries WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn document_categories(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<DocumentCategoryExport>> {
    let rows = sqlx::query_as!(
        DocumentCategoryExport,
        r#"SELECT id, company_id, name, description, is_active, created_at
           FROM document_categories WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn documents(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<DocumentExport>> {
    let rows = sqlx::query_as!(
        DocumentExport,
        r#"SELECT id, company_id, employee_id, category_id, title, description,
                  file_name, file_url, file_size, mime_type, status::text AS "status!",
                  issue_date, expiry_date, is_confidential, tags,
                  deleted_at, created_at, updated_at
           FROM documents WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn teams(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<TeamExport>> {
    let rows = sqlx::query_as!(
        TeamExport,
        r#"SELECT id, company_id, name, description, tag, is_active, created_at, updated_at
           FROM teams WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn team_members(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<TeamMemberExport>> {
    let rows = sqlx::query_as!(
        TeamMemberExport,
        r#"SELECT tm.id, tm.team_id, tm.employee_id, tm.role, tm.joined_at
           FROM team_members tm
           JOIN teams t ON tm.team_id = t.id
           WHERE t.company_id = $1 ORDER BY tm.id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn holidays(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<HolidayExport>> {
    let rows = sqlx::query_as!(
        HolidayExport,
        r#"SELECT id, company_id, name, date, holiday_type, description, is_recurring, state,
                  created_at, updated_at
           FROM holidays WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn working_day_config(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<WorkingDayConfigExport>> {
    let rows = sqlx::query_as!(
        WorkingDayConfigExport,
        r#"SELECT id, company_id, day_of_week, is_working_day, created_at, updated_at
           FROM working_day_config WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn email_templates(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmailTemplateExport>> {
    let rows = sqlx::query_as!(
        EmailTemplateExport,
        r#"SELECT id, company_id, name, letter_type, subject, body_html, is_active AS "is_active?",
                  created_at, updated_at
           FROM email_templates WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn company_settings(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CompanySettingExport>> {
    let rows = sqlx::query_as!(
        CompanySettingExport,
        r#"SELECT id, company_id, category, key, value, label, description, updated_at
           FROM company_settings WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn code_items(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CodeItemExport>> {
    let rows = sqlx::query_as!(
        CodeItemExport,
        r#"SELECT id, company_id, group_code, code, label, labels_i18n, metadata,
                  sort_order, is_system, is_active, effective_from, effective_to,
                  created_at, updated_at
           FROM code_items WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn pay_components(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayComponentExport>> {
    let rows = sqlx::query_as!(
        PayComponentExport,
        r#"SELECT id, company_id, code, name, description, category, item_type,
                  subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
                  tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code,
                  sort_order, is_system, is_active, created_at, updated_at
           FROM pay_components WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_tp1_claims(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeTp1ClaimExport>> {
    let rows = sqlx::query_as!(
        EmployeeTp1ClaimExport,
        r#"SELECT id, company_id, employee_id, tax_year, claim_month, relief_code,
                  amount_sen, description, source_reference, created_by, created_at
           FROM employee_tp1_claims WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_cp38_directives(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeCp38DirectiveExport>> {
    let rows = sqlx::query_as!(
        EmployeeCp38DirectiveExport,
        r#"SELECT id, company_id, employee_id, tax_year, directive_reference, monthly_amount,
                  start_month, end_month, is_active, notes, created_by, created_at, updated_at
           FROM employee_cp38_directives WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn payroll_opening_balance_batches(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<OpeningBalanceBatchExport>> {
    let rows = sqlx::query_as!(
        OpeningBalanceBatchExport,
        r#"SELECT id, company_id, tax_year, as_of_month, source_system, source_filename,
                  source_sha256, status, employee_count, control_total_gross,
                  control_total_taxable_gross, control_total_pcb,
                  control_total_epf_employee, control_total_epf_employer,
                  control_total_socso_employee, control_total_socso_employer,
                  control_total_eis_employee, control_total_eis_employer,
                  control_total_lindung_24h_employee, control_total_cp38,
                  control_total_zakat, notes, imported_by, imported_at,
                  reconciled_by, reconciled_at, reconciliation_notes,
                  created_at, updated_at
           FROM payroll_opening_balance_batches WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_opening_balances(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeOpeningBalanceExport>> {
    let rows = sqlx::query_as!(
        EmployeeOpeningBalanceExport,
        r#"SELECT id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked,
                  basic_ytd, allowances_ytd, bonus_ytd, commission_ytd, overtime_ytd,
                  unpaid_leave_ytd, non_taxable_ytd, gross_ytd, taxable_gross_ytd,
                  epf_employee_ytd, epf_employer_ytd, socso_employee_ytd, socso_employer_ytd,
                  eis_employee_ytd, eis_employer_ytd, lindung_24h_employee_ytd,
                  pcb_ytd, cp38_ytd, zakat_ytd, net_ytd, tp1_relief_ytd,
                  source_reference, raw_source_json, created_at, staged_side_effects
           FROM employee_opening_balances WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn shift_templates(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ShiftTemplateExport>> {
    let rows = sqlx::query_as!(
        ShiftTemplateExport,
        r#"SELECT id, company_id, name, start_time, end_time, grace_minutes,
                  unpaid_break_minutes, is_open, created_at, updated_at
           FROM shift_templates WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_work_schedules(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeWorkScheduleExport>> {
    let rows = sqlx::query_as!(
        EmployeeWorkScheduleExport,
        r#"SELECT id, employee_id, company_id, day_of_week, start_time, end_time,
                  grace_minutes, is_active, effective_from, is_day_off,
                  shift_template_id, created_by, is_open, created_at, updated_at
           FROM employee_work_schedules WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_shift_off_days(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeShiftOffDayExport>> {
    let rows = sqlx::query_as!(
        EmployeeShiftOffDayExport,
        r#"SELECT id, company_id, employee_id, work_date, created_by, created_at
           FROM employee_shift_off_days WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_dated_shifts(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeDatedShiftExport>> {
    let rows = sqlx::query_as!(
        EmployeeDatedShiftExport,
        r#"SELECT company_id, employee_id, work_date, is_active, is_open,
                  start_time, end_time, grace_minutes, shift_template_id, created_by
           FROM employee_dated_shifts WHERE company_id = $1
           ORDER BY employee_id, work_date"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn holiday_exceptions(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<HolidayExceptionExport>> {
    let rows = sqlx::query_as!(
        HolidayExceptionExport,
        r#"SELECT id, company_id, holiday_id, occurrence_year, override_date,
                  override_name, override_holiday_type, override_description,
                  created_at, created_by
           FROM holiday_exceptions WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn merit_items(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<MeritItemExport>> {
    let rows = sqlx::query_as!(
        MeritItemExport,
        r#"SELECT id, company_id, department, polarity, name, score_mode, points,
                  guidance, template_key, sort_order, is_active, created_at, updated_at
           FROM merit_items WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn merit_entries(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<MeritEntryExport>> {
    let rows = sqlx::query_as!(
        MeritEntryExport,
        r#"SELECT id, company_id, employee_id, item_id, occurred_on, quantity,
                  points_applied, note, recorded_by, created_at
           FROM merit_entries WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn company_networks(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<CompanyNetworkExport>> {
    let rows = sqlx::query_as!(
        CompanyNetworkExport,
        r#"SELECT id, company_id, label, network, prefix_len, is_active,
                  approved_by, approved_at, learned_from_observation,
                  created_at, updated_at
           FROM company_networks WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn user_groups(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<UserGroupExport>> {
    let rows = sqlx::query_as!(
        UserGroupExport,
        r#"SELECT id, company_id, name, description, is_active,
                  created_at, updated_at, created_by, updated_by
           FROM user_groups WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn user_group_permissions(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<UserGroupPermissionExport>> {
    let rows = sqlx::query_as!(
        UserGroupPermissionExport,
        r#"SELECT ugp.group_id, ugp.permission, ugp.granted_at, ugp.granted_by
           FROM user_group_permissions ugp
           JOIN user_groups ug ON ug.id = ugp.group_id
           WHERE ug.company_id = $1
           ORDER BY ugp.group_id, ugp.permission"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn approval_rules(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ApprovalRuleExport>> {
    let rows = sqlx::query_as!(
        ApprovalRuleExport,
        r#"SELECT id, company_id, entity_type, min_amount_sen, min_days,
                  required_levels, escalate_role, is_active, created_by,
                  created_at, updated_at
           FROM approval_rules WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn approval_delegations(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ApprovalDelegationExport>> {
    let rows = sqlx::query_as!(
        ApprovalDelegationExport,
        r#"SELECT id, company_id, delegator_user_id, delegate_user_id, scope,
                  starts_at, ends_at, reason, is_active, created_by,
                  created_at, updated_at
           FROM approval_delegations WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn employee_change_requests(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeChangeRequestExport>> {
    let rows = sqlx::query_as!(
        EmployeeChangeRequestExport,
        r#"SELECT id, company_id, employee_id, requested_by, request_type,
                  payload, reason, status, reviewed_by, reviewed_at,
                  review_notes, created_at, updated_at
           FROM employee_change_requests WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn shift_swaps(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    // Ordered by id for byte-comparable re-exports.
) -> AppResult<Vec<ShiftSwapExport>> {
    let rows = sqlx::query_as!(
        ShiftSwapExport,
        r#"SELECT id, company_id, requester_employee_id, target_employee_id,
                  requester_work_date, target_work_date, reason, status,
                  peer_responded_by, peer_responded_at, reviewed_by,
                  reviewed_at, review_notes, created_by, created_at, updated_at
           FROM shift_swaps WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn attendance_anomaly_dismissals(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<AttendanceAnomalyDismissalExport>> {
    let rows = sqlx::query_as!(
        AttendanceAnomalyDismissalExport,
        r#"SELECT id, company_id, employee_a_id, employee_b_id, reason,
                  dismissed_by, dismissed_at, expires_at
           FROM attendance_anomaly_dismissals WHERE company_id = $1 ORDER BY id"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
