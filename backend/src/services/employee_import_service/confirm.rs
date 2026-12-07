use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use sqlx::{Executor, PgPool};

const IMPORT_CREDENTIALS_TTL: Duration = Duration::from_secs(600);

#[derive(Clone)]
struct ImportCredentialRow {
    employee_number: String,
    full_name: String,
    email: String,
    temporary_password: String,
}

struct CachedImportCredentials {
    company_id: Uuid,
    expires_at: Instant,
    rows: Vec<ImportCredentialRow>,
}

static IMPORT_CREDENTIALS_CACHE: LazyLock<Mutex<HashMap<Uuid, CachedImportCredentials>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sweep_expired_credentials(map: &mut HashMap<Uuid, CachedImportCredentials>, now: Instant) {
    map.retain(|_, entry| entry.expires_at > now);
}

fn cache_import_credentials(job_id: Uuid, company_id: Uuid, rows: Vec<ImportCredentialRow>) {
    if rows.is_empty() {
        return;
    }
    let now = Instant::now();
    if let Ok(mut guard) = IMPORT_CREDENTIALS_CACHE.lock() {
        sweep_expired_credentials(&mut guard, now);
        guard.insert(
            job_id,
            CachedImportCredentials {
                company_id,
                expires_at: now + IMPORT_CREDENTIALS_TTL,
                rows,
            },
        );
    }
}

