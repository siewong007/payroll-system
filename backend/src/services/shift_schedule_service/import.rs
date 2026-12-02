use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use calamine::{DataRef, Reader, Xlsx, open_workbook_from_rs};
use chrono::NaiveDate;
use rust_xlsxwriter::{Workbook, XlsxError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    BulkShiftPublished, PublishRosterImport, RosterImportBatch, RosterImportEmployee,
    RosterImportPreview, RosterImportRow,
};
use crate::repositories::{reads::shifts, shift_templates};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::employee_import_service::validate_xlsx_archive;

use super::bulk::{
    Assignment, EmployeePattern, Publication, preview_patterns, publish_patterns, validate_date,
};

const HEADER: [&str; 8] = [
    "Employee no.",
    "Mon",
    "Tue",
    "Wed",
    "Thu",
    "Fri",
    "Sat",
    "Sun",
];
const MAX_ROWS: usize = 1000;
const MAX_SHEET_ROWS: usize = 10_001;
const MAX_CELL_BYTES: usize = 256;
const MAX_ERRORS: usize = 20;

fn invalid(message: impl Into<String>) -> AppError {
    AppError::BadRequest(message.into())
}

pub fn parse_roster_workbook(
    bytes: &[u8],
    effective_from: NaiveDate,
) -> AppResult<RosterImportBatch> {
    validate_xlsx_archive(bytes)?;
    let bad_sheet =
        |error: calamine::XlsxError| invalid(format!("Invalid roster workbook: {error}"));
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).map_err(bad_sheet)?;
    let sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| invalid("The roster workbook has no sheets"))?;
    let mut reader = workbook.worksheet_cells_reader(&sheet).map_err(bad_sheet)?;
    let mut rows = BTreeMap::<usize, [String; 8]>::new();
    while let Some(cell) = reader
        .next_cell_with_formula_metadata()
        .map_err(bad_sheet)?
    {
        let (row, column) = cell.pos;
        let row = row as usize + 1;
        let column = column as usize;
        if cell.formula.is_some() {
            return Err(invalid(format!(
                "Row {row}, column {}: paste values instead of formulas",
                column + 1
            )));
        }
        let value = match cell.value {
            DataRef::Empty => continue,
            DataRef::String(value) => value.trim().to_owned(),
            DataRef::SharedString(value) => value.trim().to_owned(),
            DataRef::Int(value) if column == 0 => value.to_string(),
            DataRef::Float(value) if column == 0 && value.is_finite() && value.fract() == 0.0 => {
                format!("{value:.0}")
            }
            _ => {
                return Err(invalid(format!(
                    "Row {row}, column {}: use text",
                    column + 1
                )));
            }
        };
        if value.is_empty() {
            continue;
        }
        if row > MAX_SHEET_ROWS || column >= HEADER.len() || value.len() > MAX_CELL_BYTES {
            return Err(invalid(
                "Use the roster template with eight columns and at most 10000 employee rows in the sheet",
            ));
        }
        rows.entry(row).or_default()[column] = value;
    }
    let header = rows.remove(&1).unwrap_or_default();
    if !header
        .iter()
        .zip(HEADER)
        .all(|(cell, expected)| cell.eq_ignore_ascii_case(expected))
    {
        return Err(invalid(
            "Expected the columns Employee no., Mon, Tue, Wed, Thu, Fri, Sat and Sun in that order",
        ));
    }
    Ok(RosterImportBatch {
        effective_from,
        rows: rows
            .into_iter()
            .map(
                |(row, [employee_number, mon, tue, wed, thu, fri, sat, sun])| RosterImportRow {
                    row,
                    employee_number,
                    weekdays: [mon, tue, wed, thu, fri, sat, sun],
                },
            )
            .filter(|row| row.weekdays.iter().any(|day| !day.is_empty()))
            .collect(),
    })
}

