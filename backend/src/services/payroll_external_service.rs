//! Auditable external-verified payroll import (contingency when automatic PCB
//! is disabled) and non-destructive parallel-run comparison against the engine.

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::crypto::hex_encode;
use crate::core::error::{AppError, AppResult};
use crate::models::payroll::{
    ImportExternalPayrollRequest, MAX_MONEY_SEN, ParallelValidateEmployeeDiff,
    ParallelValidatePayrollResponse, PayrollItemBatchInsert, PayrollPreviewEmployee,
    PayrollSummary, PayslipLine, YtdTotals,
};
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::{
    claims, employees, opening_balances, overtime_applications, payroll_entries, payroll_groups,
    payroll_item_details, payroll_items, payroll_runs,
};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{payroll_engine, payroll_service};

type EmployeeBankSnapshot = (Option<String>, Option<String>, Option<String>);

fn checked_add(a: i64, b: i64, ctx: &str) -> AppResult<i64> {
    a.checked_add(b)
        .ok_or_else(|| AppError::BadRequest(format!("Payroll calculation overflow in {ctx}")))
}

fn checked_sub(a: i64, b: i64, ctx: &str) -> AppResult<i64> {
    a.checked_sub(b)
        .ok_or_else(|| AppError::BadRequest(format!("Payroll calculation overflow in {ctx}")))
}

