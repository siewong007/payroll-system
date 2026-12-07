mod restore;
#[cfg(test)]
mod tests;
mod validate;

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::files;
use restore::{
    importable_employee_email, provision_imported_employee_account_with_hash, remap_id,
    rewrite_attachment_urls,
};
use validate::{
    AccountImportOutcome, SUPPORTED_FORMAT_VERSIONS, normalize_employee_number_for_import,
    referenced_backup_file_keys, sanitize_attendance_config, validate_backup_row_caps,
};

use crate::core::error::{AppError, AppResult};
use crate::core::{timezone, upload_path};
use crate::models::audit::AuditRequestMeta;
use crate::models::backup::{CompanyBackup, ImportResult};
use crate::repositories::{
    backup as backup_repo, companies, mfa_challenges, refresh_tokens, user_sessions, users,
};
use crate::services::audit_service;

const COLS_PAYROLL_GROUPS: &str =
    "id, company_id, name, description, cutoff_day, payment_day, is_active, created_at, updated_at";
const COLS_EMPLOYEES: &str = "id, company_id, employee_number, full_name, ic_number, passport_number, date_of_birth, gender, nationality, race, residency_status, marital_status, email, phone, address_line1, address_line2, city, state, postcode, department, designation, cost_centre, branch, employment_type, date_joined, probation_start, probation_end, confirmation_date, date_resigned, resignation_reason, basic_salary, hourly_rate, daily_rate, bank_name, bank_account_number, bank_account_type, tax_identification_number, epf_number, socso_number, eis_number, working_spouse, num_children, epf_category, is_muslim, zakat_eligible, zakat_monthly_amount, ptptn_monthly_amount, tabung_haji_amount, hrdf_contribution, payroll_group_id, salary_group, is_active, deleted_at, created_at, updated_at, archived_at, lindung_24h_opted_out, socso_prior_contributor, eis_prior_contributor, is_tax_resident, is_disabled, spouse_disabled, num_disabled_children, num_children_18_plus_edu, bik_monthly_sen, vola_monthly_sen, manager_id, attendance_device_enrolled_once";
const COLS_CODE_ITEMS: &str = "id, company_id, group_code, code, label, labels_i18n, metadata, sort_order, is_system, is_active, effective_from, effective_to, created_at, updated_at";
const COLS_PAY_COMPONENTS: &str = "id, company_id, code, name, description, category, item_type, subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf, tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code, sort_order, is_system, is_active, created_at, updated_at";
const COLS_EMPLOYEE_ALLOWANCES: &str = "id, employee_id, company_id, pay_component_id, category, name, description, amount, is_taxable, is_recurring, effective_from, effective_to, is_active, created_at, updated_at";
const COLS_SALARY_HISTORY: &str = "id, employee_id, company_id, old_salary, new_salary, effective_date, reason, change_type, notes, approved_by, approved_at, approval_status, rejected_by, rejected_at, review_notes, created_at";
const COLS_TP3_RECORDS: &str = "id, employee_id, company_id, tax_year, previous_employer_name, previous_income_ytd, previous_epf_ytd, previous_pcb_ytd, previous_socso_ytd, previous_zakat_ytd, created_at";
const COLS_LEAVE_TYPES: &str = "id, company_id, name, description, default_days, is_paid, is_active, max_carry_forward, carry_forward_expiry_months, is_system, count_mode, prorate_mid_year, requires_attachment, tenure_tiers, created_at, updated_at";
const COLS_LEAVE_BALANCES: &str = "id, employee_id, leave_type_id, year, entitled_days, taken_days, pending_days, carried_forward, carry_forward_expires_at, created_at, updated_at";
const COLS_LEAVE_REQUESTS: &str = "id, employee_id, company_id, leave_type_id, start_date, end_date, days, half_day_session, year_allocations, reason, status, review_notes, attachment_url, attachment_name, current_approval_level, required_approval_levels, level1_reviewed_by, level1_reviewed_at, level1_review_notes, escalate_role_snapshot, created_at, updated_at";
const COLS_PAYROLL_RUNS: &str = "id, company_id, payroll_group_id, period_year, period_month, period_start, period_end, pay_date, status, total_gross, total_net, total_employer_cost, total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer, total_eis_employee, total_eis_employer, total_pcb, total_zakat, employee_count, version, notes, created_at, updated_at, cancelled_at, cancel_reason, calculation_snapshot, tax_year, contribution_year, contribution_month, total_lindung_24h_employee, total_cp38, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, run_type, run_sequence, employee_ids";
const COLS_CLAIMS: &str = "id, employee_id, company_id, title, description, amount, category, receipt_url, receipt_file_name, expense_date, status, submitted_at, payroll_run_id, review_notes, current_approval_level, required_approval_levels, level1_reviewed_by, level1_reviewed_at, level1_review_notes, escalate_role_snapshot, created_at, updated_at";
const COLS_OVERTIME_APPLICATIONS: &str = "id, employee_id, company_id, ot_date, start_time, end_time, hours, ot_type, reason, status, payroll_run_id, review_notes, current_approval_level, required_approval_levels, level1_reviewed_by, level1_reviewed_at, level1_review_notes, escalate_role_snapshot, created_at, updated_at";
const COLS_PAYROLL_ITEMS: &str = "id, payroll_run_id, employee_id, basic_salary, gross_salary, taxable_gross, total_allowances, total_overtime, total_bonus, total_commission, total_claims, epf_employee, epf_employer, socso_employee, socso_employer, eis_employee, eis_employer, lindung_24h_employee, pcb_amount, cp38_amount, zakat_amount, ptptn_amount, tabung_haji_amount, total_loan_deductions, total_other_deductions, unpaid_leave_deduction, unpaid_leave_days, total_deductions, net_salary, employer_cost, ytd_gross, ytd_epf_employee, ytd_pcb, ytd_cp38, ytd_socso_employee, ytd_eis_employee, ytd_lindung_24h_employee, ytd_zakat, ytd_net, working_days, days_worked, is_prorated, bank_name, bank_account_number, bank_account_type, created_at, updated_at, epf_wage, socso_wage, eis_wage, hrdf_wage, hrdf_levy";
const COLS_PAYROLL_ITEM_DETAILS: &str = "id, payroll_item_id, pay_component_id, category, item_type, description, amount, is_taxable, is_statutory, created_at";
const COLS_PAYROLL_ENTRIES: &str = "id, employee_id, company_id, pay_component_id, period_year, period_month, category, item_type, description, amount, quantity, rate, is_taxable, is_processed, payroll_run_id, overtime_application_id, leave_request_id, created_at, updated_at";
const COLS_DOCUMENT_CATEGORIES: &str = "id, company_id, name, description, is_active, created_at";
const COLS_DOCUMENTS: &str = "id, company_id, employee_id, category_id, title, description, file_name, file_url, file_size, mime_type, status, issue_date, expiry_date, is_confidential, tags, deleted_at, created_at, updated_at";
const COLS_TEAMS: &str =
    "id, company_id, name, description, tag, is_active, created_at, updated_at";
