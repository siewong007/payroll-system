//! Opening balance migration, reconciliation (four-eyes), TP1 tax relief
//! claims, and CP38 arrears directives for statutory tax-year continuity.

use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres};
use uuid::Uuid;

use crate::core::crypto::sha256_hex;
use crate::core::error::{AppError, AppResult};
use crate::models::employee::CreateTp3Request;
use crate::models::opening_balance::{
    Cp38DirectiveRecord, CreateCp38DirectiveRequest, CreateTp1ClaimRequest,
    ImportOpeningBalanceBatchRequest, OpeningBalanceBatch, OpeningBalanceBatchDetail,
    OpeningControlTotals, OpeningCp38Input, OpeningLeaveBalanceInput, OpeningTp3Input,
    ReconcileOpeningBalanceRequest, Tp1CatalogItem, Tp1ClaimRecord,
};
use crate::models::payroll::MAX_MONEY_SEN;
use crate::models::portal::LeaveType;
use crate::repositories::{
    employees, leave_balances, leave_types, opening_balances, payroll_runs, tp3_records, users,
};
use crate::services::audit_service::{self, AuditRequestMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StagedRowSideEffects {
    tp3: Option<OpeningTp3Input>,
    cp38_directives: Option<Vec<OpeningCp38Input>>,
    leave_balances: Option<Vec<OpeningLeaveBalanceInput>>,
}

async fn ensure_not_self_targeted_unless_super_admin(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor_user_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    message: &str,
) -> AppResult<()> {
    if let Some(actor) = users::get_by_id(&mut **tx, actor_user_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && users::is_employee_owned_by_user(&mut **tx, actor_user_id, employee_id, company_id)
            .await?
    {
        return Err(AppError::Forbidden(message.into()));
    }
    Ok(())
}

fn validate_or_compute_sha256(provided: Option<&str>, canonical_bytes: &[u8]) -> AppResult<String> {
    match provided.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let normalized = raw.to_ascii_lowercase();
            if normalized.len() != 64 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(AppError::BadRequest(
                    "source_sha256 must be a 64-character hexadecimal SHA-256 digest".into(),
                ));
            }
            Ok(normalized)
        }
        None => Ok(sha256_hex(canonical_bytes)),
    }
}

fn checked_add(a: i64, b: i64, ctx: &str) -> AppResult<i64> {
    a.checked_add(b)
        .ok_or_else(|| AppError::BadRequest(format!("Opening balance overflow in {ctx}")))
}

fn resolve_leave_type<'a>(types: &'a [LeaveType], raw_code: &str) -> Option<&'a LeaveType> {
    let trimmed = raw_code.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace('_', " ").to_ascii_lowercase();
    let alias = match trimmed.to_ascii_uppercase().as_str() {
        "AL" | "ANNUAL" | "ANNUAL_LEAVE" => Some("annual leave"),
        "MC" | "SL" | "MEDICAL" | "SICK" => Some("medical leave"),
        "EL" | "EMERGENCY" => Some("emergency leave"),
        "HL" | "HOSPITALIZATION" | "HOSPITALISATION" => Some("hospitalisation leave"),
        "UP" | "UPL" | "UNPAID" => Some("unpaid leave"),
        _ => None,
    };

    types.iter().find(|lt| {
        let lt_lower = lt.name.trim().to_ascii_lowercase();
        lt_lower == normalized
            || alias.is_some_and(|a| {
                lt_lower == a
                    || (a == "medical leave" && lt_lower == "sick leave")
                    || (a == "hospitalisation leave" && lt_lower == "hospitalization leave")
            })
    })
}

