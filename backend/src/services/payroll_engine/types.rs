use rust_decimal::Decimal;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::employee::Employee;
use crate::models::payroll::{BulkPayrollData, OvertimeSettings, PayslipLine};
use crate::models::statutory::{
    EisContribution, EpfContribution, Lindung24hContribution, SocsoContribution,
};
use crate::services::statutory_tables::StatutoryTables;

/// The dates and statutory reporting dimensions a run covers.
///
/// `effective_date` is the wage period end; `tax_year` is the income tax year
/// of remuneration (`pay_date`'s year by default under LHDN cash/payment basis);
/// `(contribution_year, contribution_month)` identifies the statutory
/// remittance month for EPF/SOCSO/EIS/LINDUNG 24h.
pub(crate) fn normalize_run_type(raw: &str) -> AppResult<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "regular" => Ok("regular"),
        "bonus" => Ok("bonus"),
        "commission" => Ok("commission"),
        "off_cycle" => Ok("off_cycle"),
        "final_settlement" => Ok("final_settlement"),
        _ => Err(AppError::BadRequest(format!(
            "Unsupported payroll run_type '{raw}'. Allowed values: regular, bonus, commission, off_cycle, final_settlement."
        ))),
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RunPeriod {
    pub(super) year: i32,
    pub(super) month: i32,
    pub(super) run_type: &'static str,
    pub(super) tax_year: i32,
    pub(super) contribution_year: i32,
    pub(super) contribution_month: i32,
    pub(super) period_start: Date,
    pub(super) period_end: Date,
    pub(super) pay_date: Date,
    pub(super) effective_date: Date,
}

impl RunPeriod {
    pub(super) fn resolve_with_dimensions_and_type(
        year: i32,
        month: i32,
        run_type: &'static str,
        pay_date: Date,
        tax_year: Option<i32>,
        contribution_year: Option<i32>,
        contribution_month: Option<i32>,
    ) -> AppResult<Self> {
        let period_start = crate::core::datetime::ymd(year, month as u32, 1)
            .ok_or_else(|| AppError::BadRequest("Invalid period".into()))?;
        let period_end = if month == 12 {
            crate::core::datetime::ymd(year + 1, 1, 1)
        } else {
            crate::core::datetime::ymd(year, (month + 1) as u32, 1)
        }
        .and_then(|d| d.previous_day())
        .ok_or_else(|| AppError::BadRequest("Invalid period".into()))?;

        let resolved_tax_year = tax_year.unwrap_or_else(|| pay_date.year());
        let resolved_contribution_year = contribution_year.unwrap_or(year);
        let resolved_contribution_month = contribution_month.unwrap_or(month);

        if !(2000..=2200).contains(&resolved_tax_year) {
            return Err(AppError::BadRequest(
                "tax_year must be between 2000 and 2200".into(),
            ));
        }
        if !(2000..=2200).contains(&resolved_contribution_year) {
            return Err(AppError::BadRequest(
                "contribution_year must be between 2000 and 2200".into(),
            ));
        }
        if !(1..=12).contains(&resolved_contribution_month) {
            return Err(AppError::BadRequest(
                "contribution_month must be between 1 and 12".into(),
            ));
        }

        Ok(Self {
            year,
            month,
            run_type,
            tax_year: resolved_tax_year,
            contribution_year: resolved_contribution_year,
            contribution_month: resolved_contribution_month,
            period_start,
            period_end,
            pay_date,
            effective_date: period_end,
        })
    }
}

/// One employee's payslip, computed but not yet written.
pub(super) struct ComputedPayslip {
    pub(super) employee_id: Uuid,
    pub(super) basic: i64,
    pub(super) gross: i64,
    pub(super) taxable_gross: i64,
    pub(super) total_allowances: i64,
    pub(super) total_overtime: i64,
    pub(super) total_claims: i64,
    /// Exactly the claims `total_claims` was summed from, so persistence marks
    /// those rows paid rather than re-running a predicate that may have picked
    /// up a claim approved since.
    pub(super) claim_ids: Vec<Uuid>,
    /// Exactly the approved `overtime_applications` paid by this payslip.
    pub(super) overtime_ids: Vec<Uuid>,
    /// Exactly the staged `payroll_entries` rows seen by this run.
    pub(super) entry_ids: Vec<Uuid>,
    pub(super) epf: EpfContribution,
    pub(super) socso: SocsoContribution,
    pub(super) eis: EisContribution,
    pub(super) lindung_24h: Lindung24hContribution,
    pub(super) epf_wage: i64,
    pub(super) socso_wage: i64,
    pub(super) eis_wage: i64,
    pub(super) hrdf_wage: i64,
    pub(super) hrdf_levy: i64,
    pub(super) pcb: i64,
    pub(super) cp38: i64,
    pub(super) zakat: i64,
    pub(super) ptptn: i64,
    pub(super) tabung_haji: i64,
    /// Recurring + variable deductions EXCLUDING unpaid leave, which has its own
    /// column below. The two partition rather than overlap: the portal renders
    /// both rows plus Total Deductions, so anything else double-counts on screen.
    pub(super) other_deductions: i64,
    pub(super) unpaid_leave_deduction: i64,
    pub(super) unpaid_leave_days: Decimal,
    pub(super) total_deductions: i64,
    pub(super) net: i64,
    pub(super) employer_cost: i64,
    pub(super) new_ytd_gross: i64,
    pub(super) new_ytd_epf: i64,
    pub(super) new_ytd_pcb: i64,
    pub(super) new_ytd_socso: i64,
    pub(super) new_ytd_eis: i64,
    pub(super) new_ytd_lindung_24h: i64,
    pub(super) new_ytd_cp38: i64,
    pub(super) new_ytd_zakat: i64,
    pub(super) new_ytd_net: i64,
    pub(super) total_bonus: i64,
    pub(super) total_commission: i64,
    pub(super) period_days: i64,
    pub(super) days_worked: i64,
    pub(super) is_prorated: bool,
    pub(super) lines: Vec<PayslipLine>,
}