fn period_bounds(year: i32, month: i32) -> AppResult<(Date, Date)> {
    let month_u32 = u32::try_from(month)
        .ok()
        .filter(|m| (1..=12).contains(m))
        .ok_or_else(|| AppError::BadRequest(format!("Invalid period month: {month}")))?;
    let start = crate::core::datetime::ymd(year, month_u32, 1)
        .ok_or_else(|| AppError::BadRequest("Invalid period".into()))?;
    let end = if month == 12 {
        crate::core::datetime::ymd(year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(year, month_u32 + 1, 1)
    }
    .and_then(|d| d.previous_day())
    .ok_or_else(|| AppError::BadRequest("Invalid period".into()))?;
    Ok((start, end))
}

/// Record an independently reviewed external payroll calculation as a
/// `processed` run (`calculation_mode = 'external_verified'`), preserving full
/// statutory, YTD, and audit evidence and requiring four-eyes approval before payment.
pub async fn import_external_verified_run(
    pool: &PgPool,
    company_id: Uuid,
    actor_user_id: Uuid,
    req: ImportExternalPayrollRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollSummary> {
    let source_system = req.external_source_system.trim();
    if source_system.is_empty() {
        return Err(AppError::BadRequest(
            "external_source_system is required".into(),
        ));
    }
    if req.items.is_empty() {
        return Err(AppError::BadRequest(
            "At least one payroll item is required for external import".into(),
        ));
    }

    let (period_start, period_end) = period_bounds(req.period_year, req.period_month)?;
    let pay_date = req.pay_date.unwrap_or_else(|| {
        crate::core::datetime::ymd(req.period_year, req.period_month as u32, 28)
            .unwrap_or(period_end)
    });
    let tax_year = req.tax_year.unwrap_or_else(|| pay_date.year());
    let contribution_year = req.contribution_year.unwrap_or(req.period_year);
    let contribution_month = req.contribution_month.unwrap_or(req.period_month);

    if !(2000..=2200).contains(&tax_year) || !(2000..=2200).contains(&contribution_year) {
        return Err(AppError::BadRequest(
            "tax_year and contribution_year must be between 2000 and 2200".into(),
        ));
    }
    if !(1..=12).contains(&contribution_month) {
        return Err(AppError::BadRequest(
            "contribution_month must be between 1 and 12".into(),
        ));
    }

    let source_sha256 = match req
        .external_source_sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let normalized = raw.to_ascii_lowercase();
            if normalized.len() != 64 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(AppError::BadRequest(
                    "external_source_sha256 must be a 64-character hexadecimal SHA-256 digest"
                        .into(),
                ));
            }
            normalized
        }
        None => {
            let mut hasher = Sha256::new();
            hasher.update(source_system.as_bytes());
            hasher.update(req.period_year.to_be_bytes());
            hasher.update(req.period_month.to_be_bytes());
            hasher.update(req.items.len().to_be_bytes());
            for item in &req.items {
                hasher.update(item.employee_id.as_bytes());
                hasher.update(item.gross_salary.to_be_bytes());
                hasher.update(item.pcb_amount.to_be_bytes());
                hasher.update(item.cp38_amount.to_be_bytes());
                hasher.update(item.net_salary.to_be_bytes());
            }
            hex_encode(&hasher.finalize())
        }
    };

    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, tax_year).await?;

    let valid_groups = payroll_groups::list_ids_for_company(&mut *tx, company_id).await?;
    if !valid_groups.contains(&req.payroll_group_id) {
        return Err(AppError::NotFound("Payroll group not found".into()));
    }

    if payroll_runs::count_active_for_period(
        &mut *tx,
        company_id,
        req.payroll_group_id,
        req.period_year,
        req.period_month,
    )
    .await?
        > 0
    {
        return Err(AppError::Conflict(
            "Payroll already exists for this period. Delete the eligible existing run first."
                .into(),
        ));
    }

    if opening_balances::has_unreconciled_draft_for_year(&mut *tx, company_id, tax_year).await? {
        return Err(AppError::Validation(format!(
            "Payroll cannot be imported for tax year {tax_year}: an unreconciled opening balance batch exists. Reconcile or supersede it first."
        )));
    }

    let roster = employees::list_company_import_refs(&mut *tx, company_id).await?;
    let bank_map: HashMap<Uuid, EmployeeBankSnapshot> = roster
        .into_iter()
        .map(|(id, _, _, bank_name, bank_acct, bank_type)| (id, (bank_name, bank_acct, bank_type)))
        .collect();

    let mut seen_ids = HashSet::with_capacity(req.items.len());
    let mut employee_ids = Vec::with_capacity(req.items.len());
    for item in &req.items {
        if !bank_map.contains_key(&item.employee_id) {
            return Err(AppError::BadRequest(format!(
                "Employee {} does not belong to this company or is deleted",
                item.employee_id
            )));
        }
        if !seen_ids.insert(item.employee_id) {
            return Err(AppError::BadRequest(format!(
                "Duplicate employee {} in external payroll import",
                item.employee_id
            )));
        }
        employee_ids.push(item.employee_id);
    }

    employees::lock_many_for_update(&mut *tx, &employee_ids, company_id).await?;

    let (staged_entry_ids, staged_claim_ids, staged_overtime_ids) = if req.consume_staged_inputs {
        claims::lock_payable(&mut *tx, &employee_ids, company_id, period_end).await?;
        overtime_applications::lock_payable(&mut *tx, &employee_ids, company_id, period_end)
            .await?;
        let entries = payroll_reads::lock_and_load_staged_entries_for_run(
            &mut *tx,
            &employee_ids,
            req.period_year,
            req.period_month,
        )
        .await?;
        let payable_claims =
            payroll_reads::payable_claims(&mut *tx, &employee_ids, company_id, period_end).await?;
        let payable_ot = payroll_reads::payable_overtime_applications(
            &mut *tx,
            &employee_ids,
            company_id,
            period_end,
        )
        .await?;
        (
            entries.into_iter().map(|e| e.id).collect::<Vec<_>>(),
            payable_claims.into_iter().map(|c| c.id).collect::<Vec<_>>(),
            payable_ot.into_iter().map(|o| o.id).collect::<Vec<_>>(),
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };

    let later_runs = payroll_reads::employees_with_later_committed_run(
        &mut *tx,
        &employee_ids,
        company_id,
        tax_year,
        req.period_year,
        req.period_month,
    )
    .await?;
    if !later_runs.is_empty() {
        return Err(AppError::Conflict(
            "External payroll cannot be imported behind a later committed run in the same tax year"
                .into(),
        ));
    }

    let same_period = payroll_reads::employees_already_paid_in_period(
        &mut *tx,
        &employee_ids,
        company_id,
        req.period_year,
        req.period_month,
        None,
    )
    .await?;
    if !same_period.is_empty() {
        return Err(AppError::Conflict(
            "One or more employees already belong to another active run in this period".into(),
        ));
    }

    let mut ytd_map: HashMap<Uuid, YtdTotals> = HashMap::new();
    for r in payroll_reads::payroll_ytd(
        &mut *tx,
        company_id,
        &employee_ids,
        tax_year,
        req.period_year,
        req.period_month,
    )
    .await?
    {
        ytd_map.insert(
            r.employee_id,
            (
                r.gross,
                r.pcb,
                r.epf,
                r.socso,
                r.eis,
                r.zakat,
                r.net,
                r.lindung_24h,
                r.cp38,
            ),
        );
    }

    for ob in opening_balances::reconciled_ytd_for_employees(
        &mut *tx,
        company_id,
        &employee_ids,
        tax_year,
        req.period_year,
        req.period_month,
    )
    .await?
    {
        let entry = ytd_map
            .entry(ob.employee_id)
            .or_insert((0, 0, 0, 0, 0, 0, 0, 0, 0));
        entry.0 = checked_add(entry.0, ob.gross_ytd, "opening_gross_ytd")?;
        entry.1 = checked_add(entry.1, ob.pcb_ytd, "opening_pcb_ytd")?;
        entry.2 = checked_add(entry.2, ob.epf_employee_ytd, "opening_epf_ytd")?;
        entry.3 = checked_add(entry.3, ob.socso_employee_ytd, "opening_socso_ytd")?;
        entry.4 = checked_add(entry.4, ob.eis_employee_ytd, "opening_eis_ytd")?;
        entry.5 = checked_add(entry.5, ob.zakat_ytd, "opening_zakat_ytd")?;
        entry.6 = checked_add(entry.6, ob.net_ytd, "opening_net_ytd")?;
        entry.7 = checked_add(
            entry.7,
            ob.lindung_24h_employee_ytd,
            "opening_lindung_24h_ytd",
        )?;
        entry.8 = checked_add(entry.8, ob.cp38_ytd, "opening_cp38_ytd")?;
    }

    let mut total_gross = 0i64;
    let mut total_net = 0i64;
    let mut total_employer_cost = 0i64;
    let mut total_epf_ee = 0i64;
    let mut total_epf_er = 0i64;
    let mut total_socso_ee = 0i64;
    let mut total_socso_er = 0i64;
    let mut total_eis_ee = 0i64;
    let mut total_eis_er = 0i64;
    let mut total_lindung_24h_ee = 0i64;
    let mut total_pcb = 0i64;
    let mut total_cp38 = 0i64;
    let mut total_zakat = 0i64;

    let mut batch_rows = Vec::with_capacity(req.items.len());
    let mut all_lines: Vec<(Uuid, PayslipLine)> = Vec::new();

    for item in &req.items {
        for (name, val) in [
            ("basic_salary", item.basic_salary),
            ("total_allowances", item.total_allowances),
            ("total_overtime", item.total_overtime),
            ("total_bonus", item.total_bonus),
            ("total_commission", item.total_commission),
            ("total_claims", item.total_claims),
            ("gross_salary", item.gross_salary),
            ("epf_employee", item.epf_employee),
            ("epf_employer", item.epf_employer),
            ("socso_employee", item.socso_employee),
            ("socso_employer", item.socso_employer),
            ("eis_employee", item.eis_employee),
            ("eis_employer", item.eis_employer),
            ("lindung_24h_employee", item.lindung_24h_employee),
            ("pcb_amount", item.pcb_amount),
            ("cp38_amount", item.cp38_amount),
            ("zakat_amount", item.zakat_amount),
            ("ptptn_amount", item.ptptn_amount),
            ("tabung_haji_amount", item.tabung_haji_amount),
            ("total_other_deductions", item.total_other_deductions),
            ("total_deductions", item.total_deductions),
            ("net_salary", item.net_salary),
        ] {
            if !(0..=MAX_MONEY_SEN).contains(&val) {
                return Err(AppError::BadRequest(format!(
                    "Employee {}: {} must be between 0 and {} sen",
                    item.employee_id, name, MAX_MONEY_SEN
                )));
            }
        }
        if let Some(ec) = item.employer_cost
            && !(0..=MAX_MONEY_SEN).contains(&ec)
        {
            return Err(AppError::BadRequest(format!(
                "Employee {}: employer_cost must be between 0 and {} sen",
                item.employee_id, MAX_MONEY_SEN
            )));
        }
        if let Some(tg) = item.taxable_gross
            && !(0..=MAX_MONEY_SEN).contains(&tg)
        {
            return Err(AppError::BadRequest(format!(
                "Employee {}: taxable_gross must be between 0 and {} sen",
                item.employee_id, MAX_MONEY_SEN
            )));
        }

        let ded_components = [
            item.epf_employee,
            item.socso_employee,
            item.eis_employee,
            item.lindung_24h_employee,
            item.pcb_amount,
            item.cp38_amount,
            item.zakat_amount,
            item.ptptn_amount,
            item.tabung_haji_amount,
            item.total_other_deductions,
        ]
        .into_iter()
        .try_fold(0i64, |acc, v| checked_add(acc, v, "external_deductions"))?;

        if ded_components != item.total_deductions {
            return Err(AppError::BadRequest(format!(
                "Employee {}: deduction components sum ({}) differs from total_deductions ({})",
                item.employee_id, ded_components, item.total_deductions
            )));
        }

        let gross_plus_claims =
            checked_add(item.gross_salary, item.total_claims, "gross_plus_claims")?;
        let expected_net = checked_sub(gross_plus_claims, item.total_deductions, "net_salary")?;
        if expected_net != item.net_salary {
            return Err(AppError::BadRequest(format!(
                "Employee {}: gross + claims - total_deductions ({}) differs from net_salary ({})",
                item.employee_id, expected_net, item.net_salary
            )));
        }

        let employer_cost = match item.employer_cost {
            Some(ec) => ec,
            None => {
                let s = checked_add(item.gross_salary, item.epf_employer, "employer_cost")?;
                let s = checked_add(s, item.socso_employer, "employer_cost")?;
                checked_add(s, item.eis_employer, "employer_cost")?
            }
        };
        let taxable_gross = item.taxable_gross.unwrap_or(item.gross_salary);
        if taxable_gross > item.gross_salary {
            return Err(AppError::BadRequest(format!(
                "Employee {}: taxable_gross ({}) cannot exceed gross_salary ({})",
                item.employee_id, taxable_gross, item.gross_salary
            )));
        }

        let (
            prev_gross,
            prev_pcb,
            prev_epf,
            prev_socso,
            prev_eis,
            prev_zakat,
            prev_net,
            prev_lindung,
            prev_cp38,
        ) = *ytd_map
            .get(&item.employee_id)
            .unwrap_or(&(0, 0, 0, 0, 0, 0, 0, 0, 0));

        let item_id = Uuid::now_v7();
        let (bank_name, bank_account_number, bank_account_type) = bank_map
            .get(&item.employee_id)
            .cloned()
            .unwrap_or((None, None, None));

        batch_rows.push(PayrollItemBatchInsert {
            id: item_id,
            employee_id: item.employee_id,
            basic_salary: item.basic_salary,
            gross_salary: item.gross_salary,
            taxable_gross,
            total_allowances: item.total_allowances,
            total_overtime: item.total_overtime,
            total_claims: item.total_claims,
            epf_employee: item.epf_employee,
            epf_employer: item.epf_employer,
            socso_employee: item.socso_employee,
            socso_employer: item.socso_employer,
            eis_employee: item.eis_employee,
            eis_employer: item.eis_employer,
            lindung_24h_employee: item.lindung_24h_employee,
            pcb_amount: item.pcb_amount,
            cp38_amount: item.cp38_amount,
            zakat_amount: item.zakat_amount,
            ptptn_amount: item.ptptn_amount,
            tabung_haji_amount: item.tabung_haji_amount,
            total_other_deductions: item.total_other_deductions,
            total_deductions: item.total_deductions,
            net_salary: item.net_salary,
            employer_cost,
            ytd_gross: checked_add(prev_gross, item.gross_salary, "ytd_gross")?,
            ytd_epf_employee: checked_add(prev_epf, item.epf_employee, "ytd_epf")?,
            ytd_pcb: checked_add(prev_pcb, item.pcb_amount, "ytd_pcb")?,
            ytd_socso_employee: checked_add(prev_socso, item.socso_employee, "ytd_socso")?,
            ytd_eis_employee: checked_add(prev_eis, item.eis_employee, "ytd_eis")?,
            ytd_lindung_24h_employee: checked_add(
                prev_lindung,
                item.lindung_24h_employee,
                "ytd_lindung_24h",
            )?,
            ytd_cp38: checked_add(prev_cp38, item.cp38_amount, "ytd_cp38")?,
            ytd_zakat: checked_add(prev_zakat, item.zakat_amount, "ytd_zakat")?,
            ytd_net: checked_add(prev_net, item.net_salary, "ytd_net")?,
            total_bonus: item.total_bonus,
            total_commission: item.total_commission,
            working_days: None,
            days_worked: None,
            is_prorated: false,
            unpaid_leave_deduction: 0,
            unpaid_leave_days: rust_decimal::Decimal::ZERO,
            epf_wage: taxable_gross,
            socso_wage: taxable_gross,
            eis_wage: taxable_gross,
            hrdf_wage: taxable_gross,
            hrdf_levy: 0,
            bank_name,
            bank_account_number,
            bank_account_type,
        });

        let lines = vec![
            PayslipLine::earning(
                "basic_salary",
                "Basic salary (external verified)",
                item.basic_salary,
            ),
            PayslipLine::earning("allowance", "Allowances", item.total_allowances),
            PayslipLine::earning("bonus", "Bonus", item.total_bonus),
            PayslipLine::earning("commission", "Commission", item.total_commission),
            PayslipLine::earning("overtime", "Overtime", item.total_overtime),
            PayslipLine::earning(
                "claim_reimbursement",
                "Claims reimbursement",
                item.total_claims,
            )
            .taxable(false),
            PayslipLine::deduction("epf", "EPF (employee)", item.epf_employee).statutory(),
            PayslipLine::deduction("socso", "SOCSO (employee)", item.socso_employee).statutory(),
            PayslipLine::deduction("eis", "EIS (employee)", item.eis_employee).statutory(),
            PayslipLine::deduction(
                "lindung_24h",
                "LINDUNG 24 JAM (SKBBK)",
                item.lindung_24h_employee,
            )
            .statutory(),
            PayslipLine::deduction("pcb", "PCB (monthly tax deduction)", item.pcb_amount)
                .statutory(),
            PayslipLine::deduction("cp38", "CP38 tax arrears deduction", item.cp38_amount)
                .statutory(),
            PayslipLine::deduction("zakat", "Zakat", item.zakat_amount),
            PayslipLine::deduction("ptptn", "PTPTN", item.ptptn_amount),
            PayslipLine::deduction("tabung_haji", "Tabung Haji", item.tabung_haji_amount),
            PayslipLine::deduction(
                "other_deduction",
                "Other deductions",
                item.total_other_deductions,
            ),
        ];
        for l in lines {
            if l.amount != 0 || l.item_type == "basic_salary" {
                all_lines.push((item_id, l));
            }
        }

        total_gross = checked_add(total_gross, item.gross_salary, "total_gross")?;
        total_net = checked_add(total_net, item.net_salary, "total_net")?;
        total_employer_cost = checked_add(total_employer_cost, employer_cost, "employer_cost")?;
        total_epf_ee = checked_add(total_epf_ee, item.epf_employee, "total_epf_ee")?;
        total_epf_er = checked_add(total_epf_er, item.epf_employer, "total_epf_er")?;
        total_socso_ee = checked_add(total_socso_ee, item.socso_employee, "total_socso_ee")?;
        total_socso_er = checked_add(total_socso_er, item.socso_employer, "total_socso_er")?;
        total_eis_ee = checked_add(total_eis_ee, item.eis_employee, "total_eis_ee")?;
        total_eis_er = checked_add(total_eis_er, item.eis_employer, "total_eis_er")?;
        total_lindung_24h_ee = checked_add(
            total_lindung_24h_ee,
            item.lindung_24h_employee,
            "total_lindung_24h_ee",
        )?;
        total_pcb = checked_add(total_pcb, item.pcb_amount, "total_pcb")?;
        total_cp38 = checked_add(total_cp38, item.cp38_amount, "total_cp38")?;
        total_zakat = checked_add(total_zakat, item.zakat_amount, "total_zakat")?;
    }

    let run_id = Uuid::now_v7();
    let review_notes = req
        .external_review_notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let run_notes = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    payroll_runs::insert_external_run(
        &mut *tx,
        run_id,
        company_id,
        req.payroll_group_id,
        req.period_year,
        req.period_month,
        tax_year,
        contribution_year,
        contribution_month,
        period_start,
        period_end,
        pay_date,
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_ee,
        total_epf_er,
        total_socso_ee,
        total_socso_er,
        total_eis_ee,
        total_eis_er,
        total_lindung_24h_ee,
        total_pcb,
        total_cp38,
        total_zakat,
        req.items.len() as i32,
        source_system,
        &source_sha256,
        review_notes,
        actor_user_id,
        run_notes,
    )
    .await?;

    payroll_items::insert_batch(&mut tx, run_id, &batch_rows).await?;
    let line_refs: Vec<(Uuid, &PayslipLine)> = all_lines.iter().map(|(id, l)| (*id, l)).collect();
    payroll_item_details::insert_lines_batch(&mut tx, &line_refs).await?;

    if !staged_entry_ids.is_empty() {
        let updated_entries =
            payroll_entries::mark_processed(&mut *tx, run_id, &staged_entry_ids).await?;
        if updated_entries != staged_entry_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more staged payroll entries were processed concurrently. Please retry."
                    .into(),
            ));
        }
    }
    if !staged_claim_ids.is_empty() {
        let paid_claims = claims::mark_paid(&mut *tx, run_id, &staged_claim_ids).await?;
        if paid_claims != staged_claim_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more approved claims were claimed by another run concurrently. Please retry."
                    .into(),
            ));
        }
    }
    if !staged_overtime_ids.is_empty() {
        let paid_ot =
            overtime_applications::mark_paid(&mut *tx, run_id, &staged_overtime_ids).await?;
        if paid_ot != staged_overtime_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more approved overtime applications were claimed by another run concurrently. Please retry."
                    .into(),
            ));
        }
        payroll_entries::mark_processed_for_overtime_ids(&mut *tx, run_id, &staged_overtime_ids)
            .await?;
    }

    payroll_runs::set_calculation_snapshot(
        &mut *tx,
        run_id,
        serde_json::json!({
            "calculation_mode": "external_verified",
            "external_source_system": source_system,
            "external_source_sha256": source_sha256,
            "external_review_notes": review_notes,
            "pay_date": pay_date,
            "tax_year": tax_year,
            "contribution_year": contribution_year,
            "contribution_month": contribution_month,
        }),
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_user_id),
        "import_external_payroll",
        "payroll_run",
        Some(run_id),
        None,
        Some(serde_json::json!({
            "period_year": req.period_year,
            "period_month": req.period_month,
            "tax_year": tax_year,
            "contribution_year": contribution_year,
            "contribution_month": contribution_month,
            "external_source_system": source_system,
            "external_source_sha256": source_sha256,
            "employee_count": req.items.len(),
            "total_gross": total_gross,
            "total_net": total_net,
            "total_pcb": total_pcb,
        })),
        Some(&format!(
            "Imported externally verified payroll for {:02}/{} from {}",
            req.period_month, req.period_year, source_system
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    payroll_service::get_summary(pool, company_id, run_id).await
}

/// Compare an existing stored run against a non-destructive engine dry-run
/// (`preview_payroll_with_dimensions`) for parallel-run validation.
pub async fn parallel_validate_run(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
) -> AppResult<ParallelValidatePayrollResponse> {
    let run = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    let stored_items = payroll_items::list_for_run(pool, run_id).await?;
    let roster = employees::list_company_import_refs(pool, company_id).await?;
    let names: HashMap<Uuid, (String, String)> = roster
        .into_iter()
        .map(|(id, num, name, _, _, _)| (id, (num, name)))
        .collect();

    let preview = payroll_engine::preview_payroll_with_dimensions(
        pool,
        company_id,
        run.payroll_group_id,
        run.period_year,
        run.period_month,
        run.pay_date,
        Some(run.tax_year),
        Some(run.contribution_year),
        Some(run.contribution_month),
    )
    .await?;

    let stored_emp_ids: HashSet<Uuid> = stored_items.iter().map(|i| i.employee_id).collect();
    let blocking: Vec<_> = preview
        .blocking
        .into_iter()
        .filter(|d| {
            d.code != "duplicate_period"
                && !(d.code == "already_paid_in_period"
                    && d.employee_id.is_some_and(|id| stored_emp_ids.contains(&id)))
        })
        .collect();

    if !blocking.is_empty() {
        return Ok(ParallelValidatePayrollResponse {
            payroll_run_id: run.id,
            period_year: run.period_year,
            period_month: run.period_month,
            tax_year: run.tax_year,
            calculation_mode: run.calculation_mode,
            can_compare: false,
            blocking,
            warnings: preview.warnings,
            matched_employees: 0,
            mismatched_employees: 0,
            total_net_diff_sen: 0,
            total_pcb_diff_sen: 0,
            diffs: Vec::new(),
        });
    }

    let preview_by_emp: HashMap<Uuid, &PayrollPreviewEmployee> = preview
        .employees
        .iter()
        .map(|e| (e.employee_id, e))
        .collect();
    let mut seen = HashSet::new();
    let mut matched = 0i32;
    let mut mismatched = 0i32;
    let mut total_net_diff_sen = 0i64;
    let mut total_pcb_diff_sen = 0i64;
    let mut diffs = Vec::new();

    for item in &stored_items {
        seen.insert(item.employee_id);
        let (emp_no, emp_name) = names
            .get(&item.employee_id)
            .cloned()
            .unwrap_or_else(|| (String::new(), String::new()));
        if let Some(prev) = preview_by_emp.get(&item.employee_id) {
            let max_abs_diff = [
                checked_sub(item.gross_salary, prev.gross_salary, "diff_gross")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.epf_employee, prev.epf_employee, "diff_epf")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.socso_employee, prev.socso_employee, "diff_socso")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.eis_employee, prev.eis_employee, "diff_eis")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(
                    item.lindung_24h_employee,
                    prev.lindung_24h_employee,
                    "diff_lindung",
                )?
                .checked_abs()
                .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.pcb_amount, prev.pcb_amount, "diff_pcb")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.cp38_amount, prev.cp38_amount, "diff_cp38")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
                checked_sub(item.net_salary, prev.net_salary, "diff_net")?
                    .checked_abs()
                    .ok_or_else(|| AppError::BadRequest("Payroll diff overflow".into()))?,
            ]
            .into_iter()
            .max()
            .unwrap_or(0);

            let net_diff = checked_sub(item.net_salary, prev.net_salary, "net_diff")?;
            let pcb_diff = checked_sub(item.pcb_amount, prev.pcb_amount, "pcb_diff")?;
            total_net_diff_sen = checked_add(total_net_diff_sen, net_diff, "total_net_diff")?;
            total_pcb_diff_sen = checked_add(total_pcb_diff_sen, pcb_diff, "total_pcb_diff")?;

            if max_abs_diff == 0 && prev.error.is_none() {
                matched += 1;
            } else {
                mismatched += 1;
            }

            diffs.push(ParallelValidateEmployeeDiff {
                employee_id: item.employee_id,
                employee_number: emp_no,
                employee_name: emp_name,
                stored_gross: item.gross_salary,
                preview_gross: prev.gross_salary,
                stored_epf_employee: item.epf_employee,
                preview_epf_employee: prev.epf_employee,
                stored_socso_employee: item.socso_employee,
                preview_socso_employee: prev.socso_employee,
                stored_eis_employee: item.eis_employee,
                preview_eis_employee: prev.eis_employee,
                stored_lindung_24h_employee: item.lindung_24h_employee,
                preview_lindung_24h_employee: prev.lindung_24h_employee,
                stored_pcb: item.pcb_amount,
                preview_pcb: prev.pcb_amount,
                stored_cp38: item.cp38_amount,
                preview_cp38: prev.cp38_amount,
                stored_net: item.net_salary,
                preview_net: prev.net_salary,
                max_abs_diff_sen: max_abs_diff,
                note: prev.error.clone(),
            });
        } else {
            mismatched += 1;
            total_net_diff_sen += item.net_salary;
            total_pcb_diff_sen += item.pcb_amount;
            let max_abs_diff = item.gross_salary.abs().max(item.net_salary.abs());
            diffs.push(ParallelValidateEmployeeDiff {
                employee_id: item.employee_id,
                employee_number: emp_no,
                employee_name: emp_name,
                stored_gross: item.gross_salary,
                preview_gross: 0,
                stored_epf_employee: item.epf_employee,
                preview_epf_employee: 0,
                stored_socso_employee: item.socso_employee,
                preview_socso_employee: 0,
                stored_eis_employee: item.eis_employee,
                preview_eis_employee: 0,
                stored_lindung_24h_employee: item.lindung_24h_employee,
                preview_lindung_24h_employee: 0,
                stored_pcb: item.pcb_amount,
                preview_pcb: 0,
                stored_cp38: item.cp38_amount,
                preview_cp38: 0,
                stored_net: item.net_salary,
                preview_net: 0,
                max_abs_diff_sen: max_abs_diff,
                note: Some(
                    "Employee is present in stored run but absent from engine preview".into(),
                ),
            });
        }
    }

    for prev in &preview.employees {
        if seen.contains(&prev.employee_id) {
            continue;
        }
        mismatched += 1;
        total_net_diff_sen -= prev.net_salary;
        total_pcb_diff_sen -= prev.pcb_amount;
        diffs.push(ParallelValidateEmployeeDiff {
            employee_id: prev.employee_id,
            employee_number: prev.employee_number.clone(),
            employee_name: prev.employee_name.clone(),
            stored_gross: 0,
            preview_gross: prev.gross_salary,
            stored_epf_employee: 0,
            preview_epf_employee: prev.epf_employee,
            stored_socso_employee: 0,
            preview_socso_employee: prev.socso_employee,
            stored_eis_employee: 0,
            preview_eis_employee: prev.eis_employee,
            stored_lindung_24h_employee: 0,
            preview_lindung_24h_employee: prev.lindung_24h_employee,
            stored_pcb: 0,
            preview_pcb: prev.pcb_amount,
            stored_cp38: 0,
            preview_cp38: prev.cp38_amount,
            stored_net: 0,
            preview_net: prev.net_salary,
            max_abs_diff_sen: prev.gross_salary.abs().max(prev.net_salary.abs()),
            note: Some("Employee is present in engine preview but missing from stored run".into()),
        });
    }

    Ok(ParallelValidatePayrollResponse {
        payroll_run_id: run.id,
        period_year: run.period_year,
        period_month: run.period_month,
        tax_year: run.tax_year,
        calculation_mode: run.calculation_mode,
        can_compare: true,
        blocking,
        warnings: preview.warnings,
        matched_employees: matched,
        mismatched_employees: mismatched,
        total_net_diff_sen,
        total_pcb_diff_sen,
        diffs,
    })
}