pub async fn download_template(pool: &PgPool, company: Uuid) -> AppResult<Vec<u8>> {
    let today = super::company_today(pool, company).await?;
    let staff = shifts::overview_for_date(pool, company, today).await?;
    let templates = shift_templates::list(pool, company).await?;
    let excel_error = |error: XlsxError| AppError::Internal(error.to_string());
    let mut workbook = Workbook::new();
    let roster = workbook
        .add_worksheet()
        .set_name("Weekly roster")
        .map_err(excel_error)?;
    for (index, title) in HEADER.into_iter().enumerate() {
        roster
            .write_string(0, index as u16, title)
            .map_err(excel_error)?;
        roster
            .set_column_width(index as u16, 18)
            .map_err(excel_error)?;
    }
    for (index, person) in staff.iter().enumerate() {
        roster
            .write_string(index as u32 + 1, 0, &person.employee_number)
            .map_err(excel_error)?;
    }
    roster.set_freeze_panes(1, 1).map_err(excel_error)?;
    let options = workbook
        .add_worksheet()
        .set_name("Allowed values")
        .map_err(excel_error)?;
    options.set_column_width(0, 32).map_err(excel_error)?;
    options.set_column_width(1, 48).map_err(excel_error)?;
    options.write_string(0, 0, "Flexi").map_err(excel_error)?;
    options
        .write_string(0, 1, "Open attendance")
        .map_err(excel_error)?;
    options.write_string(1, 0, "Off").map_err(excel_error)?;
    options
        .write_string(1, 1, "Scheduled rest day")
        .map_err(excel_error)?;
    options
        .write_string(2, 1, "Leave a day blank to keep its assignment.")
        .map_err(excel_error)?;
    for (index, item) in templates.iter().enumerate() {
        let name = if item.name.eq_ignore_ascii_case("Flexi")
            || item.name.eq_ignore_ascii_case("Off")
            || item.name.starts_with("Shift: ")
        {
            format!("Shift: {}", item.name)
        } else {
            item.name.clone()
        };
        options
            .write_string(index as u32 + 3, 0, name)
            .map_err(excel_error)?;
        options
            .write_string(
                index as u32 + 3,
                1,
                format!(
                    "{}–{}",
                    item.start_time.format("%H:%M"),
                    item.end_time.format("%H:%M")
                ),
            )
            .map_err(excel_error)?;
    }
    workbook.save_to_buffer().map_err(excel_error)
}

async fn resolve_batch(
    pool: &PgPool,
    company: Uuid,
    batch: &RosterImportBatch,
) -> AppResult<(Vec<EmployeePattern>, Vec<RosterImportEmployee>)> {
    validate_date(pool, company, batch.effective_from).await?;
    if batch.rows.len() > MAX_ROWS {
        return Err(invalid("Maximum 1000 employee rows per workbook"));
    }
    let staff = shifts::overview_for_date(pool, company, batch.effective_from).await?;
    let templates = shift_templates::list(pool, company).await?;
    let mut seen = HashSet::new();
    let mut problems = Vec::new();
    let mut patterns = Vec::new();
    let mut matched = Vec::new();
    for row in &batch.rows {
        let number = row.employee_number.trim();
        if row.weekdays.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let Some(person) = staff.iter().find(|person| person.employee_number == number) else {
            problems.push(format!(
                "Row {} · Enter a valid employee number for this company",
                row.row
            ));
            if problems.len() >= MAX_ERRORS {
                break;
            }
            continue;
        };
        if !seen.insert(person.employee_id) {
            problems.push(format!("Row {} · Duplicate employee number", row.row));
            if problems.len() >= MAX_ERRORS {
                break;
            }
            continue;
        }
        let mut pattern = [None; 7];
        for (index, cell) in row.weekdays.iter().enumerate() {
            let value = cell.trim();
            let assignment = if value.is_empty() {
                None
            } else if value.eq_ignore_ascii_case("Flexi") {
                Some(Assignment::Open)
            } else if value.eq_ignore_ascii_case("Off") {
                Some(Assignment::Off)
            } else if let Some(template) = templates
                .iter()
                .find(|item| item.name == value.strip_prefix("Shift: ").unwrap_or(value))
            {
                Some(Assignment::Template(template.id))
            } else {
                problems.push(format!(
                    "Row {} · {} has an unknown shift template",
                    row.row,
                    HEADER[index + 1]
                ));
                None
            };
            pattern[(index + 1) % 7] = assignment;
        }
        patterns.push((person.employee_id, pattern));
        matched.push(RosterImportEmployee {
            employee_id: person.employee_id,
            full_name: person.full_name.clone(),
            employee_number: person.employee_number.clone(),
        });
        if problems.len() >= MAX_ERRORS {
            break;
        }
    }
    if !problems.is_empty() {
        problems.truncate(MAX_ERRORS);
        return Err(invalid(problems.join("\n")));
    }
    if patterns.is_empty() {
        return Err(invalid(
            "Enter at least one weekday assignment in the workbook",
        ));
    }
    Ok((patterns, matched))
}

pub async fn preview_import(
    pool: &PgPool,
    company: Uuid,
    batch: RosterImportBatch,
) -> AppResult<RosterImportPreview> {
    let (patterns, staff) = resolve_batch(pool, company, &batch).await?;
    let preview = preview_patterns(pool, company, batch.effective_from, &patterns).await?;
    Ok(RosterImportPreview {
        batch,
        preview,
        staff,
    })
}

pub async fn publish_import(
    pool: &PgPool,
    company: Uuid,
    request: &PublishRosterImport,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkShiftPublished> {
    let (patterns, _) = resolve_batch(pool, company, &request.batch).await?;
    publish_patterns(
        pool,
        company,
        request.batch.effective_from,
        &patterns,
        Publication {
            token: &request.token,
            replace_ids: &request.replace_ids,
            exclude_ids: &request.exclude_ids,
        },
        actor,
        audit_meta,
    )
    .await
}
