//! Read model for LHDN Form CP22 (new hire notification) & Form CP22A
//! (cessation of employment notification).

use serde::Serialize;
use sqlx::{Executor, Postgres};
use time::Date;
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
    pub date_of_birth: Option<Date>,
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
    pub date_joined: Date,
    pub date_resigned: Option<Date>,
    pub resignation_reason: Option<String>,
    pub basic_salary: i64,
    pub bik_monthly_sen: i64,
    pub vola_monthly_sen: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Cp22QueueItem {
    pub form_type: String,
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub ic_number: Option<String>,
    pub tax_identification_number: Option<String>,
    pub department: Option<String>,
    pub event_date: Date,
    pub filing_deadline: Date,
    pub days_remaining: i64,
    pub overdue: bool,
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
            basic_salary,
            bik_monthly_sen,
            vola_monthly_sen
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

pub async fn list_cp22_queue(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
    today: Date,
    hide_archived: bool,
) -> AppResult<Vec<Cp22QueueItem>> {
    #[derive(sqlx::FromRow)]
    struct RawQueueRow {
        id: Uuid,
        employee_number: String,
        full_name: String,
        ic_number: Option<String>,
        tax_identification_number: Option<String>,
        department: Option<String>,
        date_joined: Date,
        date_resigned: Option<Date>,
    }

    let rows = sqlx::query_as!(
        RawQueueRow,
        r#"SELECT id, employee_number, full_name, ic_number, tax_identification_number,
                  department, date_joined, date_resigned
           FROM employees
           WHERE company_id = $1
             AND deleted_at IS NULL
             AND ($3::bool IS NOT TRUE OR archived_at IS NULL)
             AND (
                 EXTRACT(YEAR FROM date_joined)::int = $2
                 OR (date_resigned IS NOT NULL AND EXTRACT(YEAR FROM date_resigned)::int = $2)
             )
           ORDER BY date_joined DESC, employee_number"#,
        company_id,
        year,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;

    let mut out = Vec::new();
    for r in rows {
        if r.date_joined.year() == year {
            let deadline = r.date_joined + time::Duration::days(30);
            let days_remaining = (deadline - today).whole_days();
            out.push(Cp22QueueItem {
                form_type: "CP22".into(),
                employee_id: r.id,
                employee_number: r.employee_number.clone(),
                full_name: r.full_name.clone(),
                ic_number: r.ic_number.clone(),
                tax_identification_number: r.tax_identification_number.clone(),
                department: r.department.clone(),
                event_date: r.date_joined,
                filing_deadline: deadline,
                days_remaining,
                overdue: days_remaining < 0,
            });
        }
        if let Some(resigned) = r.date_resigned
            && resigned.year() == year
        {
            let deadline = resigned - time::Duration::days(30);
            let days_remaining = (deadline - today).whole_days();
            out.push(Cp22QueueItem {
                form_type: "CP22A".into(),
                employee_id: r.id,
                employee_number: r.employee_number,
                full_name: r.full_name,
                ic_number: r.ic_number,
                tax_identification_number: r.tax_identification_number,
                department: r.department,
                event_date: resigned,
                filing_deadline: deadline,
                days_remaining,
                overdue: days_remaining < 0,
            });
        }
    }
    out.sort_by_key(|item| (item.filing_deadline, item.employee_number.clone()));
    Ok(out)
}
