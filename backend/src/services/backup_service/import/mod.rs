mod restore;
#[cfg(test)]
mod tests;
mod validate;

use std::collections::{HashMap, HashSet};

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
    mut backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    importing_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
    exclude_job_id: Option<Uuid>,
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
    for ci in &backup.code_items {
        remap.insert(ci.id, Uuid::now_v7());
    }
    for pc in &backup.pay_components {
        remap.insert(pc.id, Uuid::now_v7());
    }
    for tp1 in &backup.employee_tp1_claims {
        remap.insert(tp1.id, Uuid::now_v7());
    }
    for cp38 in &backup.employee_cp38_directives {
        remap.insert(cp38.id, Uuid::now_v7());
    }
    for obb in &backup.payroll_opening_balance_batches {
        remap.insert(obb.id, Uuid::now_v7());
    }
    for ob in &backup.employee_opening_balances {
        remap.insert(ob.id, Uuid::now_v7());
    }
    for st in &backup.shift_templates {
        remap.insert(st.id, Uuid::now_v7());
    }
    for ws in &backup.employee_work_schedules {
        remap.insert(ws.id, Uuid::now_v7());
    }
    for sd in &backup.employee_shift_off_days {
        remap.insert(sd.id, Uuid::now_v7());
    }
    for he in &backup.holiday_exceptions {
        remap.insert(he.id, Uuid::now_v7());
    }
    for mi in &backup.merit_items {
        remap.insert(mi.id, Uuid::now_v7());
    }
    for me in &backup.merit_entries {
        remap.insert(me.id, Uuid::now_v7());
    }
    for cn in &backup.company_networks {
        remap.insert(cn.id, Uuid::now_v7());
    }
    for ug in &backup.user_groups {
        remap.insert(ug.id, Uuid::now_v7());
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

    let mut tx = pool.begin().await?;
    let mut accounts_created = 0usize;
    let mut accounts_linked = 0usize;
    let mut deleted_accounts_skipped = 0usize;
    let mut conflicting_accounts_skipped = 0usize;
    let now = OffsetDateTime::now_utc();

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

    for ci in &backup.code_items {
        backup_repo::insert_code_item(&mut *tx, r(ci.id, "code_items.id")?, new_company_id, ci)
            .await?;
    }
    for pc in &backup.pay_components {
        backup_repo::insert_pay_component(
            &mut *tx,
            r(pc.id, "pay_components.id")?,
            new_company_id,
            pc,
        )
        .await?;
    }
    for a in &backup.employee_allowances {
        backup_repo::insert_employee_allowance(
            &mut *tx,
            r(a.id, "employee_allowances.id")?,
            r(a.employee_id, "employee_allowances.employee_id")?,
            new_company_id,
            ro(a.pay_component_id, "employee_allowances.pay_component_id")?,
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
            carry_forward_expires_at: lb.carry_forward_expires_at,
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
    let mut pending_runs_reset: usize = 0;
    for pr in &backup.payroll_runs {
        let (restored_status, processed_by) = if pr.status == "pending_approval" {
            pending_runs_reset += 1;
            ("processed", Some(importing_user_id))
        } else {
            (pr.status.as_str(), None)
        };
        backup_repo::insert_payroll_run(
            &mut *tx,
            r(pr.id, "payroll_runs.id")?,
            new_company_id,
            r(pr.payroll_group_id, "payroll_runs.payroll_group_id")?,
            restored_status,
            processed_by,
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
            ro(
                pid.pay_component_id,
                "payroll_item_details.pay_component_id",
            )?,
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
            ro(pe.pay_component_id, "payroll_entries.pay_component_id")?,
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
    let actor_id_list: Vec<Uuid> = actor_ids.into_iter().collect();
    let valid_users = backup_repo::existing_user_ids(&mut *tx, &actor_id_list).await?;
    let valid_user = |u: Option<Uuid>| u.filter(|id| valid_users.contains(id));

    for he in &backup.holiday_exceptions {
        backup_repo::insert_holiday_exception(
            &mut *tx,
            r(he.id, "holiday_exceptions.id")?,
            new_company_id,
            r(he.holiday_id, "holiday_exceptions.holiday_id")?,
            valid_user(he.created_by),
            he,
        )
        .await?;
    }
    for c in &backup.employee_tp1_claims {
        backup_repo::insert_employee_tp1_claim(
            &mut *tx,
            r(c.id, "employee_tp1_claims.id")?,
            new_company_id,
            r(c.employee_id, "employee_tp1_claims.employee_id")?,
            valid_user(c.created_by),
            c,
        )
        .await?;
    }
    for d in &backup.employee_cp38_directives {
        backup_repo::insert_employee_cp38_directive(
            &mut *tx,
            r(d.id, "employee_cp38_directives.id")?,
            new_company_id,
            r(d.employee_id, "employee_cp38_directives.employee_id")?,
            valid_user(d.created_by),
            d,
        )
        .await?;
    }
    let mut downgraded_opening_batches = 0usize;
    for b in &backup.payroll_opening_balance_batches {
        let imported_by = if valid_users.contains(&b.imported_by) {
            b.imported_by
        } else {
            importing_user_id
        };
        let reconciled_by = valid_user(b.reconciled_by).filter(|id| *id != imported_by);
        let (status, final_imported_by, final_reconciled_by, final_reconciled_at) =
            if b.status == "reconciled" {
                if let (Some(rec_by), Some(rec_at)) = (reconciled_by, b.reconciled_at)
                    && valid_users.contains(&b.imported_by)
                {
                    ("reconciled", b.imported_by, Some(rec_by), Some(rec_at))
                } else {
                    downgraded_opening_batches += 1;
                    ("draft", importing_user_id, None, None)
                }
            } else {
                (
                    b.status.as_str(),
                    imported_by,
                    reconciled_by,
                    b.reconciled_at,
                )
            };
        backup_repo::insert_opening_balance_batch(
            &mut *tx,
            r(b.id, "payroll_opening_balance_batches.id")?,
            new_company_id,
            status,
            final_imported_by,
            final_reconciled_by,
            final_reconciled_at,
            b,
        )
        .await?;
    }
    if downgraded_opening_batches > 0 {
        warnings.push(format!(
            "Reset {downgraded_opening_batches} reconciled opening balance batch(es) to draft because the original four-eyes actors are unavailable; review and reconcile again."
        ));
    }
    for ob in &backup.employee_opening_balances {
        backup_repo::insert_employee_opening_balance(
            &mut *tx,
            r(ob.id, "employee_opening_balances.id")?,
            r(ob.batch_id, "employee_opening_balances.batch_id")?,
            new_company_id,
            r(ob.employee_id, "employee_opening_balances.employee_id")?,
            ob,
        )
        .await?;
    }
    for st in &backup.shift_templates {
        backup_repo::insert_shift_template(
            &mut *tx,
            r(st.id, "shift_templates.id")?,
            new_company_id,
            st,
        )
        .await?;
    }
    for ws in &backup.employee_work_schedules {
        backup_repo::insert_employee_work_schedule(
            &mut *tx,
            r(ws.id, "employee_work_schedules.id")?,
            r(ws.employee_id, "employee_work_schedules.employee_id")?,
            new_company_id,
            ro(
                ws.shift_template_id,
                "employee_work_schedules.shift_template_id",
            )?,
            valid_user(ws.created_by),
            ws,
        )
        .await?;
    }
    for sd in &backup.employee_shift_off_days {
        backup_repo::insert_employee_shift_off_day(
            &mut *tx,
            r(sd.id, "employee_shift_off_days.id")?,
            new_company_id,
            r(sd.employee_id, "employee_shift_off_days.employee_id")?,
            valid_user(sd.created_by),
            sd,
        )
        .await?;
    }
    for ds in &backup.employee_dated_shifts {
        backup_repo::insert_employee_dated_shift(
            &mut *tx,
            new_company_id,
            r(ds.employee_id, "employee_dated_shifts.employee_id")?,
            ro(
                ds.shift_template_id,
                "employee_dated_shifts.shift_template_id",
            )?,
            valid_user(ds.created_by),
            ds,
        )
        .await?;
    }
    let mut deactivated_merit_items = Vec::new();
    for mi in &backup.merit_items {
        let new_id = r(mi.id, "merit_items.id")?;
        if !mi.is_active {
            deactivated_merit_items.push(new_id);
        }
        backup_repo::insert_merit_item(&mut *tx, new_id, new_company_id, true, mi).await?;
    }
    for me in &backup.merit_entries {
        backup_repo::insert_merit_entry(
            &mut *tx,
            r(me.id, "merit_entries.id")?,
            new_company_id,
            r(me.employee_id, "merit_entries.employee_id")?,
            r(me.item_id, "merit_entries.item_id")?,
            valid_user(me.recorded_by),
            me,
        )
        .await?;
    }
    for inactive_item_id in deactivated_merit_items {
        backup_repo::set_merit_item_active(&mut *tx, inactive_item_id, false).await?;
    }
    for cn in &backup.company_networks {
        backup_repo::insert_company_network(
            &mut *tx,
            r(cn.id, "company_networks.id")?,
            new_company_id,
            valid_user(cn.approved_by),
            cn,
        )
        .await?;
    }
    for ug in &backup.user_groups {
        backup_repo::insert_user_group(
            &mut *tx,
            r(ug.id, "user_groups.id")?,
            new_company_id,
            valid_user(ug.created_by),
            valid_user(ug.updated_by),
            ug,
        )
        .await?;
    }
    let mut skipped_platform_group_perms = 0usize;
    let mut restored_group_perms = 0usize;
    for ugp in &backup.user_group_permissions {
        if matches!(
            ugp.permission.as_str(),
            "manage_companies" | "manage_platform_settings" | "manage_backups" | "manage_users"
        ) {
            skipped_platform_group_perms += 1;
            continue;
        }
        backup_repo::insert_user_group_permission(
            &mut *tx,
            r(ugp.group_id, "user_group_permissions.group_id")?,
            valid_user(ugp.granted_by),
            ugp,
        )
        .await?;
        restored_group_perms += 1;
    }
    if skipped_platform_group_perms > 0 {
        warnings.push(format!(
            "Skipped {skipped_platform_group_perms} platform-only permission assignment(s) inside user groups."
        ));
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
        for ws in &backup.company_work_schedules {
            backup_repo::insert_company_work_schedule(
                &mut *tx,
                r(ws.id, "company_work_schedules.id")?,
                new_company_id,
                ws,
            )
            .await?;
        }
        if is_legacy_archive {
            warnings.push(
                "A backup does not carry per-employee shift overrides; check employee schedules if any overrides existed."
                    .to_owned(),
            );
        }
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
    records_imported.insert("employee_logins_deactivated".into(), deactivated.len());

    Ok(ImportResult {
        new_company_id,
        new_company_name,
        is_overwrite,
        records_imported,
        warnings,
    })
}