const COLS_TEAM_MEMBERS: &str = "id, team_id, employee_id, role, joined_at";
const COLS_HOLIDAYS: &str = "id, company_id, name, date, holiday_type, description, is_recurring, state, created_at, updated_at";
const COLS_HOLIDAY_EXCEPTIONS: &str = "id, company_id, holiday_id, occurrence_year, override_date, override_name, override_holiday_type, override_description, created_at, created_by";
const COLS_EMPLOYEE_TP1_CLAIMS: &str = "id, company_id, employee_id, tax_year, claim_month, relief_code, amount_sen, description, source_reference, created_by, created_at";
const COLS_EMPLOYEE_CP38_DIRECTIVES: &str = "id, company_id, employee_id, tax_year, directive_reference, monthly_amount, start_month, end_month, is_active, notes, created_by, created_at, updated_at";
const COLS_OPENING_BALANCE_BATCHES: &str = "id, company_id, tax_year, as_of_month, source_system, source_filename, source_sha256, status, employee_count, control_total_gross, control_total_taxable_gross, control_total_pcb, control_total_epf_employee, control_total_epf_employer, control_total_socso_employee, control_total_socso_employer, control_total_eis_employee, control_total_eis_employer, control_total_lindung_24h_employee, control_total_cp38, control_total_zakat, notes, imported_by, imported_at, reconciled_by, reconciled_at, reconciliation_notes, created_at, updated_at";
const COLS_EMPLOYEE_OPENING_BALANCES: &str = "id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked, basic_ytd, allowances_ytd, bonus_ytd, commission_ytd, overtime_ytd, unpaid_leave_ytd, non_taxable_ytd, gross_ytd, taxable_gross_ytd, epf_employee_ytd, epf_employer_ytd, socso_employee_ytd, socso_employer_ytd, eis_employee_ytd, eis_employer_ytd, lindung_24h_employee_ytd, pcb_ytd, cp38_ytd, zakat_ytd, net_ytd, tp1_relief_ytd, source_reference, raw_source_json, created_at, staged_side_effects";
const COLS_SHIFT_TEMPLATES: &str = "id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open, created_at, updated_at";
const COLS_EMPLOYEE_WORK_SCHEDULES: &str = "id, employee_id, company_id, day_of_week, start_time, end_time, grace_minutes, is_active, effective_from, is_day_off, shift_template_id, created_by, is_open, created_at, updated_at";
const COLS_EMPLOYEE_SHIFT_OFF_DAYS: &str =
    "id, company_id, employee_id, work_date, created_by, created_at";
const COLS_EMPLOYEE_DATED_SHIFTS: &str = "company_id, employee_id, work_date, is_active, is_open, start_time, end_time, grace_minutes, shift_template_id, created_by";
const COLS_MERIT_ITEMS: &str = "id, company_id, department, polarity, name, score_mode, points, guidance, template_key, sort_order, is_active, created_at, updated_at";
const COLS_MERIT_ENTRIES: &str = "id, company_id, employee_id, item_id, occurred_on, quantity, points_applied, note, recorded_by, created_at";
const COLS_COMPANY_NETWORKS: &str = "id, company_id, label, network, prefix_len, is_active, approved_by, approved_at, learned_from_observation, created_at, updated_at";
const COLS_USER_GROUPS: &str =
    "id, company_id, name, description, is_active, created_at, updated_at, created_by, updated_by";
const COLS_USER_GROUP_PERMISSIONS: &str = "group_id, permission, granted_at, granted_by";
const COLS_WORKING_DAY_CONFIG: &str =
    "id, company_id, day_of_week, is_working_day, created_at, updated_at";
const COLS_EMAIL_TEMPLATES: &str =
    "id, company_id, name, letter_type, subject, body_html, is_active, created_at, updated_at";
const COLS_COMPANY_SETTINGS: &str =
    "id, company_id, category, key, value, label, description, updated_at";
const COLS_COMPANY_WORK_SCHEDULES: &str = "id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, half_day_hours, timezone, is_default, created_at, updated_at";
const COLS_COMPANY_LOCATIONS: &str =
    "id, company_id, name, latitude, longitude, radius_meters, is_active, created_at, updated_at";
const COLS_APPROVAL_RULES: &str = "id, company_id, entity_type, min_amount_sen, min_days, required_levels, escalate_role, is_active, created_by, created_at, updated_at";
const COLS_APPROVAL_DELEGATIONS: &str = "id, company_id, delegator_user_id, delegate_user_id, scope, starts_at, ends_at, reason, is_active, created_by, created_at, updated_at";
const COLS_EMPLOYEE_CHANGE_REQUESTS: &str = "id, company_id, employee_id, requested_by, request_type, payload, reason, status, reviewed_by, reviewed_at, review_notes, created_at, updated_at";
const COLS_SHIFT_SWAPS: &str = "id, company_id, requester_employee_id, target_employee_id, requester_work_date, target_work_date, reason, status, peer_responded_by, peer_responded_at, reviewed_by, reviewed_at, review_notes, created_by, created_at, updated_at";
const COLS_ATTENDANCE_ANOMALY_DISMISSALS: &str =
    "id, company_id, employee_a_id, employee_b_id, reason, dismissed_by, dismissed_at, expires_at";

fn set_uuid(obj: &mut Map<String, Value>, key: &str, id: Uuid) {
    obj.insert(key.to_owned(), Value::String(id.to_string()));
}

fn set_opt_uuid(obj: &mut Map<String, Value>, key: &str, id: Option<Uuid>) {
    obj.insert(
        key.to_owned(),
        id.map_or(Value::Null, |u| Value::String(u.to_string())),
    );
}

fn set_default(obj: &mut Map<String, Value>, key: &str, default_val: Value) {
    if obj.get(key).is_none_or(Value::is_null) {
        obj.insert(key.to_owned(), default_val);
    }
}

fn to_obj<T: Serialize>(item: &T) -> AppResult<Map<String, Value>> {
    match serde_json::to_value(item)
        .map_err(|e| AppError::Internal(format!("Backup row serialization error: {e}")))?
    {
        Value::Object(map) => Ok(map),
        _ => Err(AppError::Internal("Expected backup row JSON object".into())),
    }
}

fn build_rows<'a, T: Serialize>(
    slice: &'a [T],
    mut transform: impl FnMut(&mut Map<String, Value>, &'a T) -> AppResult<()>,
) -> AppResult<Vec<Value>> {
    let mut out = Vec::with_capacity(slice.len());
    for item in slice {
        let mut obj = to_obj(item)?;
        transform(&mut obj, item)?;
        out.push(Value::Object(obj));
    }
    Ok(out)
}