/// Claim and remove cached one-time temporary portal credentials generated
/// during an async employee import job.
pub fn take_import_credentials_csv(job_id: Uuid, company_id: Uuid) -> Option<String> {
    let now = Instant::now();
    let entry = {
        let mut guard = IMPORT_CREDENTIALS_CACHE.lock().ok()?;
        sweep_expired_credentials(&mut guard, now);
        match guard.get(&job_id) {
            Some(found) if found.company_id == company_id => guard.remove(&job_id)?,
            _ => return None,
        }
    };

    let mut wtr = csv::Writer::from_writer(Vec::new());
    let _ = wtr.write_record([
        "Employee Number",
        "Full Name",
        "Email",
        "Temporary Password",
    ]);
    for row in entry.rows {
        let emp_no = crate::services::csv_helpers::neutralize_formula(&row.employee_number);
        let name = crate::services::csv_helpers::neutralize_formula(&row.full_name);
        let email = crate::services::csv_helpers::neutralize_formula(&row.email);
        let pw = crate::services::csv_helpers::neutralize_formula(&row.temporary_password);
        let _ = wtr.write_record([emp_no, name, email, pw]);
    }
    wtr.into_inner()
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

/// One committed import row awaiting post-commit provisioning.
struct ProvisionRow {
    row_number: usize,
    employee_id: Uuid,
    employee_number: String,
    email: Option<String>,
    full_name: String,
    ic_number: Option<String>,
    date_joined: time::Date,
}
use uuid::Uuid;

// Per-row savepoint, issued as explicit SQL rather than via sqlx's nested
// `Transaction`. The nested-transaction API resolves through several traits
// depending on what is in scope, and getting it subtly wrong is silent: the
// savepoint is simply never created, the connection stays aborted after the
// first failing row, and the batch behaves exactly as it did before. Naming the
// statements makes that impossible to get wrong by accident.
//
// Issued through `Executor::execute` with a bare `&str`, which sqlx runs on the
// simple query protocol — the same call its own `PgTransactionManager` uses for
// SAVEPOINT/ROLLBACK. That protocol choice matters for the rollback: after a
// failed statement Postgres rejects extended-protocol Parse with 25P02, so an
// extended-protocol `ROLLBACK TO SAVEPOINT` could not clear the very state it
// exists to clear.
const SAVEPOINT_BATCH_BEGIN: &str = "SAVEPOINT import_batch";
const SAVEPOINT_BATCH_RELEASE: &str = "RELEASE SAVEPOINT import_batch";
const SAVEPOINT_BATCH_ROLLBACK: &str = "ROLLBACK TO SAVEPOINT import_batch";
const SAVEPOINT_BEGIN: &str = "SAVEPOINT import_row";
const SAVEPOINT_RELEASE: &str = "RELEASE SAVEPOINT import_row";
const SAVEPOINT_ROLLBACK: &str = "ROLLBACK TO SAVEPOINT import_row";

fn create_request_to_employee_json(
    id: Uuid,
    company_id: Uuid,
    created_by: Uuid,
    req: &CreateEmployeeRequest,
) -> serde_json::Value {
    use crate::core::datetime::format_ymd;
    let mut map = serde_json::Map::with_capacity(58);
    macro_rules! put {
        ($k:expr, $v:expr) => {
            map.insert($k.to_owned(), serde_json::json!($v));
        };
    }
    put!("id", id);
    put!("company_id", company_id);
    put!("employee_number", req.employee_number);
    put!("full_name", req.full_name);
    put!("ic_number", req.ic_number);
    put!("passport_number", req.passport_number);
    put!("date_of_birth", req.date_of_birth.map(format_ymd));
    put!("gender", req.gender);
    put!("nationality", req.nationality);
    put!("race", req.race);
    put!(
        "residency_status",
        req.residency_status.as_deref().unwrap_or("citizen")
    );
    put!("marital_status", req.marital_status);
    put!("email", req.email);
    put!("phone", req.phone);
    put!("address_line1", req.address_line1);
    put!("address_line2", req.address_line2);
    put!("city", req.city);
    put!("state", req.state);
    put!("postcode", req.postcode);
    put!("department", req.department);
    put!("designation", req.designation);
    put!("cost_centre", req.cost_centre);
    put!("branch", req.branch);
    put!(
        "employment_type",
        req.employment_type.as_deref().unwrap_or("permanent")
    );
    put!("date_joined", format_ymd(req.date_joined));
    put!("probation_start", req.probation_start.map(format_ymd));
    put!("probation_end", req.probation_end.map(format_ymd));
    put!("basic_salary", req.basic_salary);
    put!("hourly_rate", req.hourly_rate);
    put!("daily_rate", req.daily_rate);
    put!("bank_name", req.bank_name);
    put!("bank_account_number", req.bank_account_number);
    put!("bank_account_type", req.bank_account_type);
    put!("tax_identification_number", req.tax_identification_number);
    put!("epf_number", req.epf_number);
    put!("socso_number", req.socso_number);
    put!("eis_number", req.eis_number);
    put!("working_spouse", req.working_spouse);
    put!("num_children", req.num_children);
    put!("epf_category", req.epf_category);
    put!(
        "lindung_24h_opted_out",
        req.lindung_24h_opted_out.unwrap_or(false)
    );
    put!(
        "socso_prior_contributor",
        req.socso_prior_contributor.unwrap_or(false)
    );
    put!(
        "eis_prior_contributor",
        req.eis_prior_contributor.unwrap_or(false)
    );
    put!("is_tax_resident", req.is_tax_resident.unwrap_or(true));
    put!("is_disabled", req.is_disabled.unwrap_or(false));
    put!("spouse_disabled", req.spouse_disabled.unwrap_or(false));
    put!(
        "num_disabled_children",
        req.num_disabled_children.unwrap_or(0)
    );
    put!(
        "num_children_18_plus_edu",
        req.num_children_18_plus_edu.unwrap_or(0)
    );
    put!("bik_monthly_sen", req.bik_monthly_sen.unwrap_or(0));
    put!("vola_monthly_sen", req.vola_monthly_sen.unwrap_or(0));
    put!("is_muslim", req.is_muslim);
    put!("zakat_eligible", req.zakat_eligible);
    put!("zakat_monthly_amount", req.zakat_monthly_amount);
    put!("ptptn_monthly_amount", req.ptptn_monthly_amount);
    put!("tabung_haji_amount", req.tabung_haji_amount);
    put!("payroll_group_id", req.payroll_group_id);
    put!("salary_group", req.salary_group);
    put!("created_by", created_by);
    serde_json::Value::Object(map)
}

use super::values::{parse_bool, parse_date, parse_money_to_sen};
use crate::core::error::{AppError, AppResult};
use crate::models::employee::CreateEmployeeRequest;
use crate::models::employee_import::*;
use crate::repositories::{bulk_import_sessions, employees as employee_repo, salary_history};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{employee_service, portal_service};

fn row_to_create_request(row: &ImportRowRaw) -> CreateEmployeeRequest {
    CreateEmployeeRequest {
        employee_number: row.employee_number.clone().unwrap_or_default(),
        full_name: row.full_name.clone().unwrap_or_default(),
        ic_number: row.ic_number.clone(),
        passport_number: row.passport_number.clone(),
        date_of_birth: row.date_of_birth.as_ref().and_then(|s| parse_date(s).ok()),
        gender: row.gender.as_ref().map(|s| s.to_lowercase()),
        nationality: row.nationality.clone(),
        race: row.race.as_ref().map(|s| s.to_lowercase()),
        residency_status: row.residency_status.as_ref().map(|s| {
            let lower = s.trim().to_lowercase();
            if lower == "pr" {
                "permanent_resident".to_string()
            } else {
                lower
            }
        }),
        marital_status: row.marital_status.as_ref().map(|s| s.to_lowercase()),
        email: row
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        phone: row.phone.clone(),
        address_line1: row.address_line1.clone(),
        address_line2: row.address_line2.clone(),
        city: row.city.clone(),
        state: row.state.clone(),
        postcode: row.postcode.clone(),
        department: row.department.clone(),
        designation: row.designation.clone(),
        cost_centre: row.cost_centre.clone(),
        branch: row.branch.clone(),
        employment_type: row.employment_type.as_ref().map(|s| s.to_lowercase()),
        date_joined: row
            .date_joined
            .as_ref()
            .and_then(|s| parse_date(s).ok())
            .unwrap_or_else(|| time::OffsetDateTime::now_utc().date()),
        probation_start: row
            .probation_start
            .as_ref()
            .and_then(|s| parse_date(s).ok()),
        probation_end: row.probation_end.as_ref().and_then(|s| parse_date(s).ok()),
        basic_salary: row
            .basic_salary
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok())
            .unwrap_or(0),
        hourly_rate: row
            .hourly_rate
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok()),
        daily_rate: row
            .daily_rate
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok()),
        bank_name: row.bank_name.clone(),
        bank_account_number: row.bank_account_number.clone(),
        bank_account_type: row.bank_account_type.clone(),
        tax_identification_number: row.tax_identification_number.clone(),
        epf_number: row.epf_number.clone(),
        socso_number: row.socso_number.clone(),
        eis_number: row.eis_number.clone(),
        working_spouse: row.working_spouse.as_ref().and_then(|s| parse_bool(s).ok()),
        num_children: row.num_children.as_ref().and_then(|s| s.parse().ok()),
        epf_category: row
            .epf_category
            .as_ref()
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty()),
        lindung_24h_opted_out: None,
        socso_prior_contributor: None,
        eis_prior_contributor: None,
        is_tax_resident: None,
        is_disabled: None,
        spouse_disabled: None,
        num_disabled_children: None,
        num_children_18_plus_edu: None,
        bik_monthly_sen: None,
        vola_monthly_sen: None,
        is_muslim: row.is_muslim.as_ref().and_then(|s| parse_bool(s).ok()),
        zakat_eligible: row.zakat_eligible.as_ref().and_then(|s| parse_bool(s).ok()),
        zakat_monthly_amount: row
            .zakat_monthly_amount
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok()),
        ptptn_monthly_amount: row
            .ptptn_monthly_amount
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok()),
        tabung_haji_amount: row
            .tabung_haji_amount
            .as_ref()
            .and_then(|s| parse_money_to_sen(s).ok()),
        payroll_group_id: row
            .payroll_group_id
            .as_ref()
            .and_then(|s| Uuid::parse_str(s).ok()),
        manager_id: None,
        salary_group: row.salary_group.clone(),
    }
}

