use rust_decimal::Decimal;
use uuid::Uuid;

use super::types::ComputedPayslip;
use crate::core::error::{AppError, AppResult};
use crate::models::employee::Employee;
use crate::models::payroll::{PayrollItemBatchInsert, PayslipLine};
use crate::repositories::{
    claims, overtime_applications, payroll_entries, payroll_item_details, payroll_items,
};

/// Persist all computed payslips for a run in bulk UNNEST batches and retire
/// the exact source rows they consumed.
pub(super) async fn persist_all_payslips(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    run_id: Uuid,
    employees: &[Employee],
    computed: &[ComputedPayslip],
) -> AppResult<()> {
    let mut items_batch = Vec::with_capacity(computed.len());
    let total_lines: usize = computed.iter().map(|c| c.lines.len()).sum();
    let mut details_batch: Vec<(Uuid, &PayslipLine)> = Vec::with_capacity(total_lines);
    let mut entry_ids: Vec<Uuid> = Vec::new();
    let mut claim_ids: Vec<Uuid> = Vec::new();
    let mut overtime_ids: Vec<Uuid> = Vec::new();

    for (emp, c) in employees.iter().zip(computed) {
        let item_id = Uuid::now_v7();
        items_batch.push(PayrollItemBatchInsert {
            id: item_id,
            employee_id: emp.id,
            basic_salary: c.basic,
            gross_salary: c.gross,
            taxable_gross: c.taxable_gross,
            total_allowances: c.total_allowances,
            total_overtime: c.total_overtime,
            total_claims: c.total_claims,
            epf_employee: c.epf.employee,
            epf_employer: c.epf.employer,
            socso_employee: c.socso.employee,
            socso_employer: c.socso.employer,
            eis_employee: c.eis.employee,
            eis_employer: c.eis.employer,
            lindung_24h_employee: c.lindung_24h.employee,
            pcb_amount: c.pcb,
            cp38_amount: c.cp38,
            zakat_amount: c.zakat,
            ptptn_amount: c.ptptn,
            tabung_haji_amount: c.tabung_haji,
            total_other_deductions: c.other_deductions,
            total_deductions: c.total_deductions,
            net_salary: c.net,
            employer_cost: c.employer_cost,
            ytd_gross: c.new_ytd_gross,
            ytd_epf_employee: c.new_ytd_epf,
            ytd_pcb: c.new_ytd_pcb,
            ytd_socso_employee: c.new_ytd_socso,
            ytd_eis_employee: c.new_ytd_eis,
            ytd_lindung_24h_employee: c.new_ytd_lindung_24h,
            ytd_cp38: c.new_ytd_cp38,
            ytd_zakat: c.new_ytd_zakat,
            ytd_net: c.new_ytd_net,
            total_bonus: c.total_bonus,
            total_commission: c.total_commission,
            working_days: Some(c.period_days as i32),
            days_worked: Some(Decimal::from(c.days_worked)),
            is_prorated: c.is_prorated,
            unpaid_leave_deduction: c.unpaid_leave_deduction,
            unpaid_leave_days: c.unpaid_leave_days,
            epf_wage: c.epf_wage,
            socso_wage: c.socso_wage,
            eis_wage: c.eis_wage,
            hrdf_wage: c.hrdf_wage,
            hrdf_levy: c.hrdf_levy,
            bank_name: emp.bank_name.clone(),
            bank_account_number: emp.bank_account_number.clone(),
            bank_account_type: emp.bank_account_type.clone(),
        });
        for line in &c.lines {
            details_batch.push((item_id, line));
        }
        entry_ids.extend_from_slice(&c.entry_ids);
        claim_ids.extend_from_slice(&c.claim_ids);
        overtime_ids.extend_from_slice(&c.overtime_ids);
    }

    payroll_items::insert_batch(tx, run_id, &items_batch).await?;
    payroll_item_details::insert_lines_batch(tx, &details_batch).await?;

    // Mark only the staged entries captured inside gather_run_inputs for this run,
    // failing closed if another concurrent mutation claimed any row.
    if !entry_ids.is_empty() {
        let updated_entries =
            payroll_entries::mark_processed(&mut **tx, run_id, &entry_ids).await?;
        if updated_entries != entry_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more staged payroll entries were processed concurrently. Please retry."
                    .into(),
            ));
        }
    }

    // Mark exactly the claims this payslip reimbursed, by id.
    if !claim_ids.is_empty() {
        let paid_claims = claims::mark_paid(&mut **tx, run_id, &claim_ids).await?;
        if paid_claims != claim_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more approved claims were claimed by another run concurrently. Please retry."
                    .into(),
            ));
        }
    }

    // Mark exactly the approved overtime applications this run paid, by id.
    if !overtime_ids.is_empty() {
        let paid_ot = overtime_applications::mark_paid(&mut **tx, run_id, &overtime_ids).await?;
        if paid_ot != overtime_ids.len() as u64 {
            return Err(AppError::Conflict(
                "One or more approved overtime applications were claimed by another run concurrently. Please retry."
                    .into(),
            ));
        }
        payroll_entries::mark_processed_for_overtime_ids(&mut **tx, run_id, &overtime_ids).await?;
    }

    Ok(())
}
