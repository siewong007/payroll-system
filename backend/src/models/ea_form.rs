use serde::Serialize;
use uuid::Uuid;

pub use payroll_pdf::EaFormData;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct EaEmployeeSummary {
    pub employee_id: Uuid,
    pub employee_name: String,
    pub employee_number: String,
    pub ic_number: Option<String>,
    pub ytd_gross: i64,
    pub months_worked: i64,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EaCompanyRow {
    pub name: String,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub epf_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EaEmployeeRow {
    pub full_name: String,
    pub employee_number: String,
    pub ic_number: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub date_joined: time::Date,
    pub date_resigned: Option<time::Date>,
    pub designation: Option<String>,
    pub num_children: Option<i32>,
    pub bik_monthly_sen: i64,
    pub vola_monthly_sen: i64,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EaYtdTotals {
    pub ytd_basic: i64,
    pub ytd_allowances: i64,
    pub ytd_bonus: i64,
    pub ytd_commission: i64,
    pub ytd_overtime: i64,
    pub ytd_unpaid_leave: i64,
    pub ytd_non_taxable: i64,
    pub ytd_gross: i64,
    pub ytd_epf_employee: i64,
    pub ytd_socso_employee: i64,
    pub ytd_eis_employee: i64,
    pub ytd_lindung_24h_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_zakat: i64,
    pub months_worked: i64,
    pub regular_months_worked: i64,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EaEmployeeBatchRow {
    pub id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    pub ic_number: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub date_joined: time::Date,
    pub date_resigned: Option<time::Date>,
    pub designation: Option<String>,
    pub num_children: Option<i32>,
    pub bik_monthly_sen: i64,
    pub vola_monthly_sen: i64,
}

impl EaEmployeeBatchRow {
    pub fn into_row(self) -> (Uuid, EaEmployeeRow) {
        (
            self.id,
            EaEmployeeRow {
                full_name: self.full_name,
                employee_number: self.employee_number,
                ic_number: self.ic_number,
                tax_identification_number: self.tax_identification_number,
                epf_number: self.epf_number,
                socso_number: self.socso_number,
                address_line1: self.address_line1,
                address_line2: self.address_line2,
                city: self.city,
                state: self.state,
                postcode: self.postcode,
                date_joined: self.date_joined,
                date_resigned: self.date_resigned,
                designation: self.designation,
                num_children: self.num_children,
                bik_monthly_sen: self.bik_monthly_sen,
                vola_monthly_sen: self.vola_monthly_sen,
            },
        )
    }
}

#[derive(Debug, Default, Clone, sqlx::FromRow)]
pub struct EaBoxTotals {
    pub employee_id: Uuid,
    pub b1a_salary: i64,
    pub b1b_allowances: i64,
    pub b1c_bonus: i64,
    pub b1d_gratuity: i64,
    pub b2_bik: i64,
    pub b3_vola: i64,
    pub f_exempt: i64,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EaYtdTotalsBatchRow {
    pub employee_id: Uuid,
    pub ytd_basic: i64,
    pub ytd_allowances: i64,
    pub ytd_bonus: i64,
    pub ytd_commission: i64,
    pub ytd_overtime: i64,
    pub ytd_unpaid_leave: i64,
    pub ytd_non_taxable: i64,
    pub ytd_gross: i64,
    pub ytd_epf_employee: i64,
    pub ytd_socso_employee: i64,
    pub ytd_eis_employee: i64,
    pub ytd_lindung_24h_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_zakat: i64,
    pub months_worked: i64,
    pub regular_months_worked: i64,
}

impl EaYtdTotalsBatchRow {
    pub fn into_totals(self) -> (Uuid, EaYtdTotals) {
        (
            self.employee_id,
            EaYtdTotals {
                ytd_basic: self.ytd_basic,
                ytd_allowances: self.ytd_allowances,
                ytd_bonus: self.ytd_bonus,
                ytd_commission: self.ytd_commission,
                ytd_overtime: self.ytd_overtime,
                ytd_unpaid_leave: self.ytd_unpaid_leave,
                ytd_non_taxable: self.ytd_non_taxable,
                ytd_gross: self.ytd_gross,
                ytd_epf_employee: self.ytd_epf_employee,
                ytd_socso_employee: self.ytd_socso_employee,
                ytd_eis_employee: self.ytd_eis_employee,
                ytd_lindung_24h_employee: self.ytd_lindung_24h_employee,
                ytd_pcb: self.ytd_pcb,
                ytd_cp38: self.ytd_cp38,
                ytd_zakat: self.ytd_zakat,
                months_worked: self.months_worked,
                regular_months_worked: self.regular_months_worked,
            },
        )
    }
}