/// Every input a run needs, read once.
pub(super) struct RunInputs {
    pub(super) employees: Vec<Employee>,
    pub(super) bulk: BulkPayrollData,
    pub(super) statutory: StatutoryTables,
    pub(super) ot_settings: OvertimeSettings,
    /// The company's own timezone, resolved once. Attendance is bucketed by
    /// local calendar date, and hardcoding MYT puts an early-morning check-in in
    /// the wrong month for a tenant that is not on it.
    pub(super) tz: String,
    /// `(id, employee_number, full_name)` for employees this run would otherwise
    /// pay, held out only because they are inactive with no resignation date.
    /// Read here so preview and process see the same list.
    pub(super) excluded_inactive: Vec<(Uuid, String, String)>,
}

/// Run-level aggregates, accumulated as payslips are written.
#[derive(Debug, Default)]
pub(super) struct RunTotals {
    pub(super) total_gross: i64,
    pub(super) total_net: i64,
    pub(super) total_employer_cost: i64,
    pub(super) total_epf_ee: i64,
    pub(super) total_epf_er: i64,
    pub(super) total_socso_ee: i64,
    pub(super) total_socso_er: i64,
    pub(super) total_eis_ee: i64,
    pub(super) total_eis_er: i64,
    pub(super) total_lindung_24h_ee: i64,
    pub(super) total_pcb: i64,
    pub(super) total_cp38: i64,
    pub(super) total_zakat: i64,
}

pub(super) fn checked_add_money(a: i64, b: i64, ctx: &str) -> AppResult<i64> {
    a.checked_add(b)
        .ok_or_else(|| AppError::BadRequest(format!("Payroll calculation overflow in {ctx}")))
}

pub(super) fn checked_sub_money(a: i64, b: i64, ctx: &str) -> AppResult<i64> {
    a.checked_sub(b)
        .ok_or_else(|| AppError::BadRequest(format!("Payroll calculation overflow in {ctx}")))
}

impl RunTotals {
    pub(super) fn try_add(&mut self, c: &ComputedPayslip) -> AppResult<()> {
        self.total_gross = checked_add_money(self.total_gross, c.gross, "total_gross")?;
        self.total_net = checked_add_money(self.total_net, c.net, "total_net")?;
        self.total_employer_cost =
            checked_add_money(self.total_employer_cost, c.employer_cost, "employer_cost")?;
        self.total_epf_ee = checked_add_money(self.total_epf_ee, c.epf.employee, "epf_employee")?;
        self.total_epf_er = checked_add_money(self.total_epf_er, c.epf.employer, "epf_employer")?;
        self.total_socso_ee =
            checked_add_money(self.total_socso_ee, c.socso.employee, "socso_employee")?;
        self.total_socso_er =
            checked_add_money(self.total_socso_er, c.socso.employer, "socso_employer")?;
        self.total_eis_ee = checked_add_money(self.total_eis_ee, c.eis.employee, "eis_employee")?;
        self.total_eis_er = checked_add_money(self.total_eis_er, c.eis.employer, "eis_employer")?;
        self.total_lindung_24h_ee = checked_add_money(
            self.total_lindung_24h_ee,
            c.lindung_24h.employee,
            "lindung_24h_employee",
        )?;
        self.total_pcb = checked_add_money(self.total_pcb, c.pcb, "pcb_amount")?;
        self.total_cp38 = checked_add_money(self.total_cp38, c.cp38, "cp38_amount")?;
        self.total_zakat = checked_add_money(self.total_zakat, c.zakat, "zakat_amount")?;
        Ok(())
    }
}

/// Render a `YYYYMM` period key as `MM/YYYY`.
pub(super) fn format_period(period_key: i32) -> String {
    format!("{:02}/{}", period_key % 100, period_key / 100)
}