/// Import a Jan–Nov (months `1..=11`) opening-balance batch as a `draft`,
/// asserting exact control-total reconciliation across all 12 statutory fields
/// and preserving immutable JSON source evidence per employee.
pub async fn import_batch(
    pool: &PgPool,
    company_id: Uuid,
    actor_user_id: Uuid,
    req: ImportOpeningBalanceBatchRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<OpeningBalanceBatchDetail> {
    if !(2000..=2200).contains(&req.tax_year) {
        return Err(AppError::BadRequest(
            "tax_year must be between 2000 and 2200".into(),
        ));
    }
    if !(1..=11).contains(&req.as_of_month) {
        return Err(AppError::BadRequest(
            "as_of_month for opening balances must be between 1 and 11".into(),
        ));
    }
    let source_system = req.source_system.trim();
    if source_system.is_empty() {
        return Err(AppError::BadRequest("source_system is required".into()));
    }
    if req.rows.is_empty() {
        return Err(AppError::BadRequest(
            "At least one employee opening balance row is required".into(),
        ));
    }
    if req.rows.len() > 5_000 {
        return Err(AppError::BadRequest(
            "Opening balance batch cannot exceed 5,000 rows".into(),
        ));
    }

    let canonical_payload =
        serde_json::to_vec(&(&req.tax_year, &req.as_of_month, source_system, &req.rows))
            .map_err(|e| AppError::Internal(format!("Serialize opening balances error: {e}")))?;
    let source_sha256 =
        validate_or_compute_sha256(req.source_sha256.as_deref(), &canonical_payload)?;
    let source_filename = req
        .source_filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let batch_notes = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, req.tax_year).await?;
    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        req.tax_year,
        req.as_of_month,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot import opening balances for tax year {}: committed payroll runs already exist after month {}",
            req.tax_year, req.as_of_month
        )));
    }

    let roster = employees::list_company_import_refs(&mut *tx, company_id).await?;
    let mut id_to_number: HashMap<Uuid, String> = HashMap::with_capacity(roster.len());
    let mut number_to_id: HashMap<String, Uuid> = HashMap::with_capacity(roster.len());
    for (emp_id, emp_number, _, _, _, _) in roster {
        number_to_id.insert(emp_number.trim().to_ascii_lowercase(), emp_id);
        id_to_number.insert(emp_id, emp_number);
    }

    let company_leave_types = if req.rows.iter().any(|r| r.leave_balances.is_some()) {
        leave_types::list_active(&mut *tx, company_id).await?
    } else {
        Vec::new()
    };

    let mut seen_employees: HashSet<Uuid> = HashSet::with_capacity(req.rows.len());
    let mut sums = OpeningControlTotals::default();
    let mut resolved_ids: Vec<Uuid> = Vec::with_capacity(req.rows.len());

    for (idx, row) in req.rows.iter().enumerate() {
        let emp_id = match (
            row.employee_id,
            row.employee_number
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        ) {
            (Some(id), Some(num)) => {
                let stored = id_to_number.get(&id).ok_or_else(|| {
                    AppError::BadRequest(format!(
                        "Row {}: employee {} not found in this company",
                        idx + 1,
                        id
                    ))
                })?;
                if !stored.trim().eq_ignore_ascii_case(num) {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: employee_id {} does not match employee_number {}",
                        idx + 1,
                        id,
                        num
                    )));
                }
                id
            }
            (Some(id), None) => {
                if !id_to_number.contains_key(&id) {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: employee {} not found in this company",
                        idx + 1,
                        id
                    )));
                }
                id
            }
            (None, Some(num)) => *number_to_id.get(&num.to_ascii_lowercase()).ok_or_else(|| {
                AppError::BadRequest(format!(
                    "Row {}: employee_number '{}' not found in this company",
                    idx + 1,
                    num
                ))
            })?,
            (None, None) => {
                return Err(AppError::BadRequest(format!(
                    "Row {}: employee_id or employee_number is required",
                    idx + 1
                )));
            }
        };

        if !seen_employees.insert(emp_id) {
            return Err(AppError::BadRequest(format!(
                "Row {}: duplicate employee {} in opening balance batch",
                idx + 1,
                emp_id
            )));
        }
        if row.months_worked < 0 || row.months_worked > req.as_of_month {
            return Err(AppError::BadRequest(format!(
                "Row {}: months_worked ({}) must be between 0 and as_of_month ({})",
                idx + 1,
                row.months_worked,
                req.as_of_month
            )));
        }

        let amounts = [
            ("basic_ytd", row.basic_ytd),
            ("allowances_ytd", row.allowances_ytd),
            ("bonus_ytd", row.bonus_ytd),
            ("commission_ytd", row.commission_ytd),
            ("overtime_ytd", row.overtime_ytd),
            ("unpaid_leave_ytd", row.unpaid_leave_ytd),
            ("non_taxable_ytd", row.non_taxable_ytd),
            ("gross_ytd", row.gross_ytd),
            ("taxable_gross_ytd", row.taxable_gross_ytd),
            ("epf_employee_ytd", row.epf_employee_ytd),
            ("epf_employer_ytd", row.epf_employer_ytd),
            ("socso_employee_ytd", row.socso_employee_ytd),
            ("socso_employer_ytd", row.socso_employer_ytd),
            ("eis_employee_ytd", row.eis_employee_ytd),
            ("eis_employer_ytd", row.eis_employer_ytd),
            ("lindung_24h_employee_ytd", row.lindung_24h_employee_ytd),
            ("pcb_ytd", row.pcb_ytd),
            ("cp38_ytd", row.cp38_ytd),
            ("zakat_ytd", row.zakat_ytd),
            ("net_ytd", row.net_ytd),
            ("tp1_relief_ytd", row.tp1_relief_ytd),
        ];
        for (field, val) in amounts {
            if !(0..=MAX_MONEY_SEN).contains(&val) {
                return Err(AppError::BadRequest(format!(
                    "Row {}: {} must be between 0 and {} sen",
                    idx + 1,
                    field,
                    MAX_MONEY_SEN
                )));
            }
        }

        ensure_not_self_targeted_unless_super_admin(
            &mut tx,
            actor_user_id,
            emp_id,
            company_id,
            "You cannot import opening balances for your own employee record",
        )
        .await?;

        if let Some(ref tp3) = row.tp3
            && (tp3.previous_income_ytd < 0
                || tp3.previous_income_ytd > MAX_MONEY_SEN
                || tp3.previous_epf_ytd < 0
                || tp3.previous_epf_ytd > MAX_MONEY_SEN
                || tp3.previous_pcb_ytd < 0
                || tp3.previous_pcb_ytd > MAX_MONEY_SEN
                || tp3.previous_socso_ytd < 0
                || tp3.previous_socso_ytd > MAX_MONEY_SEN
                || tp3.previous_zakat_ytd.unwrap_or(0) < 0
                || tp3.previous_zakat_ytd.unwrap_or(0) > MAX_MONEY_SEN)
        {
            return Err(AppError::BadRequest(format!(
                "Row {}: TP3 prior-employer figures must be between 0 and {} sen",
                idx + 1,
                MAX_MONEY_SEN
            )));
        }

        if let Some(ref directives) = row.cp38_directives {
            for d in directives {
                if d.directive_reference.trim().is_empty() {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: CP38 directive_reference cannot be blank",
                        idx + 1
                    )));
                }
                if d.monthly_amount <= 0 || d.monthly_amount > MAX_MONEY_SEN {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: CP38 monthly_amount must be between 1 and {} sen",
                        idx + 1,
                        MAX_MONEY_SEN
                    )));
                }
                if !(1..=12).contains(&d.start_month)
                    || !(1..=12).contains(&d.end_month)
                    || d.end_month < d.start_month
                {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: invalid CP38 effective month window {}-{}",
                        idx + 1,
                        d.start_month,
                        d.end_month
                    )));
                }
            }
        }

        if let Some(ref lbs) = row.leave_balances {
            let max_days = Decimal::new(366, 0);
            for lb in lbs {
                if lb.entitled_days < Decimal::ZERO
                    || lb.taken_days < Decimal::ZERO
                    || lb.carried_forward < Decimal::ZERO
                    || lb.entitled_days > max_days
                    || lb.taken_days > max_days
                    || lb.carried_forward > max_days
                {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: leave balance days must be between 0 and 366",
                        idx + 1
                    )));
                }
                if resolve_leave_type(&company_leave_types, &lb.leave_type_code).is_none() {
                    return Err(AppError::BadRequest(format!(
                        "Row {}: unknown active leave type '{}'",
                        idx + 1,
                        lb.leave_type_code
                    )));
                }
            }
        }

        sums.gross = checked_add(sums.gross, row.gross_ytd, "gross")?;
        sums.taxable_gross =
            checked_add(sums.taxable_gross, row.taxable_gross_ytd, "taxable_gross")?;
        sums.pcb = checked_add(sums.pcb, row.pcb_ytd, "pcb")?;
        sums.epf_employee = checked_add(sums.epf_employee, row.epf_employee_ytd, "epf_employee")?;
        sums.epf_employer = checked_add(sums.epf_employer, row.epf_employer_ytd, "epf_employer")?;
        sums.socso_employee = checked_add(
            sums.socso_employee,
            row.socso_employee_ytd,
            "socso_employee",
        )?;
        sums.socso_employer = checked_add(
            sums.socso_employer,
            row.socso_employer_ytd,
            "socso_employer",
        )?;
        sums.eis_employee = checked_add(sums.eis_employee, row.eis_employee_ytd, "eis_employee")?;
        sums.eis_employer = checked_add(sums.eis_employer, row.eis_employer_ytd, "eis_employer")?;
        sums.lindung_24h_employee = checked_add(
            sums.lindung_24h_employee,
            row.lindung_24h_employee_ytd,
            "lindung_24h_employee",
        )?;
        sums.cp38 = checked_add(sums.cp38, row.cp38_ytd, "cp38")?;
        sums.zakat = checked_add(sums.zakat, row.zakat_ytd, "zakat")?;
        resolved_ids.push(emp_id);
    }

    let expected = &req.control_totals;
    let mut mismatches = Vec::new();
    for (name, actual, ctrl) in [
        ("gross", sums.gross, expected.gross),
        ("taxable_gross", sums.taxable_gross, expected.taxable_gross),
        ("pcb", sums.pcb, expected.pcb),
        ("epf_employee", sums.epf_employee, expected.epf_employee),
        ("epf_employer", sums.epf_employer, expected.epf_employer),
        (
            "socso_employee",
            sums.socso_employee,
            expected.socso_employee,
        ),
        (
            "socso_employer",
            sums.socso_employer,
            expected.socso_employer,
        ),
        ("eis_employee", sums.eis_employee, expected.eis_employee),
        ("eis_employer", sums.eis_employer, expected.eis_employer),
        (
            "lindung_24h_employee",
            sums.lindung_24h_employee,
            expected.lindung_24h_employee,
        ),
        ("cp38", sums.cp38, expected.cp38),
        ("zakat", sums.zakat, expected.zakat),
    ] {
        if actual != ctrl {
            mismatches.push(format!("{name} (sum={actual}, control={ctrl})"));
        }
    }
    if !mismatches.is_empty() {
        return Err(AppError::BadRequest(format!(
            "Opening balance control totals do not match row sums: {}",
            mismatches.join("; ")
        )));
    }

    let batch_id = Uuid::now_v7();
    let batch = opening_balances::insert_batch(
        &mut *tx,
        batch_id,
        company_id,
        req.tax_year,
        req.as_of_month,
        source_system,
        source_filename.as_deref(),
        &source_sha256,
        req.rows.len() as i32,
        expected,
        batch_notes.as_deref(),
        actor_user_id,
    )
    .await?;

    for (row, emp_id) in req.rows.iter().zip(resolved_ids) {
        let raw_json = match &row.raw_source_json {
            Some(v) => v.clone(),
            None => serde_json::to_value(row).unwrap_or_else(|_| serde_json::json!({})),
        };
        let staged_val =
            if row.tp3.is_some() || row.cp38_directives.is_some() || row.leave_balances.is_some() {
                Some(
                    serde_json::to_value(StagedRowSideEffects {
                        tp3: row.tp3.clone(),
                        cp38_directives: row.cp38_directives.clone(),
                        leave_balances: row.leave_balances.clone(),
                    })
                    .map_err(|e| {
                        AppError::Internal(format!("Serialize opening side effects error: {e}"))
                    })?,
                )
            } else {
                None
            };
        opening_balances::insert_employee_row(
            &mut *tx,
            Uuid::now_v7(),
            batch_id,
            company_id,
            emp_id,
            req.tax_year,
            req.as_of_month,
            row.months_worked,
            row.basic_ytd,
            row.allowances_ytd,
            row.bonus_ytd,
            row.commission_ytd,
            row.overtime_ytd,
            row.unpaid_leave_ytd,
            row.non_taxable_ytd,
            row.gross_ytd,
            row.taxable_gross_ytd,
            row.epf_employee_ytd,
            row.epf_employer_ytd,
            row.socso_employee_ytd,
            row.socso_employer_ytd,
            row.eis_employee_ytd,
            row.eis_employer_ytd,
            row.lindung_24h_employee_ytd,
            row.pcb_ytd,
            row.cp38_ytd,
            row.zakat_ytd,
            row.net_ytd,
            row.tp1_relief_ytd,
            row.source_reference.as_deref(),
            &raw_json,
            staged_val.as_ref(),
        )
        .await?;
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "import_opening_balances",
        "opening_balance_batch",
        Some(batch_id),
        None,
        Some(serde_json::json!({
            "tax_year": req.tax_year,
            "as_of_month": req.as_of_month,
            "source_system": source_system,
            "source_sha256": source_sha256,
            "employee_count": req.rows.len(),
            "control_total_gross": expected.gross,
            "control_total_pcb": expected.pcb,
        })),
        Some(&format!(
            "Imported draft opening balance batch for tax year {} through month {} ({} employees)",
            req.tax_year,
            req.as_of_month,
            req.rows.len()
        )),
        audit_meta,
    )
    .await?;

    let rows = opening_balances::list_batch_rows(&mut *tx, batch_id, company_id).await?;
    tx.commit().await?;

    Ok(OpeningBalanceBatchDetail { batch, rows })
}

