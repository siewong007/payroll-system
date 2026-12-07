use std::collections::HashMap;

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::files;
use crate::core::error::{AppError, AppResult};
use crate::models::backup::{BackupMetadata, CompanyBackup};
use crate::repositories::backup as backup_repo;

pub async fn export_company(pool: &PgPool, company_id: Uuid) -> AppResult<CompanyBackup> {
    // One snapshot for the whole archive (plan item 27): 24 independent reads
    // at READ COMMITTED meant a run committing mid-export produced orphan
    // payslips — items whose run row was read before it existed. REPEATABLE
    // READ gives every read the same snapshot; READ ONLY because the export
    // never writes and the planner can then skip some overhead.
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;

    let company = backup_repo::company(&mut *tx, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;

    let payroll_groups = backup_repo::payroll_groups(&mut *tx, company_id).await?;
    let employees = backup_repo::employees(&mut *tx, company_id).await?;
    let employee_allowances = backup_repo::employee_allowances(&mut *tx, company_id).await?;
    let salary_history = backup_repo::salary_history(&mut *tx, company_id).await?;
    let tp3_records = backup_repo::tp3_records(&mut *tx, company_id).await?;
    let leave_types = backup_repo::leave_types(&mut *tx, company_id).await?;
    let leave_balances = backup_repo::leave_balances(&mut *tx, company_id).await?;
    let leave_requests = backup_repo::leave_requests(&mut *tx, company_id).await?;
    let claims = backup_repo::claims(&mut *tx, company_id).await?;
    let overtime_applications = backup_repo::overtime_applications(&mut *tx, company_id).await?;

    let payroll_runs = backup_repo::payroll_runs(&mut *tx, company_id).await?;
    let payroll_items = backup_repo::payroll_items(&mut *tx, company_id).await?;
    let payroll_item_details = backup_repo::payroll_item_details(&mut *tx, company_id).await?;
    let payroll_entries = backup_repo::payroll_entries(&mut *tx, company_id).await?;
    let document_categories = backup_repo::document_categories(&mut *tx, company_id).await?;
    let documents = backup_repo::documents(&mut *tx, company_id).await?;
    let teams = backup_repo::teams(&mut *tx, company_id).await?;
    let team_members = backup_repo::team_members(&mut *tx, company_id).await?;
    let holidays = backup_repo::holidays(&mut *tx, company_id).await?;
    let working_day_config = backup_repo::working_day_config(&mut *tx, company_id).await?;
    let email_templates = backup_repo::email_templates(&mut *tx, company_id).await?;
    let company_settings = backup_repo::company_settings(&mut *tx, company_id).await?;
    let company_work_schedules = backup_repo::company_work_schedules(&mut *tx, company_id).await?;
    let company_locations = backup_repo::company_locations(&mut *tx, company_id).await?;
    let code_items = backup_repo::code_items(&mut *tx, company_id).await?;
    let pay_components = backup_repo::pay_components(&mut *tx, company_id).await?;
    let employee_tp1_claims = backup_repo::employee_tp1_claims(&mut *tx, company_id).await?;
    let employee_cp38_directives =
        backup_repo::employee_cp38_directives(&mut *tx, company_id).await?;
    let payroll_opening_balance_batches =
        backup_repo::payroll_opening_balance_batches(&mut *tx, company_id).await?;
    let employee_opening_balances =
        backup_repo::employee_opening_balances(&mut *tx, company_id).await?;
    let shift_templates = backup_repo::shift_templates(&mut *tx, company_id).await?;
    let employee_work_schedules =
        backup_repo::employee_work_schedules(&mut *tx, company_id).await?;
    let employee_shift_off_days =
        backup_repo::employee_shift_off_days(&mut *tx, company_id).await?;
    let employee_dated_shifts = backup_repo::employee_dated_shifts(&mut *tx, company_id).await?;
    let holiday_exceptions = backup_repo::holiday_exceptions(&mut *tx, company_id).await?;
    let merit_items = backup_repo::merit_items(&mut *tx, company_id).await?;
    let merit_entries = backup_repo::merit_entries(&mut *tx, company_id).await?;
    let company_networks = backup_repo::company_networks(&mut *tx, company_id).await?;
    let user_groups = backup_repo::user_groups(&mut *tx, company_id).await?;
    let user_group_permissions = backup_repo::user_group_permissions(&mut *tx, company_id).await?;
    let approval_rules = backup_repo::approval_rules(&mut *tx, company_id).await?;
    let approval_delegations = backup_repo::approval_delegations(&mut *tx, company_id).await?;
    let employee_change_requests =
        backup_repo::employee_change_requests(&mut *tx, company_id).await?;
    let shift_swaps = backup_repo::shift_swaps(&mut *tx, company_id).await?;
    let attendance_anomaly_dismissals =
        backup_repo::attendance_anomaly_dismissals(&mut *tx, company_id).await?;

    tx.commit().await?;

    let mut record_counts = HashMap::new();
    record_counts.insert("payroll_groups".into(), payroll_groups.len());
    record_counts.insert("employees".into(), employees.len());
    record_counts.insert("employee_allowances".into(), employee_allowances.len());
    record_counts.insert("salary_history".into(), salary_history.len());
    record_counts.insert("tp3_records".into(), tp3_records.len());
    record_counts.insert("leave_types".into(), leave_types.len());
    record_counts.insert("leave_balances".into(), leave_balances.len());
    record_counts.insert("leave_requests".into(), leave_requests.len());
    record_counts.insert("claims".into(), claims.len());
    record_counts.insert("overtime_applications".into(), overtime_applications.len());
    record_counts.insert("payroll_runs".into(), payroll_runs.len());
    record_counts.insert("payroll_items".into(), payroll_items.len());
    record_counts.insert("payroll_item_details".into(), payroll_item_details.len());
    record_counts.insert("payroll_entries".into(), payroll_entries.len());
    record_counts.insert("document_categories".into(), document_categories.len());
    record_counts.insert("documents".into(), documents.len());
    record_counts.insert("teams".into(), teams.len());
    record_counts.insert("team_members".into(), team_members.len());
    record_counts.insert("holidays".into(), holidays.len());
    record_counts.insert("working_day_config".into(), working_day_config.len());
    record_counts.insert("email_templates".into(), email_templates.len());
    record_counts.insert("company_settings".into(), company_settings.len());
    record_counts.insert(
        "company_work_schedules".into(),
        company_work_schedules.len(),
    );
    record_counts.insert("company_locations".into(), company_locations.len());
    record_counts.insert("code_items".into(), code_items.len());
    record_counts.insert("pay_components".into(), pay_components.len());
    record_counts.insert("employee_tp1_claims".into(), employee_tp1_claims.len());
    record_counts.insert(
        "employee_cp38_directives".into(),
        employee_cp38_directives.len(),
    );
    record_counts.insert(
        "payroll_opening_balance_batches".into(),
        payroll_opening_balance_batches.len(),
    );
    record_counts.insert(
        "employee_opening_balances".into(),
        employee_opening_balances.len(),
    );
    record_counts.insert("shift_templates".into(), shift_templates.len());
    record_counts.insert(
        "employee_work_schedules".into(),
        employee_work_schedules.len(),
    );
    record_counts.insert(
        "employee_shift_off_days".into(),
        employee_shift_off_days.len(),
    );
    record_counts.insert("employee_dated_shifts".into(), employee_dated_shifts.len());
    record_counts.insert("holiday_exceptions".into(), holiday_exceptions.len());
    record_counts.insert("merit_items".into(), merit_items.len());
    record_counts.insert("merit_entries".into(), merit_entries.len());
    record_counts.insert("company_networks".into(), company_networks.len());
    record_counts.insert("user_groups".into(), user_groups.len());
    record_counts.insert(
        "user_group_permissions".into(),
        user_group_permissions.len(),
    );
    record_counts.insert("approval_rules".into(), approval_rules.len());
    record_counts.insert("approval_delegations".into(), approval_delegations.len());
    record_counts.insert(
        "employee_change_requests".into(),
        employee_change_requests.len(),
    );
    record_counts.insert("shift_swaps".into(), shift_swaps.len());
    record_counts.insert(
        "attendance_anomaly_dismissals".into(),
        attendance_anomaly_dismissals.len(),
    );

    let (files, export_warnings) = files::collect_backup_files_for_company(
        pool,
        company_id,
        company.logo_url.as_ref(),
        &documents,
        &leave_requests,
        &claims,
    )
    .await?;

    // 1.2 adds TP1/CP38/opening balances, hospitality shift templates/rosters/off-days,
    // recurring holiday exceptions, merit catalog/entries, office networks, and permission groups.
    let metadata = BackupMetadata {
        format_version: "1.2".into(),
        exported_at: OffsetDateTime::now_utc(),
        source_company_id: company_id,
        source_company_name: company.name.clone(),
        record_counts,
        export_warnings,
    };

    Ok(CompanyBackup {
        metadata,
        company,
        payroll_groups,
        employees,
        employee_allowances,
        salary_history,
        tp3_records,
        leave_types,
        leave_balances,
        leave_requests,
        claims,
        overtime_applications,
        payroll_runs,
        payroll_items,
        payroll_item_details,
        payroll_entries,
        document_categories,
        documents,
        teams,
        team_members,
        holidays,
        working_day_config,
        email_templates,
        company_settings,
        company_work_schedules,
        company_locations,
        code_items,
        pay_components,
        employee_tp1_claims,
        employee_cp38_directives,
        payroll_opening_balance_batches,
        employee_opening_balances,
        shift_templates,
        employee_work_schedules,
        employee_shift_off_days,
        employee_dated_shifts,
        holiday_exceptions,
        merit_items,
        merit_entries,
        company_networks,
        user_groups,
        user_group_permissions,
        approval_rules,
        approval_delegations,
        employee_change_requests,
        shift_swaps,
        attendance_anomaly_dismissals,
        files,
    })
}