pub async fn import_company(
    pool: &PgPool,
    backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    importing_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ImportResult> {
    import_company_with_job(
        pool,
        backup,
        target_company_id,
        importing_user_id,
        audit_meta,
        None,
    )
    .await
}

pub async fn import_company_with_job(
    pool: &PgPool,
    backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    importing_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
    exclude_job_id: Option<Uuid>,
) -> AppResult<ImportResult> {
    import_company_with_job_fenced(
        pool,
        backup,
        target_company_id,
        importing_user_id,
        audit_meta,
        exclude_job_id,
        None,
    )
    .await
}

pub async fn import_company_with_job_fenced(
    pool: &PgPool,
    mut backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    importing_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
    exclude_job_id: Option<Uuid>,
    lease_fence: Option<crate::services::job_service::LeaseFence>,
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

    for id in backup
        .payroll_groups
        .iter()
        .map(|x| x.id)
        .chain(backup.employees.iter().map(|x| x.id))
        .chain(backup.employee_allowances.iter().map(|x| x.id))
        .chain(backup.salary_history.iter().map(|x| x.id))
        .chain(backup.tp3_records.iter().map(|x| x.id))
        .chain(backup.leave_types.iter().map(|x| x.id))
        .chain(backup.leave_balances.iter().map(|x| x.id))
        .chain(backup.leave_requests.iter().map(|x| x.id))
        .chain(backup.claims.iter().map(|x| x.id))
        .chain(backup.overtime_applications.iter().map(|x| x.id))
        .chain(backup.payroll_runs.iter().map(|x| x.id))
        .chain(backup.payroll_items.iter().map(|x| x.id))
        .chain(backup.payroll_item_details.iter().map(|x| x.id))
        .chain(backup.payroll_entries.iter().map(|x| x.id))
        .chain(backup.document_categories.iter().map(|x| x.id))
        .chain(backup.documents.iter().map(|x| x.id))
        .chain(backup.teams.iter().map(|x| x.id))
        .chain(backup.team_members.iter().map(|x| x.id))
        .chain(backup.holidays.iter().map(|x| x.id))
        .chain(backup.working_day_config.iter().map(|x| x.id))
        .chain(backup.email_templates.iter().map(|x| x.id))
        .chain(backup.company_settings.iter().map(|x| x.id))
        .chain(backup.company_work_schedules.iter().map(|x| x.id))
        .chain(backup.company_locations.iter().map(|x| x.id))
        .chain(backup.code_items.iter().map(|x| x.id))
        .chain(backup.pay_components.iter().map(|x| x.id))
        .chain(backup.employee_tp1_claims.iter().map(|x| x.id))
        .chain(backup.employee_cp38_directives.iter().map(|x| x.id))
        .chain(backup.payroll_opening_balance_batches.iter().map(|x| x.id))
        .chain(backup.employee_opening_balances.iter().map(|x| x.id))
        .chain(backup.shift_templates.iter().map(|x| x.id))
        .chain(backup.employee_work_schedules.iter().map(|x| x.id))
        .chain(backup.employee_shift_off_days.iter().map(|x| x.id))
        .chain(backup.holiday_exceptions.iter().map(|x| x.id))
        .chain(backup.merit_items.iter().map(|x| x.id))
        .chain(backup.merit_entries.iter().map(|x| x.id))
        .chain(backup.company_networks.iter().map(|x| x.id))
        .chain(backup.user_groups.iter().map(|x| x.id))
        .chain(backup.approval_rules.iter().map(|x| x.id))
        .chain(backup.approval_delegations.iter().map(|x| x.id))
        .chain(backup.employee_change_requests.iter().map(|x| x.id))
        .chain(backup.shift_swaps.iter().map(|x| x.id))
        .chain(backup.attendance_anomaly_dismissals.iter().map(|x| x.id))
    {
        remap.insert(id, Uuid::now_v7());
    }

    let r = |old: Uuid, field: &str| -> AppResult<Uuid> { remap_id(&remap, old, field) };
    let ro = |old: Option<Uuid>, field: &str| -> AppResult<Option<Uuid>> {
        old.map(|id| remap_id(&remap, id, field)).transpose()
    };

    // Pre-hash one temporary locked portal password off-thread *before* starting the DB tx.
    let normalized_emails: Vec<String> = backup
        .employees
        .iter()
        .filter_map(|e| {
            importable_employee_email(
                e.email.as_deref(),
                e.is_active,
                e.deleted_at.is_some(),
                e.archived_at.is_some(),
            )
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

    // Prepare all table JSONB batches upfront with strict FK remapping and legacy defaults.
    let payroll_group_rows = build_rows(&backup.payroll_groups, |obj, pg| {
        set_uuid(obj, "id", r(pg.id, "payroll_groups.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let mut employee_provision_targets = Vec::new();
    let mut manager_pairs: Vec<(Uuid, Uuid)> = Vec::new();
    let employee_rows = build_rows(&backup.employees, |obj, e| {
        let emp_id = r(e.id, "employees.id")?;
        set_uuid(obj, "id", emp_id);
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "payroll_group_id",
            ro(e.payroll_group_id, "employees.payroll_group_id")?,
        );
        // Pass 1 inserts with manager_id = NULL so self-referential hierarchy rows
        // never hit an intra-batch FK ordering error; Pass 2 updates manager_id.
        if let Some(new_mgr_id) = ro(e.manager_id, "employees.manager_id")?
            && new_mgr_id != emp_id
        {
            manager_pairs.push((emp_id, new_mgr_id));
        }
        set_opt_uuid(obj, "manager_id", None);
        // INV-26: archived employees must never enter DB with is_active = true.
        let is_active = if e.archived_at.is_some() {
            false
        } else {
            e.is_active.unwrap_or(true)
        };
        obj.insert("is_active".into(), Value::Bool(is_active));
        set_default(obj, "lindung_24h_opted_out", Value::Bool(false));
        set_default(obj, "socso_prior_contributor", Value::Bool(false));
        set_default(obj, "eis_prior_contributor", Value::Bool(false));
        set_default(obj, "is_tax_resident", Value::Bool(true));
        set_default(obj, "is_disabled", Value::Bool(false));
        set_default(obj, "spouse_disabled", Value::Bool(false));
        set_default(obj, "num_disabled_children", Value::from(0));
        set_default(obj, "num_children_18_plus_edu", Value::from(0));
        set_default(obj, "bik_monthly_sen", Value::from(0));
        set_default(obj, "vola_monthly_sen", Value::from(0));
        employee_provision_targets.push((emp_id, e));
        Ok(())
    })?;

    let code_item_rows = build_rows(&backup.code_items, |obj, ci| {
        set_uuid(obj, "id", r(ci.id, "code_items.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let pay_component_rows = build_rows(&backup.pay_components, |obj, pc| {
        set_uuid(obj, "id", r(pc.id, "pay_components.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let allowance_rows = build_rows(&backup.employee_allowances, |obj, a| {
        set_uuid(obj, "id", r(a.id, "employee_allowances.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(a.employee_id, "employee_allowances.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "pay_component_id",
            ro(a.pay_component_id, "employee_allowances.pay_component_id")?,
        );
        set_default(obj, "is_active", Value::Bool(true));
        Ok(())
    })?;

    // Move actor-dependent row builders into Phase 2 (after login provisioning & valid_users).
    let tp3_rows = build_rows(&backup.tp3_records, |obj, t| {
        set_uuid(obj, "id", r(t.id, "tp3_records.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(t.employee_id, "tp3_records.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let leave_type_rows = build_rows(&backup.leave_types, |obj, lt| {
        set_uuid(obj, "id", r(lt.id, "leave_types.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let mut clamped_leave_balances = 0usize;
    let leave_balance_rows = build_rows(&backup.leave_balances, |obj, lb| {
        set_uuid(obj, "id", r(lb.id, "leave_balances.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(lb.employee_id, "leave_balances.employee_id")?,
        );
        set_uuid(
            obj,
            "leave_type_id",
            r(lb.leave_type_id, "leave_balances.leave_type_id")?,
        );
        let mut clamped = false;
        for (field, val) in [
            ("entitled_days", lb.entitled_days),
            ("taken_days", lb.taken_days),
            ("pending_days", lb.pending_days),
            ("carried_forward", lb.carried_forward),
        ] {
            if val < rust_decimal::Decimal::ZERO {
                obj.insert(field.into(), Value::String("0".into()));
                clamped = true;
            }
        }
        if clamped {
            clamped_leave_balances += 1;
        }
        Ok(())
    })?;
    if clamped_leave_balances > 0 {
        warnings.push(format!(
            "Clamped negative day balance(s) to 0 in {clamped_leave_balances} legacy leave balance row(s)."
        ));
    }

    let mut pending_runs_reset = 0usize;
    let payroll_run_rows = build_rows(&backup.payroll_runs, |obj, pr| {
        set_uuid(obj, "id", r(pr.id, "payroll_runs.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "payroll_group_id",
            r(pr.payroll_group_id, "payroll_runs.payroll_group_id")?,
        );
        let (status, processed_by) = if pr.status == "pending_approval" {
            pending_runs_reset += 1;
            ("processed", Some(importing_user_id))
        } else {
            (pr.status.as_str(), None)
        };
        obj.insert("status".into(), Value::String(status.to_owned()));
        set_opt_uuid(obj, "processed_by", processed_by);
        if status == "cancelled" && pr.cancelled_at.is_none() {
            let fallback_ts = serde_json::to_value(pr.updated_at)
                .map_err(|e| AppError::Internal(format!("Timestamp serialization error: {e}")))?;
            if let Some(updated_val) = obj.get("updated_at").cloned() {
                obj.insert("cancelled_at".into(), updated_val);
            } else {
                obj.insert("cancelled_at".into(), fallback_ts);
            }
        }
        set_default(obj, "tax_year", Value::from(pr.pay_date.year()));
        set_default(obj, "contribution_year", Value::from(pr.period_year));
        set_default(obj, "contribution_month", Value::from(pr.period_month));
        set_default(obj, "calculation_mode", Value::String("engine".into()));
        set_default(obj, "run_type", Value::String("regular".into()));
        set_default(obj, "run_sequence", Value::from(1));
        if let Some(ref emp_ids) = pr.employee_ids {
            let mut remapped_ids = Vec::with_capacity(emp_ids.len());
            for id in emp_ids {
                remapped_ids.push(Value::String(
                    r(*id, "payroll_runs.employee_ids")?.to_string(),
                ));
            }
            obj.insert("employee_ids".into(), Value::Array(remapped_ids));
        }
        Ok(())
    })?;

    let emp_by_old_id: HashMap<Uuid, &crate::models::backup::EmployeeExport> =
        backup.employees.iter().map(|e| (e.id, e)).collect();
    let payroll_item_rows = build_rows(&backup.payroll_items, |obj, pi| {
        set_uuid(obj, "id", r(pi.id, "payroll_items.id")?);
        set_uuid(
            obj,
            "payroll_run_id",
            r(pi.payroll_run_id, "payroll_items.payroll_run_id")?,
        );
        set_uuid(
            obj,
            "employee_id",
            r(pi.employee_id, "payroll_items.employee_id")?,
        );
        if pi.bank_name.is_none()
            && pi.bank_account_number.is_none()
            && let Some(e) = emp_by_old_id.get(&pi.employee_id)
        {
            obj.insert(
                "bank_name".into(),
                e.bank_name
                    .as_ref()
                    .map_or(Value::Null, |s| Value::String(s.clone())),
            );
            obj.insert(
                "bank_account_number".into(),
                e.bank_account_number
                    .as_ref()
                    .map_or(Value::Null, |s| Value::String(s.clone())),
            );
            obj.insert(
                "bank_account_type".into(),
                e.bank_account_type
                    .as_ref()
                    .map_or(Value::Null, |s| Value::String(s.clone())),
            );
        }
        set_default(obj, "hrdf_levy", Value::from(0));
        Ok(())
    })?;

    let payroll_item_detail_rows = build_rows(&backup.payroll_item_details, |obj, pid| {
        set_uuid(obj, "id", r(pid.id, "payroll_item_details.id")?);
        set_uuid(
            obj,
            "payroll_item_id",
            r(pid.payroll_item_id, "payroll_item_details.payroll_item_id")?,
        );
        set_opt_uuid(
            obj,
            "pay_component_id",
            ro(
                pid.pay_component_id,
                "payroll_item_details.pay_component_id",
            )?,
        );
        Ok(())
    })?;

    let payroll_entry_rows = build_rows(&backup.payroll_entries, |obj, pe| {
        set_uuid(obj, "id", r(pe.id, "payroll_entries.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(pe.employee_id, "payroll_entries.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "pay_component_id",
            ro(pe.pay_component_id, "payroll_entries.pay_component_id")?,
        );
        set_opt_uuid(
            obj,
            "payroll_run_id",
            ro(pe.payroll_run_id, "payroll_entries.payroll_run_id")?,
        );
        set_opt_uuid(
            obj,
            "overtime_application_id",
            ro(
                pe.overtime_application_id,
                "payroll_entries.overtime_application_id",
            )?,
        );
        set_opt_uuid(
            obj,
            "leave_request_id",
            ro(pe.leave_request_id, "payroll_entries.leave_request_id")?,
        );
        set_default(obj, "is_taxable", Value::Bool(true));
        set_default(obj, "is_processed", Value::Bool(false));
        Ok(())
    })?;

    let doc_cat_rows = build_rows(&backup.document_categories, |obj, dc| {
        set_uuid(obj, "id", r(dc.id, "document_categories.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let document_rows = build_rows(&backup.documents, |obj, d| {
        set_uuid(obj, "id", r(d.id, "documents.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "employee_id",
            ro(d.employee_id, "documents.employee_id")?,
        );
        set_opt_uuid(
            obj,
            "category_id",
            ro(d.category_id, "documents.category_id")?,
        );
        set_default(obj, "is_confidential", Value::Bool(false));
        Ok(())
    })?;

    let team_rows = build_rows(&backup.teams, |obj, t| {
        set_uuid(obj, "id", r(t.id, "teams.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let team_member_rows = build_rows(&backup.team_members, |obj, tm| {
        set_uuid(obj, "id", r(tm.id, "team_members.id")?);
        set_uuid(obj, "team_id", r(tm.team_id, "team_members.team_id")?);
        set_uuid(
            obj,
            "employee_id",
            r(tm.employee_id, "team_members.employee_id")?,
        );
        Ok(())
    })?;

    let holiday_rows = build_rows(&backup.holidays, |obj, h| {
        set_uuid(obj, "id", r(h.id, "holidays.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let mut actor_ids = HashSet::new();
    for c in &backup.employee_tp1_claims {
        actor_ids.extend(c.created_by);
    }
    for d in &backup.employee_cp38_directives {
        actor_ids.extend(d.created_by);
    }
    for b in &backup.payroll_opening_balance_batches {
        actor_ids.insert(b.imported_by);
        actor_ids.extend(b.reconciled_by);
    }
    for ws in &backup.employee_work_schedules {
        actor_ids.extend(ws.created_by);
    }
    for sd in &backup.employee_shift_off_days {
        actor_ids.extend(sd.created_by);
    }
    for ds in &backup.employee_dated_shifts {
        actor_ids.extend(ds.created_by);
    }
    for he in &backup.holiday_exceptions {
        actor_ids.extend(he.created_by);
    }
    for me in &backup.merit_entries {
        actor_ids.extend(me.recorded_by);
    }
    for cn in &backup.company_networks {
        actor_ids.extend(cn.approved_by);
    }
    for ug in &backup.user_groups {
        actor_ids.extend(ug.created_by);
        actor_ids.extend(ug.updated_by);
    }
    for ugp in &backup.user_group_permissions {
        actor_ids.extend(ugp.granted_by);
    }
    for s in &backup.salary_history {
        actor_ids.extend(s.approved_by);
        actor_ids.extend(s.rejected_by);
    }
    for lr in &backup.leave_requests {
        actor_ids.extend(lr.level1_reviewed_by);
    }
    for cl in &backup.claims {
        actor_ids.extend(cl.level1_reviewed_by);
    }
    for ot in &backup.overtime_applications {
        actor_ids.extend(ot.level1_reviewed_by);
    }
    for ar in &backup.approval_rules {
        actor_ids.extend(ar.created_by);
    }
    for ad in &backup.approval_delegations {
        actor_ids.insert(ad.delegator_user_id);
        actor_ids.insert(ad.delegate_user_id);
        actor_ids.extend(ad.created_by);
    }
    for cr in &backup.employee_change_requests {
        actor_ids.insert(cr.requested_by);
        actor_ids.extend(cr.reviewed_by);
    }
    for ss in &backup.shift_swaps {
        actor_ids.extend(ss.peer_responded_by);
        actor_ids.extend(ss.reviewed_by);
        actor_ids.extend(ss.created_by);
    }
    for d in &backup.attendance_anomaly_dismissals {
        actor_ids.insert(d.dismissed_by);
    }

    // Check remaining actor-independent tables now so any forged FK fails early or inside tx cleanly.
    let working_day_rows = build_rows(&backup.working_day_config, |obj, w| {
        set_uuid(obj, "id", r(w.id, "working_day_config.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let email_template_rows = build_rows(&backup.email_templates, |obj, et| {
        set_uuid(obj, "id", r(et.id, "email_templates.id")?);
        set_uuid(obj, "company_id", new_company_id);
        obj.insert(
            "body_html".into(),
            Value::String(crate::services::email_service::sanitize_email_html(
                &et.body_html,
            )),
        );
        Ok(())
    })?;

    let company_setting_rows = build_rows(&backup.company_settings, |obj, cs| {
        set_uuid(obj, "id", r(cs.id, "company_settings.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let shift_template_rows = build_rows(&backup.shift_templates, |obj, st| {
        set_uuid(obj, "id", r(st.id, "shift_templates.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let mut deactivated_merit_items = Vec::new();
    let merit_item_rows = build_rows(&backup.merit_items, |obj, mi| {
        let new_id = r(mi.id, "merit_items.id")?;
        if !mi.is_active {
            deactivated_merit_items.push(new_id);
        }
        set_uuid(obj, "id", new_id);
        set_uuid(obj, "company_id", new_company_id);
        obj.insert("is_active".into(), Value::Bool(true));
        Ok(())
    })?;

    let employee_opening_balance_rows =
        build_rows(&backup.employee_opening_balances, |obj, ob| {
            set_uuid(obj, "id", r(ob.id, "employee_opening_balances.id")?);
            set_uuid(
                obj,
                "batch_id",
                r(ob.batch_id, "employee_opening_balances.batch_id")?,
            );
            set_uuid(obj, "company_id", new_company_id);
            set_uuid(
                obj,
                "employee_id",
                r(ob.employee_id, "employee_opening_balances.employee_id")?,
            );
            Ok(())
        })?;

    let company_work_schedule_rows = build_rows(&backup.company_work_schedules, |obj, ws| {
        set_uuid(obj, "id", r(ws.id, "company_work_schedules.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let company_location_rows = build_rows(&backup.company_locations, |obj, loc| {
        set_uuid(obj, "id", r(loc.id, "company_locations.id")?);
        set_uuid(obj, "company_id", new_company_id);
        Ok(())
    })?;

    let mut tx = pool.begin().await?;
    let mut accounts_created = 0usize;
    let mut accounts_linked = 0usize;
    let mut deleted_accounts_skipped = 0usize;
    let mut conflicting_accounts_skipped = 0usize;
    let now = OffsetDateTime::now_utc();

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
        let removed_uploads =
            companies::delete_company_data_excluding_job(&mut tx, new_company_id, exclude_job_id)
                .await?;
        backup_repo::update_company(&mut *tx, new_company_id, &backup.company, now).await?;
        removed_uploads
    } else {
        backup.company.auto_absent_last_run_date = None;
        backup_repo::insert_company(&mut *tx, new_company_id, &backup.company).await?;
        crate::repositories::user_companies::insert(&mut *tx, importing_user_id, new_company_id)
            .await?;
        Vec::new()
    };

    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_groups",
        COLS_PAYROLL_GROUPS,
        &payroll_group_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "employees", COLS_EMPLOYEES, &employee_rows).await?;
    backup_repo::update_employee_managers(&mut *tx, new_company_id, &manager_pairs).await?;

    for (employee_id, e) in employee_provision_targets {
        if let Some(email) = importable_employee_email(
            e.email.as_deref(),
            e.is_active,
            e.deleted_at.is_some(),
            e.archived_at.is_some(),
        ) {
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

    let deactivated = backup_repo::deactivate_unlinked_logins(&mut *tx, &orphan_candidates).await?;
    for user_id in &deactivated {
        user_sessions::revoke_all_for_user(&mut *tx, *user_id).await?;
        refresh_tokens::revoke_all_for_user(&mut *tx, *user_id).await?;
        mfa_challenges::revoke_for_user(&mut *tx, *user_id).await?;
        crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, *user_id).await?;
    }

    let actor_id_list: Vec<Uuid> = actor_ids.into_iter().collect();
    let valid_users =
        backup_repo::existing_user_ids(&mut *tx, new_company_id, &actor_id_list).await?;
    let valid_user = |u: Option<Uuid>| u.filter(|id| valid_users.contains(id));

    let sanitize_escalation_role = |role: Option<&str>| -> Option<String> {
        role.filter(|s| matches!(*s, "hr_manager" | "finance" | "admin" | "super_admin"))
            .map(ToOwned::to_owned)
    };

    let salary_history_rows = build_rows(&backup.salary_history, |obj, s| {
        set_uuid(obj, "id", r(s.id, "salary_history.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(s.employee_id, "salary_history.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "approved_by",
            valid_user(s.approved_by).filter(|_| s.approved_at.is_some()),
        );
        set_opt_uuid(
            obj,
            "rejected_by",
            valid_user(s.rejected_by).filter(|_| s.rejected_at.is_some()),
        );
        let approval_status = if matches!(
            s.approval_status.as_str(),
            "pending" | "approved" | "rejected"
        ) {
            s.approval_status.as_str()
        } else {
            "approved"
        };
        obj.insert(
            "approval_status".into(),
            Value::String(approval_status.to_owned()),
        );
        set_default(obj, "change_type", Value::String("adjustment".into()));
        Ok(())
    })?;

    let leave_request_rows = build_rows(&backup.leave_requests, |obj, lr| {
        set_uuid(obj, "id", r(lr.id, "leave_requests.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(lr.employee_id, "leave_requests.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "leave_type_id",
            r(lr.leave_type_id, "leave_requests.leave_type_id")?,
        );
        let req_levels = lr.required_approval_levels.clamp(1, 2);
        let cur_level = lr.current_approval_level.clamp(1, req_levels);
        obj.insert("required_approval_levels".into(), Value::from(req_levels));
        obj.insert("current_approval_level".into(), Value::from(cur_level));
        set_opt_uuid(
            obj,
            "level1_reviewed_by",
            valid_user(lr.level1_reviewed_by).filter(|_| lr.level1_reviewed_at.is_some()),
        );
        match sanitize_escalation_role(lr.escalate_role_snapshot.as_deref()) {
            Some(role) => {
                obj.insert("escalate_role_snapshot".into(), Value::String(role));
            }
            None => {
                obj.insert("escalate_role_snapshot".into(), Value::Null);
            }
        }
        Ok(())
    })?;

    let claim_rows = build_rows(&backup.claims, |obj, cl| {
        set_uuid(obj, "id", r(cl.id, "claims.id")?);
        set_uuid(obj, "employee_id", r(cl.employee_id, "claims.employee_id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "payroll_run_id",
            ro(cl.payroll_run_id, "claims.payroll_run_id")?,
        );
        let req_levels = cl.required_approval_levels.clamp(1, 2);
        let cur_level = cl.current_approval_level.clamp(1, req_levels);
        obj.insert("required_approval_levels".into(), Value::from(req_levels));
        obj.insert("current_approval_level".into(), Value::from(cur_level));
        set_opt_uuid(
            obj,
            "level1_reviewed_by",
            valid_user(cl.level1_reviewed_by).filter(|_| cl.level1_reviewed_at.is_some()),
        );
        match sanitize_escalation_role(cl.escalate_role_snapshot.as_deref()) {
            Some(role) => {
                obj.insert("escalate_role_snapshot".into(), Value::String(role));
            }
            None => {
                obj.insert("escalate_role_snapshot".into(), Value::Null);
            }
        }
        Ok(())
    })?;

    let overtime_rows = build_rows(&backup.overtime_applications, |obj, ot| {
        set_uuid(obj, "id", r(ot.id, "overtime_applications.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(ot.employee_id, "overtime_applications.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "payroll_run_id",
            ro(ot.payroll_run_id, "overtime_applications.payroll_run_id")?,
        );
        let req_levels = ot.required_approval_levels.clamp(1, 2);
        let cur_level = ot.current_approval_level.clamp(1, req_levels);
        obj.insert("required_approval_levels".into(), Value::from(req_levels));
        obj.insert("current_approval_level".into(), Value::from(cur_level));
        set_opt_uuid(
            obj,
            "level1_reviewed_by",
            valid_user(ot.level1_reviewed_by).filter(|_| ot.level1_reviewed_at.is_some()),
        );
        match sanitize_escalation_role(ot.escalate_role_snapshot.as_deref()) {
            Some(role) => {
                obj.insert("escalate_role_snapshot".into(), Value::String(role));
            }
            None => {
                obj.insert("escalate_role_snapshot".into(), Value::Null);
            }
        }
        Ok(())
    })?;

    backup_repo::bulk_insert_jsonb(&mut tx, "code_items", COLS_CODE_ITEMS, &code_item_rows).await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "pay_components",
        COLS_PAY_COMPONENTS,
        &pay_component_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_allowances",
        COLS_EMPLOYEE_ALLOWANCES,
        &allowance_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "salary_history",
        COLS_SALARY_HISTORY,
        &salary_history_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "tp3_records", COLS_TP3_RECORDS, &tp3_rows).await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "leave_types", COLS_LEAVE_TYPES, &leave_type_rows)
        .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "leave_balances",
        COLS_LEAVE_BALANCES,
        &leave_balance_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "leave_requests",
        COLS_LEAVE_REQUESTS,
        &leave_request_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_runs",
        COLS_PAYROLL_RUNS,
        &payroll_run_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "claims", COLS_CLAIMS, &claim_rows).await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "overtime_applications",
        COLS_OVERTIME_APPLICATIONS,
        &overtime_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_items",
        COLS_PAYROLL_ITEMS,
        &payroll_item_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_item_details",
        COLS_PAYROLL_ITEM_DETAILS,
        &payroll_item_detail_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_entries",
        COLS_PAYROLL_ENTRIES,
        &payroll_entry_rows,
    )
    .await?;
    backup_repo::backfill_restored_overtime_runs(&mut tx, new_company_id).await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "document_categories",
        COLS_DOCUMENT_CATEGORIES,
        &doc_cat_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "documents", COLS_DOCUMENTS, &document_rows).await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "teams", COLS_TEAMS, &team_rows).await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "team_members",
        COLS_TEAM_MEMBERS,
        &team_member_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "holidays", COLS_HOLIDAYS, &holiday_rows).await?;

    let holiday_exception_rows = build_rows(&backup.holiday_exceptions, |obj, he| {
        set_uuid(obj, "id", r(he.id, "holiday_exceptions.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "holiday_id",
            r(he.holiday_id, "holiday_exceptions.holiday_id")?,
        );
        set_opt_uuid(obj, "created_by", valid_user(he.created_by));
        Ok(())
    })?;
    let tp1_claim_rows = build_rows(&backup.employee_tp1_claims, |obj, c| {
        set_uuid(obj, "id", r(c.id, "employee_tp1_claims.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(c.employee_id, "employee_tp1_claims.employee_id")?,
        );
        set_opt_uuid(obj, "created_by", valid_user(c.created_by));
        Ok(())
    })?;
    let cp38_rows = build_rows(&backup.employee_cp38_directives, |obj, d| {
        set_uuid(obj, "id", r(d.id, "employee_cp38_directives.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(d.employee_id, "employee_cp38_directives.employee_id")?,
        );
        set_opt_uuid(obj, "created_by", valid_user(d.created_by));
        Ok(())
    })?;

    let mut downgraded_opening_batches = 0usize;
    let opening_batch_rows = build_rows(&backup.payroll_opening_balance_batches, |obj, b| {
        set_uuid(obj, "id", r(b.id, "payroll_opening_balance_batches.id")?);
        set_uuid(obj, "company_id", new_company_id);
        let imported_by = if valid_users.contains(&b.imported_by) {
            b.imported_by
        } else {
            importing_user_id
        };
        let reconciled_by = valid_user(b.reconciled_by).filter(|id| *id != imported_by);
        let (status, final_imported_by, final_reconciled_by, final_reconciled_at) =
            if b.status == "reconciled" {
                if let (Some(rec_by), Some(_)) = (reconciled_by, b.reconciled_at)
                    && valid_users.contains(&b.imported_by)
                {
                    (
                        "reconciled",
                        b.imported_by,
                        Some(rec_by),
                        obj.get("reconciled_at").cloned(),
                    )
                } else {
                    downgraded_opening_batches += 1;
                    ("draft", importing_user_id, None, Some(Value::Null))
                }
            } else {
                (
                    b.status.as_str(),
                    imported_by,
                    reconciled_by,
                    obj.get("reconciled_at").cloned(),
                )
            };
        obj.insert("status".into(), Value::String(status.to_owned()));
        set_uuid(obj, "imported_by", final_imported_by);
        set_opt_uuid(obj, "reconciled_by", final_reconciled_by);
        if let Some(rec_at_val) = final_reconciled_at {
            obj.insert("reconciled_at".into(), rec_at_val);
        }
        Ok(())
    })?;
    if downgraded_opening_batches > 0 {
        warnings.push(format!(
            "Reset {downgraded_opening_batches} reconciled opening balance batch(es) to draft because the original four-eyes actors are unavailable; review and reconcile again."
        ));
    }

    let emp_work_schedule_rows = build_rows(&backup.employee_work_schedules, |obj, ws| {
        set_uuid(obj, "id", r(ws.id, "employee_work_schedules.id")?);
        set_uuid(
            obj,
            "employee_id",
            r(ws.employee_id, "employee_work_schedules.employee_id")?,
        );
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(
            obj,
            "shift_template_id",
            ro(
                ws.shift_template_id,
                "employee_work_schedules.shift_template_id",
            )?,
        );
        set_opt_uuid(obj, "created_by", valid_user(ws.created_by));
        Ok(())
    })?;
    let emp_off_day_rows = build_rows(&backup.employee_shift_off_days, |obj, sd| {
        set_uuid(obj, "id", r(sd.id, "employee_shift_off_days.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(sd.employee_id, "employee_shift_off_days.employee_id")?,
        );
        set_opt_uuid(obj, "created_by", valid_user(sd.created_by));
        Ok(())
    })?;
    let emp_dated_shift_rows = build_rows(&backup.employee_dated_shifts, |obj, ds| {
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(ds.employee_id, "employee_dated_shifts.employee_id")?,
        );
        set_opt_uuid(
            obj,
            "shift_template_id",
            ro(
                ds.shift_template_id,
                "employee_dated_shifts.shift_template_id",
            )?,
        );
        set_opt_uuid(obj, "created_by", valid_user(ds.created_by));
        Ok(())
    })?;
    let merit_entry_rows = build_rows(&backup.merit_entries, |obj, me| {
        set_uuid(obj, "id", r(me.id, "merit_entries.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(me.employee_id, "merit_entries.employee_id")?,
        );
        set_uuid(obj, "item_id", r(me.item_id, "merit_entries.item_id")?);
        set_opt_uuid(obj, "recorded_by", valid_user(me.recorded_by));
        Ok(())
    })?;
    let company_network_rows = build_rows(&backup.company_networks, |obj, cn| {
        set_uuid(obj, "id", r(cn.id, "company_networks.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(obj, "approved_by", valid_user(cn.approved_by));
        Ok(())
    })?;
    let user_group_rows = build_rows(&backup.user_groups, |obj, ug| {
        set_uuid(obj, "id", r(ug.id, "user_groups.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_opt_uuid(obj, "created_by", valid_user(ug.created_by));
        set_opt_uuid(obj, "updated_by", valid_user(ug.updated_by));
        Ok(())
    })?;

    let mut skipped_platform_group_perms = 0usize;
    let mut user_group_perm_rows = Vec::with_capacity(backup.user_group_permissions.len());
    for ugp in &backup.user_group_permissions {
        if matches!(
            ugp.permission.as_str(),
            "manage_companies" | "manage_platform_settings" | "manage_backups" | "manage_users"
        ) {
            skipped_platform_group_perms += 1;
            continue;
        }
        let mut obj = to_obj(ugp)?;
        set_uuid(
            &mut obj,
            "group_id",
            r(ugp.group_id, "user_group_permissions.group_id")?,
        );
        set_opt_uuid(&mut obj, "granted_by", valid_user(ugp.granted_by));
        user_group_perm_rows.push(Value::Object(obj));
    }
    let restored_group_perms = user_group_perm_rows.len();
    if skipped_platform_group_perms > 0 {
        warnings.push(format!(
            "Skipped {skipped_platform_group_perms} platform-only permission assignment(s) inside user groups."
        ));
    }

    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "holiday_exceptions",
        COLS_HOLIDAY_EXCEPTIONS,
        &holiday_exception_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_tp1_claims",
        COLS_EMPLOYEE_TP1_CLAIMS,
        &tp1_claim_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_cp38_directives",
        COLS_EMPLOYEE_CP38_DIRECTIVES,
        &cp38_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "payroll_opening_balance_batches",
        COLS_OPENING_BALANCE_BATCHES,
        &opening_batch_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_opening_balances",
        COLS_EMPLOYEE_OPENING_BALANCES,
        &employee_opening_balance_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "shift_templates",
        COLS_SHIFT_TEMPLATES,
        &shift_template_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_work_schedules",
        COLS_EMPLOYEE_WORK_SCHEDULES,
        &emp_work_schedule_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_shift_off_days",
        COLS_EMPLOYEE_SHIFT_OFF_DAYS,
        &emp_off_day_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_dated_shifts",
        COLS_EMPLOYEE_DATED_SHIFTS,
        &emp_dated_shift_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "merit_items", COLS_MERIT_ITEMS, &merit_item_rows)
        .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "merit_entries",
        COLS_MERIT_ENTRIES,
        &merit_entry_rows,
    )
    .await?;
    backup_repo::set_merit_items_inactive(&mut *tx, &deactivated_merit_items).await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "company_networks",
        COLS_COMPANY_NETWORKS,
        &company_network_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "user_groups", COLS_USER_GROUPS, &user_group_rows)
        .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "user_group_permissions",
        COLS_USER_GROUP_PERMISSIONS,
        &user_group_perm_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "working_day_config",
        COLS_WORKING_DAY_CONFIG,
        &working_day_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "email_templates",
        COLS_EMAIL_TEMPLATES,
        &email_template_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "company_settings",
        COLS_COMPANY_SETTINGS,
        &company_setting_rows,
    )
    .await?;

    let approval_rule_rows = build_rows(&backup.approval_rules, |obj, ar| {
        set_uuid(obj, "id", r(ar.id, "approval_rules.id")?);
        set_uuid(obj, "company_id", new_company_id);
        let req_levels = ar.required_levels.clamp(1, 2);
        obj.insert("required_levels".into(), Value::from(req_levels));
        let esc_role = sanitize_escalation_role(ar.escalate_role.as_deref());
        if req_levels == 2 && esc_role.is_none() {
            obj.insert("escalate_role".into(), Value::String("hr_manager".into()));
        } else {
            obj.insert(
                "escalate_role".into(),
                esc_role.map_or(Value::Null, Value::String),
            );
        }
        set_opt_uuid(obj, "created_by", valid_user(ar.created_by));
        Ok(())
    })?;

    let mut skipped_delegations = 0usize;
    let mut approval_delegation_rows = Vec::with_capacity(backup.approval_delegations.len());
    for ad in &backup.approval_delegations {
        if !valid_users.contains(&ad.delegator_user_id)
            || !valid_users.contains(&ad.delegate_user_id)
            || ad.delegator_user_id == ad.delegate_user_id
            || ad.ends_at < ad.starts_at
        {
            skipped_delegations += 1;
            continue;
        }
        let mut obj = to_obj(ad)?;
        set_uuid(&mut obj, "id", r(ad.id, "approval_delegations.id")?);
        set_uuid(&mut obj, "company_id", new_company_id);
        set_opt_uuid(&mut obj, "created_by", valid_user(ad.created_by));
        approval_delegation_rows.push(Value::Object(obj));
    }
    let restored_delegations = approval_delegation_rows.len();
    if skipped_delegations > 0 {
        warnings.push(format!(
            "Skipped {skipped_delegations} approval delegation(s) because the delegator or delegate user is inactive or missing in this company."
        ));
    }

    let change_request_rows = build_rows(&backup.employee_change_requests, |obj, cr| {
        set_uuid(obj, "id", r(cr.id, "employee_change_requests.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "employee_id",
            r(cr.employee_id, "employee_change_requests.employee_id")?,
        );
        set_uuid(
            obj,
            "requested_by",
            valid_user(Some(cr.requested_by)).unwrap_or(importing_user_id),
        );
        set_opt_uuid(obj, "reviewed_by", valid_user(cr.reviewed_by));
        Ok(())
    })?;

    let shift_swap_rows = build_rows(&backup.shift_swaps, |obj, ss| {
        set_uuid(obj, "id", r(ss.id, "shift_swaps.id")?);
        set_uuid(obj, "company_id", new_company_id);
        set_uuid(
            obj,
            "requester_employee_id",
            r(
                ss.requester_employee_id,
                "shift_swaps.requester_employee_id",
            )?,
        );
        set_uuid(
            obj,
            "target_employee_id",
            r(ss.target_employee_id, "shift_swaps.target_employee_id")?,
        );
        set_opt_uuid(obj, "peer_responded_by", valid_user(ss.peer_responded_by));
        set_opt_uuid(obj, "reviewed_by", valid_user(ss.reviewed_by));
        set_opt_uuid(obj, "created_by", valid_user(ss.created_by));
        Ok(())
    })?;

    let mut seen_anomaly_pairs: HashSet<(Uuid, Uuid)> = HashSet::new();
    let mut anomaly_dismissal_rows = Vec::with_capacity(backup.attendance_anomaly_dismissals.len());
    for d in &backup.attendance_anomaly_dismissals {
        let emp_a = r(
            d.employee_a_id,
            "attendance_anomaly_dismissals.employee_a_id",
        )?;
        let emp_b = r(
            d.employee_b_id,
            "attendance_anomaly_dismissals.employee_b_id",
        )?;
        if emp_a == emp_b {
            continue;
        }
        let pair = if emp_a < emp_b {
            (emp_a, emp_b)
        } else {
            (emp_b, emp_a)
        };
        if !seen_anomaly_pairs.insert(pair) {
            continue;
        }
        let mut obj = to_obj(d)?;
        set_uuid(&mut obj, "id", r(d.id, "attendance_anomaly_dismissals.id")?);
        set_uuid(&mut obj, "company_id", new_company_id);
        set_uuid(&mut obj, "employee_a_id", pair.0);
        set_uuid(&mut obj, "employee_b_id", pair.1);
        set_uuid(
            &mut obj,
            "dismissed_by",
            valid_user(Some(d.dismissed_by)).unwrap_or(importing_user_id),
        );
        anomaly_dismissal_rows.push(Value::Object(obj));
    }
    let restored_anomaly_dismissals = anomaly_dismissal_rows.len();

    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "approval_rules",
        COLS_APPROVAL_RULES,
        &approval_rule_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "approval_delegations",
        COLS_APPROVAL_DELEGATIONS,
        &approval_delegation_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "employee_change_requests",
        COLS_EMPLOYEE_CHANGE_REQUESTS,
        &change_request_rows,
    )
    .await?;
    backup_repo::bulk_insert_jsonb(&mut tx, "shift_swaps", COLS_SHIFT_SWAPS, &shift_swap_rows)
        .await?;
    backup_repo::bulk_insert_jsonb(
        &mut tx,
        "attendance_anomaly_dismissals",
        COLS_ATTENDANCE_ANOMALY_DISMISSALS,
        &anomaly_dismissal_rows,
    )
    .await?;

    let is_legacy_archive = backup.metadata.format_version != "1.2";
    if backup.company_work_schedules.is_empty() {
        let override_note = if is_legacy_archive {
            " A backup does not carry per-employee shift overrides."
        } else {
            ""
        };
        warnings.push(format!(
            "This backup carries no work schedule, so the restored company keeps or receives the default 09:00-18:00 shift, 15-minute grace, 4.0 half-day hours and {}. Attendance day bucketing, lateness and half-day classification all follow it, so check Settings before the first attendance day.{override_note}",
            timezone::DEFAULT_TIMEZONE
        ));
    } else {
        backup_repo::delete_company_work_schedules(&mut *tx, new_company_id).await?;
        backup_repo::bulk_insert_jsonb(
            &mut tx,
            "company_work_schedules",
            COLS_COMPANY_WORK_SCHEDULES,
            &company_work_schedule_rows,
        )
        .await?;
        if is_legacy_archive {
            warnings.push(
                "A backup does not carry per-employee shift overrides; check employee schedules if any overrides existed."
                    .to_owned(),
            );
        }
    }

    if backup.company_locations.is_empty() {
        if is_overwrite {
            warnings.push(format!(
                "This backup carries no geofence locations, so \"{new_company_name}\" keeps the ones it already had."
            ));
        }
    } else {
        backup_repo::delete_company_locations(&mut *tx, new_company_id).await?;
        backup_repo::bulk_insert_jsonb(
            &mut tx,
            "company_locations",
            COLS_COMPANY_LOCATIONS,
            &company_location_rows,
        )
        .await?;
    }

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
        && !backup.company_networks.iter().any(|cn| cn.is_active)
    {
        warnings.push(format!(
            "Attendance network binding is set to \"{mode}\", but this backup contains no active approved office networks; nothing will be enforced until a network is added."
        ));
    }
    if let Some(mode) = backup.company.attendance_device_mode.as_deref()
        && matches!(mode, "warn" | "enforce")
    {
        warnings.push(format!(
            "Attendance device binding is set to \"{mode}\", but enrolled employee devices are excluded from backups; employees must re-enroll or an administrator must temporarily relax device binding."
        ));
    }

    companies::provision_defaults(&mut *tx, new_company_id, Some(importing_user_id)).await?;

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

    if let Some(fence) = lease_fence {
        fence.verify_in_tx(&mut tx).await?;
    }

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
            if let Ok(path) = upload_path::stored_path(stored_name)
                && let Ok(confined) = upload_path::confine_existing_file(&path)
            {
                let _ = tokio::fs::remove_file(&confined).await;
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
            && let Ok(confined) = upload_path::confine_existing_file(&path)
        {
            let _ = tokio::fs::remove_file(&confined).await;
        }
    }
    if pending_runs_reset > 0 {
        warnings.push(format!(
            "Reset {pending_runs_reset} pending-approval payroll run(s) back to processed; submit them for fresh approval before marking approved."
        ));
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
    records_imported.insert("code_items".into(), backup.code_items.len());
    records_imported.insert("pay_components".into(), backup.pay_components.len());
    records_imported.insert(
        "employee_tp1_claims".into(),
        backup.employee_tp1_claims.len(),
    );
    records_imported.insert(
        "employee_cp38_directives".into(),
        backup.employee_cp38_directives.len(),
    );
    records_imported.insert(
        "payroll_opening_balance_batches".into(),
        backup.payroll_opening_balance_batches.len(),
    );
    records_imported.insert(
        "employee_opening_balances".into(),
        backup.employee_opening_balances.len(),
    );
    records_imported.insert("shift_templates".into(), backup.shift_templates.len());
    records_imported.insert(
        "employee_work_schedules".into(),
        backup.employee_work_schedules.len(),
    );
    records_imported.insert(
        "employee_shift_off_days".into(),
        backup.employee_shift_off_days.len(),
    );
    records_imported.insert(
        "employee_dated_shifts".into(),
        backup.employee_dated_shifts.len(),
    );
    records_imported.insert("holiday_exceptions".into(), backup.holiday_exceptions.len());
    records_imported.insert("merit_items".into(), backup.merit_items.len());
    records_imported.insert("merit_entries".into(), backup.merit_entries.len());
    records_imported.insert("company_networks".into(), backup.company_networks.len());
    records_imported.insert("user_groups".into(), backup.user_groups.len());
    records_imported.insert("user_group_permissions".into(), restored_group_perms);
    records_imported.insert("approval_rules".into(), backup.approval_rules.len());
    records_imported.insert("approval_delegations".into(), restored_delegations);
    records_imported.insert(
        "employee_change_requests".into(),
        backup.employee_change_requests.len(),
    );
    records_imported.insert("shift_swaps".into(), backup.shift_swaps.len());
    records_imported.insert(
        "attendance_anomaly_dismissals".into(),
        restored_anomaly_dismissals,
    );
    records_imported.insert("employee_logins_deactivated".into(), deactivated.len());

    Ok(ImportResult {
        new_company_id,
        new_company_name,
        is_overwrite,
        records_imported,
        warnings,
    })
}