pub async fn confirm_import(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
    req: ImportConfirmRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ImportConfirmResponse> {
    confirm_import_inner(pool, company_id, user_id, req, audit_meta, None, None, None).await
}

/// `confirm_import` with an optional progress reporter and optional mailer context
/// so provisioned portal accounts receive their initial welcome email post-commit.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn confirm_import_inner(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
    req: ImportConfirmRequest,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
    mail_ctx: Option<(
        &crate::services::email_service::SharedMailer,
        &crate::core::config::AppConfig,
    )>,
    job_id: Option<Uuid>,
) -> AppResult<ImportConfirmResponse> {
    confirm_import_inner_fenced(
        pool, company_id, user_id, req, audit_meta, progress, mail_ctx, job_id, None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn confirm_import_inner_fenced(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
    req: ImportConfirmRequest,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
    mail_ctx: Option<(
        &crate::services::email_service::SharedMailer,
        &crate::core::config::AppConfig,
    )>,
    job_id: Option<Uuid>,
    lease_fence: Option<crate::services::job_service::LeaseFence>,
) -> AppResult<ImportConfirmResponse> {
    let session = bulk_import_sessions::get(pool, req.session_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Import session not found".into()))?;

    let sess_company_id = session.company_id;
    let sess_user_id = session.user_id;
    let validated_data = session.validated_data;
    let status = session.status;
    let expires_at = session.expires_at;

    if sess_company_id != company_id || sess_user_id != user_id {
        return Err(AppError::Forbidden(
            "This import session belongs to another user".into(),
        ));
    }

    if status != "pending" {
        return Err(AppError::BadRequest(format!(
            "Import session is already {}",
            status
        )));
    }

    if expires_at < time::OffsetDateTime::now_utc() {
        return Err(AppError::BadRequest(
            "Import session has expired. Please upload the file again.".into(),
        ));
    }

    let rows: Vec<ImportRowValidation> = serde_json::from_value(validated_data)
        .map_err(|e| AppError::Internal(format!("Failed to deserialize session data: {}", e)))?;

    let (valid_rows, invalid_rows): (Vec<ImportRowValidation>, Vec<ImportRowValidation>) =
        rows.into_iter().partition(|r| r.status == RowStatus::Valid);

    if !req.skip_invalid && !invalid_rows.is_empty() {
        return Err(AppError::BadRequest(format!(
            "Cannot import: {} rows have errors. Set skip_invalid to true to import only valid rows.",
            invalid_rows.len()
        )));
    }

    if let Some(p) = progress {
        p.set_total(valid_rows.len() as i32).await;
    }

    let mut imported_count = 0;
    let mut processed_count = 0i32;
    let mut failed_rows = Vec::new();
    let mut to_provision: Vec<ProvisionRow> = Vec::new();
    let mut tx = pool.begin().await?;

    if !valid_rows.is_empty() {
        let mut prepared_reqs = Vec::with_capacity(valid_rows.len());
        let mut emp_json_rows = Vec::with_capacity(valid_rows.len());
        let mut sal_ids = Vec::with_capacity(valid_rows.len());
        let mut sal_emp_ids = Vec::with_capacity(valid_rows.len());
        let mut sal_amounts = Vec::with_capacity(valid_rows.len());
        let mut sal_dates = Vec::with_capacity(valid_rows.len());

        for row_validation in &valid_rows {
            let create_req = row_to_create_request(&row_validation.data);
            let id = Uuid::now_v7();
            emp_json_rows.push(create_request_to_employee_json(
                id,
                company_id,
                user_id,
                &create_req,
            ));
            sal_ids.push(Uuid::now_v7());
            sal_emp_ids.push(id);
            sal_amounts.push(create_req.basic_salary);
            sal_dates.push(create_req.date_joined);
            prepared_reqs.push((row_validation.row_number, id, create_req));
        }

        (&mut *tx).execute(SAVEPOINT_BATCH_BEGIN).await?;
        let batch_res = match employee_repo::insert_bulk_import_batch(&mut tx, &emp_json_rows).await
        {
            Ok(()) => {
                salary_history::insert_bulk_import_initial_batch(
                    &mut *tx,
                    &sal_ids,
                    &sal_emp_ids,
                    company_id,
                    &sal_amounts,
                    &sal_dates,
                    user_id,
                )
                .await
            }
            Err(e) => Err(e),
        };

        match batch_res {
            Ok(()) => {
                (&mut *tx).execute(SAVEPOINT_BATCH_RELEASE).await?;
                imported_count = prepared_reqs.len();
                processed_count = prepared_reqs.len() as i32;
                for (_, id, create_req) in prepared_reqs {
                    to_provision.push(ProvisionRow {
                        row_number: 0,
                        employee_id: id,
                        employee_number: create_req.employee_number,
                        email: create_req.email,
                        full_name: create_req.full_name,
                        ic_number: create_req.ic_number,
                        date_joined: create_req.date_joined,
                    });
                }
                for (slot, row_validation) in to_provision.iter_mut().zip(&valid_rows) {
                    slot.row_number = row_validation.row_number;
                }
            }
            Err(batch_err) => {
                (&mut *tx).execute(SAVEPOINT_BATCH_ROLLBACK).await?;
                if !req.skip_invalid {
                    return Err(batch_err);
                }
                // Rare conflict inside valid rows: fall back to per-row savepoints for exact row attribution.
                for (row_validation, (_, id, create_req)) in valid_rows.iter().zip(prepared_reqs) {
                    (&mut *tx).execute(SAVEPOINT_BEGIN).await?;
                    let mut result = employee_repo::insert_bulk_import(
                        &mut *tx,
                        id,
                        company_id,
                        &create_req,
                        user_id,
                    )
                    .await;
                    if result.is_ok() {
                        result = salary_history::insert_bulk_import_initial(
                            &mut *tx,
                            Uuid::now_v7(),
                            id,
                            company_id,
                            create_req.basic_salary,
                            create_req.date_joined,
                            user_id,
                        )
                        .await;
                    }
                    match result {
                        Ok(_) => {
                            (&mut *tx).execute(SAVEPOINT_RELEASE).await?;
                            imported_count += 1;
                            to_provision.push(ProvisionRow {
                                row_number: row_validation.row_number,
                                employee_id: id,
                                employee_number: create_req.employee_number,
                                email: create_req.email,
                                full_name: create_req.full_name,
                                ic_number: create_req.ic_number,
                                date_joined: create_req.date_joined,
                            });
                        }
                        Err(e) => {
                            (&mut *tx).execute(SAVEPOINT_ROLLBACK).await?;
                            failed_rows.push(ImportRowValidation {
                                row_number: row_validation.row_number,
                                status: RowStatus::Error,
                                errors: vec![FieldError {
                                    field: "database".into(),
                                    message: e.client_response().1,
                                }],
                                data: row_validation.data.clone(),
                            });
                        }
                    }
                    processed_count += 1;
                }
            }
        }
    }

    // Claim the session inside the same transaction as the employees. Doing this
    // afterwards on the pool meant a failed import still burned the session, and
    // the caller's `status == "pending"` check above could be passed twice
    // concurrently.
    if !bulk_import_sessions::claim_for_confirmation(&mut *tx, req.session_id).await? {
        return Err(AppError::Conflict(
            "This import session was already confirmed by another request.".into(),
        ));
    }

    let skipped_count = failed_rows.len() + invalid_rows.len();

    // Audited inside the transaction so the trail cannot claim an import that
    // rolled back, nor miss one that committed.
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(user_id),
        "bulk_import",
        "employee",
        Some(req.session_id),
        None,
        Some(serde_json::json!({
            "session_id": req.session_id,
            "total_imported": imported_count,
            "skipped": skipped_count,
        })),
        Some(&format!("Bulk imported {} employees", imported_count)),
        audit_meta,
    )
    .await?;

    if let Some(fence) = lease_fence {
        fence.verify_in_tx(&mut tx).await?;
    }

    tx.commit().await?;

    // Report phase-one completion and extend total after committing so `progress.tick`
    // never borrows a second pooled connection while `tx` is still open.
    if let Some(p) = progress {
        p.set_total(processed_count + to_provision.len() as i32)
            .await;
        p.tick(processed_count).await;
    }

    let company_name = if mail_ctx.is_some() && !to_provision.is_empty() {
        crate::services::company_service::get_company(pool, company_id)
            .await
            .ok()
            .map(|c| c.name)
    } else {
        None
    };

    let current_year = time::OffsetDateTime::now_utc().year();
    let auto_welcome_email = if to_provision.is_empty() {
        true
    } else {
        crate::services::settings_service::bool_setting(
            pool,
            company_id,
            "email",
            "auto_welcome_email",
            true,
        )
        .await
    };
    let mut portal_accounts_created = 0usize;
    let mut leave_balances_created = 0usize;
    let mut provisioning_warnings = Vec::new();
    let mut unemailed_credentials: Vec<ImportCredentialRow> = Vec::new();
    let active_leave_types = if to_provision.is_empty() {
        Vec::new()
    } else {
        match crate::repositories::leave_types::list_active(pool, company_id).await {
            Ok(types) => types,
            Err(e) => {
                provisioning_warnings.push(format!(
                    "Leave types could not be loaded for leave provisioning: {}",
                    e.client_response().1
                ));
                Vec::new()
            }
        }
    };

    // 1. Batched leave-balance provisioning across all committed employees.
    if !active_leave_types.is_empty() && !to_provision.is_empty() {
        let total_pairs = to_provision.len() * active_leave_types.len();
        let mut lb_emp_ids = Vec::with_capacity(total_pairs);
        let mut lb_lt_ids = Vec::with_capacity(total_pairs);
        let mut lb_years = Vec::with_capacity(total_pairs);
        let mut lb_entitled = Vec::with_capacity(total_pairs);
        for row in &to_provision {
            for lt in &active_leave_types {
                lb_emp_ids.push(row.employee_id);
                lb_lt_ids.push(lt.id);
                lb_years.push(current_year);
                lb_entitled.push(crate::services::leave_rules::resolve_entitled_days(
                    lt,
                    row.date_joined,
                    current_year,
                ));
            }
        }

        let mut bulk_lb_ok = true;
        for start in (0..lb_emp_ids.len()).step_by(2000) {
            let end = (start + 2000).min(lb_emp_ids.len());
            match crate::repositories::leave_balances::upsert_entitled_batch(
                pool,
                &lb_emp_ids[start..end],
                &lb_lt_ids[start..end],
                &lb_years[start..end],
                &lb_entitled[start..end],
            )
            .await
            {
                Ok(balances) => leave_balances_created += balances.len(),
                Err(_) => {
                    bulk_lb_ok = false;
                    break;
                }
            }
        }
        if !bulk_lb_ok {
            leave_balances_created = 0;
            for row in &to_provision {
                match portal_service::initialize_leave_balances_with_types(
                    pool,
                    row.employee_id,
                    row.date_joined,
                    current_year,
                    &active_leave_types,
                )
                .await
                {
                    Ok(balances) => leave_balances_created += balances.len(),
                    Err(e) => provisioning_warnings.push(format!(
                        "Row {}: leave balances not initialised: {}",
                        row.row_number,
                        e.client_response().1
                    )),
                }
            }
        }
    }

    // 2. Batched portal account creation: one email check, bounded parallel bcrypt, one UNNEST insert.
    let email_rows: Vec<(usize, &ProvisionRow, &str)> = to_provision
        .iter()
        .enumerate()
        .filter_map(|(idx, row)| {
            row.email
                .as_deref()
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(|e| (idx, row, e))
        })
        .collect();

    if !email_rows.is_empty() {
        let normalized_unique: Vec<String> = {
            let mut set = std::collections::HashSet::with_capacity(email_rows.len());
            for (_, _, email) in &email_rows {
                set.insert(email.to_ascii_lowercase());
            }
            set.into_iter().collect()
        };

        let existing_emails_res =
            crate::repositories::users::find_existing_normalized_emails(pool, &normalized_unique)
                .await;

        let mut fallback_indices: Option<Vec<usize>> = None;
        if let Ok(existing_emails) = existing_emails_res {
            let mut seen_new = std::collections::HashSet::new();
            let mut new_candidates = Vec::new();
            for &(idx, row, email) in &email_rows {
                let norm = email.to_ascii_lowercase();
                if !existing_emails.contains(&norm) && seen_new.insert(norm) {
                    let pw = employee_service::generate_random_password();
                    new_candidates.push((idx, row, email, pw));
                }
            }

            if !new_candidates.is_empty() {
                let mut hash_slots: Vec<Option<String>> = vec![None; new_candidates.len()];
                let mut hash_failed = false;
                for chunk_start in (0..new_candidates.len()).step_by(4) {
                    let chunk_end = (chunk_start + 4).min(new_candidates.len());
                    let mut set = tokio::task::JoinSet::new();
                    for (local_i, candidate) in
                        new_candidates[chunk_start..chunk_end].iter().enumerate()
                    {
                        let pw = candidate.3.clone();
                        let abs_i = chunk_start + local_i;
                        set.spawn_blocking(move || (abs_i, bcrypt::hash(&pw, 12)));
                    }
                    while let Some(joined) = set.join_next().await {
                        match joined {
                            Ok((abs_i, Ok(hashed))) => hash_slots[abs_i] = Some(hashed),
                            _ => hash_failed = true,
                        }
                    }
                    if hash_failed {
                        break;
                    }
                }

                if !hash_failed {
                    let mut u_ids = Vec::with_capacity(new_candidates.len());
                    let mut u_emails = Vec::with_capacity(new_candidates.len());
                    let mut u_hashes = Vec::with_capacity(new_candidates.len());
                    let mut u_names = Vec::with_capacity(new_candidates.len());
                    let mut u_emp_ids = Vec::with_capacity(new_candidates.len());
                    for (slot_i, (_, row, email, _)) in new_candidates.iter().enumerate() {
                        u_ids.push(Uuid::now_v7());
                        u_emails.push((*email).to_owned());
                        u_hashes.push(hash_slots[slot_i].take().unwrap_or_default());
                        u_names.push(row.full_name.clone());
                        u_emp_ids.push(row.employee_id);
                    }

                    let batch_insert_res = async {
                        let mut ptx = pool.begin().await?;
                        crate::repositories::users::insert_employee_users_batch(
                            &mut *ptx, &u_ids, &u_emails, &u_hashes, &u_names, company_id,
                            &u_emp_ids,
                        )
                        .await?;
                        crate::repositories::user_companies::insert_batch(
                            &mut *ptx, &u_ids, company_id,
                        )
                        .await?;
                        ptx.commit().await?;
                        AppResult::Ok(())
                    }
                    .await;

                    if batch_insert_res.is_ok() {
                        portal_accounts_created += new_candidates.len();
                        for (_, row, email, default_pw) in &new_candidates {
                            let mut emailed = false;
                            if auto_welcome_email
                                && let Some((mailer, config)) = mail_ctx
                                && mailer.is_enabled()
                                && let Some(ref cname) = company_name
                            {
                                match crate::services::email_service::send_welcome_email(
                                    mailer,
                                    config,
                                    pool,
                                    company_id,
                                    cname,
                                    row.employee_id,
                                    &row.full_name,
                                    email,
                                    default_pw,
                                    user_id,
                                )
                                .await
                                {
                                    Ok(_) => emailed = true,
                                    Err(err) => {
                                        tracing::error!(
                                            employee_id = %row.employee_id,
                                            error = %err,
                                            "Failed to dispatch bulk-import welcome email"
                                        );
                                    }
                                }
                            }
                            if !emailed {
                                unemailed_credentials.push(ImportCredentialRow {
                                    employee_number: row.employee_number.clone(),
                                    full_name: row.full_name.clone(),
                                    email: (*email).to_owned(),
                                    temporary_password: default_pw.clone(),
                                });
                            }
                        }
                    } else {
                        fallback_indices = Some(email_rows.iter().map(|&(i, _, _)| i).collect());
                    }
                } else {
                    fallback_indices = Some(email_rows.iter().map(|&(i, _, _)| i).collect());
                }
            }
        } else {
            fallback_indices = Some(email_rows.iter().map(|&(i, _, _)| i).collect());
        }

        if let Some(indices) = fallback_indices {
            for idx in indices {
                let row = &to_provision[idx];
                if let Some(email) = row.email.as_deref().filter(|e| !e.trim().is_empty()) {
                    match employee_service::create_user_for_employee_fields(
                        pool,
                        row.employee_id,
                        company_id,
                        email,
                        &row.full_name,
                        row.ic_number.as_deref(),
                    )
                    .await
                    {
                        Ok(Some(info)) => {
                            portal_accounts_created += 1;
                            let mut emailed = false;
                            if info.created
                                && auto_welcome_email
                                && let Some((mailer, config)) = mail_ctx
                                && mailer.is_enabled()
                                && let Some(ref cname) = company_name
                            {
                                let default_pw = info
                                    .default_password
                                    .as_deref()
                                    .unwrap_or("(your IC number)");
                                match crate::services::email_service::send_welcome_email(
                                    mailer,
                                    config,
                                    pool,
                                    company_id,
                                    cname,
                                    row.employee_id,
                                    &row.full_name,
                                    email,
                                    default_pw,
                                    user_id,
                                )
                                .await
                                {
                                    Ok(_) => emailed = true,
                                    Err(err) => {
                                        tracing::error!(
                                            employee_id = %row.employee_id,
                                            error = %err,
                                            "Failed to dispatch bulk-import welcome email"
                                        );
                                    }
                                }
                            }
                            if info.created
                                && !emailed
                                && let Some(pw) = info.default_password
                            {
                                unemailed_credentials.push(ImportCredentialRow {
                                    employee_number: row.employee_number.clone(),
                                    full_name: row.full_name.clone(),
                                    email: email.to_string(),
                                    temporary_password: pw,
                                });
                            }
                        }
                        Ok(None) => {}
                        Err(e) => provisioning_warnings.push(format!(
                            "Row {}: portal account not created: {}",
                            row.row_number,
                            e.client_response().1
                        )),
                    }
                }
            }
        }
    }

    if let Some(p) = progress {
        p.tick(processed_count + to_provision.len() as i32).await;
    }

    let credentials_available = if let Some(jid) = job_id
        && !unemailed_credentials.is_empty()
    {
        cache_import_credentials(jid, company_id, unemailed_credentials);
        true
    } else {
        false
    };

    Ok(ImportConfirmResponse {
        imported_count,
        skipped_count,
        errors: failed_rows,
        portal_accounts_created,
        leave_balances_created,
        provisioning_warnings,
        credentials_available,
    })
}
