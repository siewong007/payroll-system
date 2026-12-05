//! Read model for LHDN Form CP22 (new hire notification) & Form CP22A
//! (cessation of employment notification).

use chrono::NaiveDate;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Cp22CompanyContext {
    pub name: String,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Cp22EmployeeContext {
    pub employee_number: String,
    pub full_name: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub nationality: Option<String>,
    pub residency_status: String,
    pub marital_status: String,
    pub num_children: Option<i32>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub department: Option<String>,
    pub designation: Option<String>,
    pub employment_type: String,
    pub date_joined: NaiveDate,
    pub date_resigned: Option<NaiveDate>,
    pub resignation_reason: Option<String>,
    pub basic_salary: i64,
}

pub async fn get_company_cp22_context(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Cp22CompanyContext> {
    let row = sqlx::query_as!(
        Cp22CompanyContext,
        r#"SELECT
            name, registration_number, tax_number,
            address_line1, address_line2, city, state, postcode, phone, email
        FROM companies
        WHERE id = $1"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn get_employee_cp22_context(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
) -> AppResult<Option<Cp22EmployeeContext>> {
    let row = sqlx::query_as!(
        Cp22EmployeeContext,
        r#"SELECT
            employee_number,
            full_name,
            ic_number,
            passport_number,
            date_of_birth,
            nationality,
            residency_status::text AS "residency_status!",
            COALESCE(marital_status::text, 'single') AS "marital_status!",
            num_children,
            tax_identification_number,
            epf_number,
            socso_number,
            address_line1,
            address_line2,
            city,
            state,
            postcode,
            phone,
            email,
            department,
            designation,
            employment_type::text AS "employment_type!",
            date_joined,
            date_resigned,
            resignation_reason,
            basic_salary
        FROM employees
        WHERE id = $1
          AND company_id = $2
          AND deleted_at IS NULL
          AND ($3::bool IS NOT TRUE OR archived_at IS NULL)"#,
        employee_id,
        company_id,
        hide_archived,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