pub async fn list_batches(
    pool: &PgPool,
    company_id: Uuid,
    tax_year: Option<i32>,
) -> AppResult<Vec<OpeningBalanceBatch>> {
    opening_balances::list_batches(pool, company_id, tax_year).await
}

pub async fn get_batch_detail(
    pool: &PgPool,
    company_id: Uuid,
    batch_id: Uuid,
) -> AppResult<OpeningBalanceBatchDetail> {
    let batch = opening_balances::get_batch(pool, batch_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Opening balance batch not found".into()))?;
    let rows = opening_balances::list_batch_rows(pool, batch_id, company_id).await?;
    Ok(OpeningBalanceBatchDetail { batch, rows })
}

/// Reconcile a `draft` opening-balance batch under four-eyes approval (`imported_by != actor`),
/// superseding any earlier reconciled snapshot for the same `(company_id, tax_year)`.
pub async fn reconcile_batch(
    pool: &PgPool,
    company_id: Uuid,
    batch_id: Uuid,
    actor_user_id: Uuid,
    req: ReconcileOpeningBalanceRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<OpeningBalanceBatch> {
    let initial = opening_balances::get_batch(pool, batch_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Opening balance batch not found".into()))?;

    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, initial.tax_year).await?;

    let old_batch = opening_balances::get_batch_locked(&mut *tx, batch_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Opening balance batch not found".into()))?;

    if old_batch.status != "draft" {
        return Err(AppError::BadRequest(format!(
            "Only draft opening balance batches can be reconciled (current status: '{}')",
            old_batch.status
        )));
    }
    if old_batch.imported_by == actor_user_id {
        return Err(AppError::Forbidden(
            "Opening balance reconciliation requires a second reviewer (cannot reconcile a batch you imported)"
                .into(),
        ));
    }

    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        old_batch.tax_year,
        old_batch.as_of_month,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot reconcile opening balances for tax year {}: committed payroll runs already exist after month {}",
            old_batch.tax_year, old_batch.as_of_month
        )));
    }

    opening_balances::supersede_reconciled_for_year(&mut *tx, company_id, old_batch.tax_year)
        .await?;

    let notes = req
        .reconciliation_notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let reconciled =
        opening_balances::mark_reconciled(&mut *tx, batch_id, company_id, actor_user_id, notes)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Opening balance batch could not be reconciled".into())
            })?;

    let staged_rows =
        opening_balances::list_staged_side_effects_for_batch(&mut *tx, batch_id, company_id)
            .await?;
    let mut staged_effects: Vec<(Uuid, StagedRowSideEffects)> = Vec::new();
    for (emp_id, val_opt) in staged_rows {
        let Some(val) = val_opt else {
            continue;
        };
        let eff: StagedRowSideEffects = serde_json::from_value(val).map_err(|e| {
            AppError::Internal(format!(
                "Deserialize staged opening side effects error: {e}"
            ))
        })?;
        ensure_not_self_targeted_unless_super_admin(
            &mut tx,
            actor_user_id,
            emp_id,
            company_id,
            "You cannot reconcile opening balances affecting your own employee record",
        )
        .await?;
        staged_effects.push((emp_id, eff));
    }
    let needs_leave_types = staged_effects
        .iter()
        .any(|(_, eff)| eff.leave_balances.is_some());
    let company_leave_types = if needs_leave_types {
        leave_types::list_active(&mut *tx, company_id).await?
    } else {
        Vec::new()
    };

    for (emp_id, eff) in staged_effects {
        if let Some(tp3) = eff.tp3 {
            let tp3_req = CreateTp3Request {
                tax_year: reconciled.tax_year,
                previous_employer_name: tp3.previous_employer_name,
                previous_income_ytd: tp3.previous_income_ytd,
                previous_epf_ytd: tp3.previous_epf_ytd,
                previous_pcb_ytd: tp3.previous_pcb_ytd,
                previous_socso_ytd: tp3.previous_socso_ytd,
                previous_zakat_ytd: tp3.previous_zakat_ytd,
            };
            let tp3_record = tp3_records::upsert(
                &mut *tx,
                Uuid::now_v7(),
                emp_id,
                company_id,
                &tp3_req,
                actor_user_id,
            )
            .await?;
            audit_service::log_action_with_metadata(
                &mut *tx,
                Some(company_id),
                Some(actor_user_id),
                "apply_opening_tp3",
                "employee_tp3_record",
                Some(tp3_record.id),
                None,
                Some(serde_json::to_value(&tp3_record).unwrap_or_default()),
                Some(&format!(
                    "Applied staged TP3 record for tax year {} from opening balance batch {}",
                    reconciled.tax_year, batch_id
                )),
                audit_meta,
            )
            .await?;
        }

        if let Some(directives) = eff.cp38_directives {
            for d in directives {
                let reference = d.directive_reference.trim();
                if opening_balances::exists_active_cp38_directive(
                    &mut *tx,
                    company_id,
                    emp_id,
                    reconciled.tax_year,
                    reference,
                    d.monthly_amount,
                    d.start_month,
                    d.end_month,
                )
                .await?
                {
                    continue;
                }
                let record = opening_balances::insert_cp38_directive(
                    &mut *tx,
                    Uuid::now_v7(),
                    company_id,
                    emp_id,
                    reconciled.tax_year,
                    reference,
                    d.monthly_amount,
                    d.start_month,
                    d.end_month,
                    d.notes.as_deref(),
                    actor_user_id,
                )
                .await?;
                audit_service::log_action_with_metadata(
                    &mut *tx,
                    Some(company_id),
                    Some(actor_user_id),
                    "apply_opening_cp38",
                    "employee_cp38_directive",
                    Some(record.id),
                    None,
                    Some(serde_json::to_value(&record).unwrap_or_default()),
                    Some(&format!(
                        "Applied staged CP38 directive '{}' from opening balance batch {}",
                        record.directive_reference, batch_id
                    )),
                    audit_meta,
                )
                .await?;
            }
        }

        if let Some(lbs) = eff.leave_balances {
            for lb in lbs {
                let lt = resolve_leave_type(&company_leave_types, &lb.leave_type_code).ok_or_else(
                    || {
                        AppError::BadRequest(format!(
                            "Staged leave type '{}' is no longer active",
                            lb.leave_type_code
                        ))
                    },
                )?;
                leave_balances::upsert_opening_balance(
                    &mut *tx,
                    emp_id,
                    lt.id,
                    reconciled.tax_year,
                    lb.entitled_days,
                    lb.taken_days,
                    lb.carried_forward,
                )
                .await?;
                audit_service::log_action_with_metadata(
                    &mut *tx,
                    Some(company_id),
                    Some(actor_user_id),
                    "apply_opening_leave_balance",
                    "leave_balance",
                    Some(emp_id),
                    None,
                    Some(serde_json::json!({
                        "batch_id": batch_id,
                        "employee_id": emp_id,
                        "leave_type_id": lt.id,
                        "tax_year": reconciled.tax_year,
                        "entitled_days": lb.entitled_days,
                        "taken_days": lb.taken_days,
                        "carried_forward": lb.carried_forward,
                    })),
                    Some(&format!(
                        "Applied staged leave balance '{}' ({}) from opening balance batch {}",
                        lt.name, reconciled.tax_year, batch_id
                    )),
                    audit_meta,
                )
                .await?;
            }
        }
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "reconcile_opening_balances",
        "opening_balance_batch",
        Some(batch_id),
        Some(serde_json::to_value(&old_batch).unwrap_or_default()),
        Some(serde_json::to_value(&reconciled).unwrap_or_default()),
        Some(&format!(
            "Reconciled opening balance batch for tax year {} through month {}",
            reconciled.tax_year, reconciled.as_of_month
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(reconciled)
}

pub async fn discard_draft_batch(
    pool: &PgPool,
    company_id: Uuid,
    batch_id: Uuid,
    actor_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let initial = opening_balances::get_batch(pool, batch_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Opening balance batch not found".into()))?;

    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, initial.tax_year).await?;

    let old_batch = opening_balances::get_batch_locked(&mut *tx, batch_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Opening balance batch not found".into()))?;

    if old_batch.status != "draft" {
        return Err(AppError::BadRequest(format!(
            "Only draft opening balance batches can be discarded (current status: '{}')",
            old_batch.status
        )));
    }

    let deleted = opening_balances::delete_draft_batch(&mut *tx, batch_id, company_id).await?;
    if deleted == 0 {
        return Err(AppError::BadRequest(
            "Opening balance batch could not be discarded".into(),
        ));
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "discard_opening_balance_batch",
        "payroll_opening_balance_batch",
        Some(batch_id),
        Some(serde_json::json!({
            "tax_year": old_batch.tax_year,
            "as_of_month": old_batch.as_of_month,
            "source_system": old_batch.source_system,
            "employee_count": old_batch.employee_count,
        })),
        None,
        Some(&format!(
            "Discarded draft opening balance batch for tax year {} (as of month {})",
            old_batch.tax_year, old_batch.as_of_month
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(())
}

pub const TP1_RELIEF_CATALOG: &[Tp1CatalogItem] = &[
    Tp1CatalogItem {
        code: "PARENTS_MEDICAL",
        label: "Medical treatment, special needs & carer expenses for parents",
        annual_cap_sen: Some(800_000),
    },
    Tp1CatalogItem {
        code: "BASIC_EQUIPMENT",
        label: "Basic supporting equipment for disabled self, spouse, child or parent",
        annual_cap_sen: Some(600_000),
    },
    Tp1CatalogItem {
        code: "EDUCATION_SELF",
        label: "Education fees (self)",
        annual_cap_sen: Some(700_000),
    },
    Tp1CatalogItem {
        code: "MEDICAL_SERIOUS",
        label: "Medical expenses for serious diseases, fertility & vaccination",
        annual_cap_sen: Some(1_000_000),
    },
    Tp1CatalogItem {
        code: "LIFESTYLE",
        label: "Lifestyle (books, PC, smartphone, internet, skill courses)",
        annual_cap_sen: Some(250_000),
    },
    Tp1CatalogItem {
        code: "LIFESTYLE_SPORTS",
        label: "Additional lifestyle for sports equipment & facility rental",
        annual_cap_sen: Some(100_000),
    },
    Tp1CatalogItem {
        code: "BREASTFEEDING",
        label: "Purchase of breastfeeding equipment (once every 2 years)",
        annual_cap_sen: Some(100_000),
    },
    Tp1CatalogItem {
        code: "CHILDCARE",
        label: "Child care fees to a registered child care centre / kindergarten",
        annual_cap_sen: Some(300_000),
    },
    Tp1CatalogItem {
        code: "SSPN",
        label: "Net deposit in Skim Simpanan Pendidikan Nasional (SSPN)",
        annual_cap_sen: Some(800_000),
    },
    Tp1CatalogItem {
        code: "LIFE_INSURANCE_EPF",
        label: "Additional life insurance / takaful premiums (non-public servant)",
        annual_cap_sen: Some(300_000),
    },
    Tp1CatalogItem {
        code: "PRS_ANNUITY",
        label: "Private Retirement Scheme (PRS) and deferred annuity",
        annual_cap_sen: Some(300_000),
    },
    Tp1CatalogItem {
        code: "EDUCATION_MEDICAL_INSURANCE",
        label: "Education and medical insurance",
        annual_cap_sen: Some(400_000),
    },
    Tp1CatalogItem {
        code: "EV_CHARGING",
        label: "Electric vehicle charging facilities & domestic food waste composter",
        annual_cap_sen: Some(250_000),
    },
    Tp1CatalogItem {
        code: "OTHER_TP1",
        label: "Other LHDN Borang TP1 allowable deduction",
        annual_cap_sen: None,
    },
];

pub fn get_tp1_catalog() -> &'static [Tp1CatalogItem] {
    TP1_RELIEF_CATALOG
}

pub async fn create_tp1_claim(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    actor_user_id: Uuid,
    hide_archived: bool,
    req: CreateTp1ClaimRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Tp1ClaimRecord> {
    if !(2000..=2200).contains(&req.tax_year) {
        return Err(AppError::BadRequest(
            "tax_year must be between 2000 and 2200".into(),
        ));
    }
    if !(1..=12).contains(&req.claim_month) {
        return Err(AppError::BadRequest(
            "claim_month must be between 1 and 12".into(),
        ));
    }
    let code = req.relief_code.trim();
    if code.is_empty() {
        return Err(AppError::BadRequest("relief_code is required".into()));
    }
    if req.amount_sen <= 0 || req.amount_sen > MAX_MONEY_SEN {
        return Err(AppError::BadRequest(format!(
            "TP1 relief amount_sen must be between 1 and {} sen",
            MAX_MONEY_SEN
        )));
    }

    let mut tx = pool.begin().await?;
    ensure_not_self_targeted_unless_super_admin(
        &mut tx,
        actor_user_id,
        employee_id,
        company_id,
        "You cannot record a TP1 tax relief claim on your own employee record",
    )
    .await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, req.tax_year).await?;
    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        req.tax_year,
        req.claim_month - 1,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot record TP1 claim for {:02}/{}: committed payroll runs already exist for this period or later",
            req.claim_month, req.tax_year
        )));
    }
    let (full_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let catalog_match = TP1_RELIEF_CATALOG
        .iter()
        .find(|item| item.code.eq_ignore_ascii_case(code));
    let canonical_code = catalog_match.map(|item| item.code).unwrap_or(code);
    if let Some(cap) = catalog_match.and_then(|item| item.annual_cap_sen) {
        let existing_total = opening_balances::sum_tp1_for_code_in_year(
            &mut *tx,
            company_id,
            employee_id,
            req.tax_year,
            canonical_code,
        )
        .await?;
        if existing_total.saturating_add(req.amount_sen) > cap {
            return Err(AppError::BadRequest(format!(
                "TP1 claim '{}' exceeds annual statutory limit of RM {:.2} (existing YTD RM {:.2})",
                canonical_code,
                cap as f64 / 100.0,
                existing_total as f64 / 100.0
            )));
        }
    }

    let record = opening_balances::insert_tp1_claim(
        &mut *tx,
        Uuid::now_v7(),
        company_id,
        employee_id,
        req.tax_year,
        req.claim_month,
        canonical_code,
        req.amount_sen,
        req.description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        req.source_reference
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        actor_user_id,
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "create_tp1_claim",
        "employee_tp1_claim",
        Some(record.id),
        None,
        Some(serde_json::to_value(&record).unwrap_or_default()),
        Some(&format!(
            "Recorded TP1 claim '{}' ({} sen) for {} {} ({:02}/{})",
            code, req.amount_sen, emp_no, full_name, req.claim_month, req.tax_year
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(record)
}

pub async fn list_tp1_claims(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
    tax_year: Option<i32>,
) -> AppResult<Vec<Tp1ClaimRecord>> {
    if employees::name_and_number_visible(pool, employee_id, company_id, hide_archived)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    opening_balances::list_tp1_claims(pool, company_id, employee_id, tax_year).await
}

pub async fn delete_tp1_claim(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    claim_id: Uuid,
    actor_user_id: Uuid,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let (full_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    ensure_not_self_targeted_unless_super_admin(
        &mut tx,
        actor_user_id,
        employee_id,
        company_id,
        "You cannot delete a TP1 tax relief claim on your own employee record",
    )
    .await?;
    let claim = opening_balances::get_tp1_claim(&mut *tx, claim_id, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("TP1 claim not found for employee".into()))?;

    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, claim.tax_year).await?;
    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        claim.tax_year,
        claim.claim_month - 1,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot delete TP1 claim '{}' for {:02}/{}: committed payroll runs already cover this period",
            claim.relief_code, claim.claim_month, claim.tax_year
        )));
    }

    let deleted =
        opening_balances::delete_tp1_claim(&mut *tx, claim_id, employee_id, company_id).await?;
    if deleted == 0 {
        return Err(AppError::NotFound(
            "TP1 claim not found for employee".into(),
        ));
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "delete_tp1_claim",
        "employee_tp1_claim",
        Some(claim_id),
        Some(serde_json::to_value(&claim).unwrap_or_default()),
        None,
        Some(&format!(
            "Deleted TP1 claim '{}' ({} sen) for {} {} ({:02}/{})",
            claim.relief_code,
            claim.amount_sen,
            emp_no,
            full_name,
            claim.claim_month,
            claim.tax_year
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn create_cp38_directive(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    actor_user_id: Uuid,
    hide_archived: bool,
    req: CreateCp38DirectiveRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Cp38DirectiveRecord> {
    if !(2000..=2200).contains(&req.tax_year) {
        return Err(AppError::BadRequest(
            "tax_year must be between 2000 and 2200".into(),
        ));
    }
    let reference = req.directive_reference.trim();
    if reference.is_empty() {
        return Err(AppError::BadRequest(
            "directive_reference is required".into(),
        ));
    }
    if req.monthly_amount <= 0 || req.monthly_amount > MAX_MONEY_SEN {
        return Err(AppError::BadRequest(format!(
            "CP38 monthly_amount must be between 1 and {} sen",
            MAX_MONEY_SEN
        )));
    }
    if !(1..=12).contains(&req.start_month)
        || !(1..=12).contains(&req.end_month)
        || req.end_month < req.start_month
    {
        return Err(AppError::BadRequest(
            "start_month and end_month must be between 1 and 12 with end_month >= start_month"
                .into(),
        ));
    }

    let mut tx = pool.begin().await?;
    ensure_not_self_targeted_unless_super_admin(
        &mut tx,
        actor_user_id,
        employee_id,
        company_id,
        "You cannot record a CP38 directive on your own employee record",
    )
    .await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, req.tax_year).await?;
    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        req.tax_year,
        req.start_month - 1,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot create CP38 directive starting {:02}/{}: committed payroll runs already exist for this period or later",
            req.start_month, req.tax_year
        )));
    }
    let (full_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let record = opening_balances::insert_cp38_directive(
        &mut *tx,
        Uuid::now_v7(),
        company_id,
        employee_id,
        req.tax_year,
        reference,
        req.monthly_amount,
        req.start_month,
        req.end_month,
        req.notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        actor_user_id,
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "create_cp38_directive",
        "employee_cp38_directive",
        Some(record.id),
        None,
        Some(serde_json::to_value(&record).unwrap_or_default()),
        Some(&format!(
            "Recorded CP38 directive '{}' ({} sen/mo) for {} {} ({:02}-{:02}/{})",
            reference,
            req.monthly_amount,
            emp_no,
            full_name,
            req.start_month,
            req.end_month,
            req.tax_year
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(record)
}

pub async fn list_cp38_directives(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
    tax_year: Option<i32>,
) -> AppResult<Vec<Cp38DirectiveRecord>> {
    if employees::name_and_number_visible(pool, employee_id, company_id, hide_archived)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    opening_balances::list_cp38_directives(pool, company_id, employee_id, tax_year).await
}

pub async fn deactivate_cp38_directive(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    directive_id: Uuid,
    actor_user_id: Uuid,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Cp38DirectiveRecord> {
    let mut tx = pool.begin().await?;
    if employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    ensure_not_self_targeted_unless_super_admin(
        &mut tx,
        actor_user_id,
        employee_id,
        company_id,
        "You cannot deactivate a CP38 directive on your own employee record",
    )
    .await?;
    let updated = opening_balances::deactivate_cp38_directive(
        &mut *tx,
        directive_id,
        employee_id,
        company_id,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Active CP38 directive not found for employee".into()))?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, updated.tax_year).await?;
    if opening_balances::has_committed_run_for_tax_year(
        &mut *tx,
        company_id,
        updated.tax_year,
        updated.end_month - 1,
    )
    .await?
    {
        return Err(AppError::Conflict(format!(
            "Cannot deactivate CP38 directive '{}': committed payroll runs already cover through {:02}/{}",
            updated.directive_reference, updated.end_month, updated.tax_year
        )));
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "deactivate_cp38_directive",
        "employee_cp38_directive",
        Some(directive_id),
        None,
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some(&format!(
            "Deactivated CP38 directive '{}' for tax year {}",
            updated.directive_reference, updated.tax_year
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}
