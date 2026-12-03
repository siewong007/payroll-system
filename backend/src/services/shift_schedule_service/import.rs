use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use calamine::{DataRef, Reader, Xlsx, open_workbook_from_rs};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Weekday};
use rust_xlsxwriter::{DataValidation, DataValidationErrorStyle, Workbook, XlsxError};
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

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const EMPLOYEE_HEADER: &str = "Employee no.";
const NAME_HEADER: &str = "Name";
const MAX_COLUMNS: usize = 9;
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
    today: NaiveDate,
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
    let mut rows = BTreeMap::<usize, [String; MAX_COLUMNS]>::new();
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
        if row > MAX_SHEET_ROWS || column >= MAX_COLUMNS || value.len() > MAX_CELL_BYTES {
            return Err(invalid(
                "Use the roster template with the employee number, the name and seven date columns, and at most 10000 employee rows",
            ));
        }
        rows.entry(row).or_default()[column] = value;
    }
    let header = rows.remove(&1).unwrap_or_default();
    let layout = roster_layout(&header)?;
    let effective_from = match &layout {
        RosterLayout::Weekdays => effective_from,
        RosterLayout::Dates(dates) => dates
            .iter()
            .copied()
            .find(|date| *date >= today)
            .ok_or_else(|| invalid("This roster week is in the past"))?,
    };
    Ok(RosterImportBatch {
        effective_from,
        rows: rows
            .into_iter()
            .filter_map(|(row, cells)| roster_row(row, cells, &layout, today))
            .filter(|row| row.weekdays.iter().any(|day| !day.is_empty()))
            .collect(),
    })
}

enum RosterLayout {
    Weekdays,
    Dates([NaiveDate; 7]),
}

fn roster_layout(header: &[String; MAX_COLUMNS]) -> AppResult<RosterLayout> {
    if !header[0].eq_ignore_ascii_case(EMPLOYEE_HEADER) {
        return Err(invalid(
            "Expected Employee no. in the first column, then either a Name column and seven dates or Mon through Sun",
        ));
    }
    if header[1].eq_ignore_ascii_case(NAME_HEADER) {
        let mut dates = [NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid date"); 7];
        for (index, cell) in header[2..].iter().enumerate() {
            dates[index] = date_header(cell).ok_or_else(|| {
                invalid(
                    "Expected Employee no., Name, then seven consecutive dates starting on Monday",
                )
            })?;
        }
        if dates[0].weekday() != Weekday::Mon
            || dates
                .windows(2)
                .any(|pair| pair[1] != pair[0] + Duration::days(1))
        {
            return Err(invalid(
                "Date columns must be seven consecutive days starting on Monday",
            ));
        }
        return Ok(RosterLayout::Dates(dates));
    }
    if WEEKDAYS
        .iter()
        .enumerate()
        .all(|(index, day)| header[index + 1].eq_ignore_ascii_case(day))
    {
        return Ok(RosterLayout::Weekdays);
    }
    Err(invalid(
        "Expected Employee no., Name, then seven consecutive dates starting on Monday",
    ))
}

/// `Mon 2026-12-07` or `2026-12-07`.
fn date_header(cell: &str) -> Option<NaiveDate> {
    let (label, date) = cell
        .split_once(' ')
        .map(|(label, date)| (Some(label), date))
        .unwrap_or((None, cell));
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let expected = WEEKDAYS[date.weekday().num_days_from_monday() as usize];
    if label.is_some_and(|label| !label.eq_ignore_ascii_case(expected)) {
        return None;
    }
    Some(date)
}

fn roster_row(
    row: usize,
    cells: [String; MAX_COLUMNS],
    layout: &RosterLayout,
    today: NaiveDate,
) -> Option<RosterImportRow> {
    let (employee_number, weekdays) = match layout {
        RosterLayout::Weekdays => {
            let [employee_number, mon, tue, wed, thu, fri, sat, sun, _] = cells;
            (employee_number, [mon, tue, wed, thu, fri, sat, sun])
        }
        RosterLayout::Dates(dates) => {
            let [employee_number, _, mon, tue, wed, thu, fri, sat, sun] = cells;
            let mut weekdays = [mon, tue, wed, thu, fri, sat, sun];
            for (index, date) in dates.iter().enumerate() {
                if *date < today {
                    weekdays[index].clear();
                }
            }
            (employee_number, weekdays)
        }
    };
    let employee_number = employee_number.trim().to_owned();
    if employee_number.is_empty() {
        return None;
    }
    Some(RosterImportRow {
        row,
        employee_number,
        weekdays,
    })
}

struct RosterSheetRow {
    employee_number: String,
    full_name: String,
    cells: [String; 7],
}

pub async fn download_template(
    pool: &PgPool,
    company: Uuid,
    week_of: Option<NaiveDate>,
) -> AppResult<Vec<u8>> {
    let today = super::company_today(pool, company).await?;
    let start = monday_on_or_before(week_of.unwrap_or(today));
    let dates: Vec<NaiveDate> = (0..7)
        .map(|offset| start + Duration::days(offset))
        .collect();
    let anchor = dates
        .iter()
        .copied()
        .find(|date| *date >= today)
        .unwrap_or(start);
    let templates = shift_templates::list(pool, company).await?;
    let mut people = BTreeMap::<Uuid, RosterSheetRow>::new();
    for person in shifts::overview_for_date(pool, company, anchor).await? {
        people.insert(
            person.employee_id,
            RosterSheetRow {
                employee_number: person.employee_number,
                full_name: person.full_name,
                cells: std::array::from_fn(|_| String::new()),
            },
        );
    }
    for (index, date) in dates.iter().enumerate() {
        for person in shifts::overview_for_date(pool, company, *date).await? {
            if let Some(row) = people.get_mut(&person.employee_id) {
                row.cells[index] = roster_cell_token(&person);
            }
        }
    }
    let mut rows: Vec<_> = people.into_values().collect();
    rows.sort_by(|left, right| {
        left.full_name
            .cmp(&right.full_name)
            .then(left.employee_number.cmp(&right.employee_number))
    });
    build_roster_workbook(start, &rows, &templates)
}

fn monday_on_or_before(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

fn template_token(name: &str) -> String {
    if name.eq_ignore_ascii_case("Flexi")
        || name.eq_ignore_ascii_case("Off")
        || name.eq_ignore_ascii_case("Company")
        || name.starts_with("Shift: ")
    {
        format!("Shift: {name}")
    } else {
        name.to_owned()
    }
}

fn custom_token(start: NaiveTime, end: NaiveTime, grace: i32) -> String {
    let range = format!("{}-{}", start.format("%H:%M"), end.format("%H:%M"));
    if grace == 15 {
        range
    } else {
        format!("{range} grace {grace}")
    }
}

fn roster_cell_token(row: &crate::models::shift::EmployeeShiftOverviewRow) -> String {
    if row.row_is_open == Some(true) {
        return "Flexi".to_owned();
    }
    if row.row_is_active == Some(true) && row.row_is_day_off == Some(true) {
        return "Off".to_owned();
    }
    if row.row_is_active == Some(true) {
        if let Some(name) = row.row_template_name.as_deref() {
            return template_token(name);
        }
        if let (Some(start), Some(end)) = (row.row_start_time, row.row_end_time) {
            return custom_token(start, end, row.row_grace_minutes.unwrap_or(15));
        }
    }
    "Company".to_owned()
}

fn build_roster_workbook(
    start: NaiveDate,
    staff: &[RosterSheetRow],
    templates: &[crate::models::shift::ShiftTemplate],
) -> AppResult<Vec<u8>> {
    let excel_error = |error: XlsxError| AppError::Internal(error.to_string());
    let mut workbook = Workbook::new();
    let roster = workbook
        .add_worksheet()
        .set_name("Weekly roster")
        .map_err(excel_error)?;
    let headers = [EMPLOYEE_HEADER.to_owned(), NAME_HEADER.to_owned()]
        .into_iter()
        .chain((0..7).map(|offset| {
            let date = start + Duration::days(offset);
            format!("{} {}", WEEKDAYS[offset as usize], date.format("%Y-%m-%d"))
        }));
    for (index, title) in headers.enumerate() {
        roster
            .write_string(0, index as u16, &title)
            .map_err(excel_error)?;
        let width = if index == 1 { 28 } else { 18 };
        roster
            .set_column_width(index as u16, width)
            .map_err(excel_error)?;
    }
    for (index, person) in staff.iter().enumerate() {
        let row = index as u32 + 1;
        roster
            .write_string(row, 0, &person.employee_number)
            .map_err(excel_error)?;
        roster
            .write_string(row, 1, &person.full_name)
            .map_err(excel_error)?;
        for (day, value) in person.cells.iter().enumerate() {
            if !value.is_empty() {
                roster
                    .write_string(row, day as u16 + 2, value)
                    .map_err(excel_error)?;
            }
        }
    }
    roster.set_freeze_panes(1, 2).map_err(excel_error)?;
    let last_choice = 3 + templates.len();
    if !staff.is_empty() {
        let list = format!("='Allowed values'!$A$1:$A${last_choice}");
        let validation = DataValidation::new()
            .allow_list_formula(list.as_str().into())
            .set_error_style(DataValidationErrorStyle::Warning)
            .set_input_title("Shift")
            .map_err(excel_error)?
            .set_input_message(
                "Choose a shift name, Flexi, Off, or Company. A blank cell keeps the current shift.",
            )
            .map_err(excel_error)?;
        roster
            .add_data_validation(1, 2, staff.len() as u32, 8, &validation)
            .map_err(excel_error)?;
    }
    let options = workbook
        .add_worksheet()
        .set_name("Allowed values")
        .map_err(excel_error)?;
    options.set_column_width(0, 32).map_err(excel_error)?;
    options.set_column_width(1, 48).map_err(excel_error)?;
    let choices = [
        ("Flexi", "Open attendance. Clock-in is not late."),
        ("Off", "Scheduled rest day"),
        ("Company", "Company work schedule"),
    ];
    for (index, (value, meaning)) in choices.into_iter().enumerate() {
        options
            .write_string(index as u32, 0, value)
            .map_err(excel_error)?;
        options
            .write_string(index as u32, 1, meaning)
            .map_err(excel_error)?;
    }
    options
        .write_string(
            0,
            2,
            "Clear a cell to keep its shift. Dates before today are shown for reference and are not imported.",
        )
        .map_err(excel_error)?;
    for (index, item) in templates.iter().enumerate() {
        options
            .write_string(index as u32 + 3, 0, template_token(&item.name))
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

fn classify_cell(
    value: &str,
    templates: &[crate::models::shift::ShiftTemplate],
) -> Result<Option<Assignment>, ()> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.eq_ignore_ascii_case("Flexi") {
        return Ok(Some(Assignment::Open));
    }
    if value.eq_ignore_ascii_case("Off") {
        return Ok(Some(Assignment::Off));
    }
    if value.eq_ignore_ascii_case("Company") {
        return Ok(Some(Assignment::Default));
    }
    let name = value.strip_prefix("Shift: ").unwrap_or(value);
    if let Some(template) = templates.iter().find(|item| item.name == name) {
        return Ok(Some(Assignment::Template(template.id)));
    }
    if let Some((start, end, grace)) = custom_times(value) {
        return Ok(Some(Assignment::Custom { start, end, grace }));
    }
    Err(())
}

fn custom_times(value: &str) -> Option<(NaiveTime, NaiveTime, i32)> {
    let (range, grace) = match value.rsplit_once(" grace ") {
        Some((range, grace)) => (range, grace.parse::<i32>().ok()?),
        None => (value, 15),
    };
    if !(0..=120).contains(&grace) {
        return None;
    }
    let (start, end) = range.split_once('-')?;
    let start = NaiveTime::parse_from_str(start.trim(), "%H:%M").ok()?;
    let end = NaiveTime::parse_from_str(end.trim(), "%H:%M").ok()?;
    if start == end {
        return None;
    }
    Some((start, end, grace))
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
            match classify_cell(cell, &templates) {
                Ok(assignment) => pattern[(index + 1) % 7] = assignment,
                Err(()) => problems.push(format!(
                    "Row {} · {} has an unknown shift",
                    row.row, WEEKDAYS[index]
                )),
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::error::AppError;
    use crate::models::shift::{EmployeeShiftOverviewRow, ShiftTemplate};
    use chrono::{TimeZone, Utc};

    fn row(number: &str, name: &str, cells: [&str; 7]) -> RosterSheetRow {
        RosterSheetRow {
            employee_number: number.into(),
            full_name: name.into(),
            cells: cells.map(str::to_owned),
        }
    }

    fn morning() -> ShiftTemplate {
        let at = Utc.with_ymd_and_hms(2026, 12, 2, 0, 0, 0).unwrap();
        ShiftTemplate {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            name: "Morning".into(),
            start_time: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            end_time: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            grace_minutes: 15,
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn dated_roster_round_trips_the_name_and_skips_past_dates() {
        let monday = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let bytes = build_roster_workbook(
            monday,
            &[row(
                "E01",
                "Aina",
                [
                    "Company",
                    "Off",
                    "Morning",
                    "Flexi",
                    "",
                    "22:00-07:00 grace 10",
                    "Company",
                ],
            )],
            &[morning()],
        )
        .unwrap();
        let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes.as_slice())).unwrap();
        let sheet = workbook.worksheet_range("Weekly roster").unwrap();
        assert_eq!(
            sheet.get((0, 1)).map(ToString::to_string).as_deref(),
            Some("Name")
        );
        assert_eq!(
            sheet.get((1, 1)).map(ToString::to_string).as_deref(),
            Some("Aina")
        );
        assert_eq!(
            sheet.get((0, 2)).map(ToString::to_string).as_deref(),
            Some("Mon 2026-11-30")
        );

        let batch =
            parse_roster_workbook(&bytes, NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), today)
                .unwrap();
        assert_eq!(batch.effective_from, today);
        assert_eq!(batch.rows[0].employee_number, "E01");
        assert_eq!(
            batch.rows[0].weekdays,
            [
                "",
                "",
                "Morning",
                "Flexi",
                "",
                "22:00-07:00 grace 10",
                "Company",
            ]
        );
    }

    #[test]
    fn a_future_week_starts_on_its_monday() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Flexi", "", "", "", "", "", ""])],
            &[],
        )
        .unwrap();
        let batch = parse_roster_workbook(
            &bytes,
            monday,
            NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
        )
        .unwrap();
        assert_eq!(batch.effective_from, monday);
        assert_eq!(batch.rows[0].weekdays[0], "Flexi");
    }

    #[test]
    fn weekday_columns_still_use_the_requested_start_date() {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        for (column, title) in [
            "Employee no.",
            "Mon",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun",
        ]
        .into_iter()
        .enumerate()
        {
            sheet.write_string(0, column as u16, title).unwrap();
        }
        sheet.write_string(1, 0, "E01").unwrap();
        sheet.write_string(1, 1, "Flexi").unwrap();
        let bytes = workbook.save_to_buffer().unwrap();
        let start = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let batch =
            parse_roster_workbook(&bytes, start, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap())
                .unwrap();
        assert_eq!(batch.effective_from, start);
        assert_eq!(batch.rows[0].weekdays[0], "Flexi");
    }

    #[test]
    fn a_past_week_is_rejected() {
        let monday = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap();
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Flexi", "", "", "", "", "", ""])],
            &[],
        )
        .unwrap();
        let error = parse_roster_workbook(
            &bytes,
            monday,
            NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
        )
        .unwrap_err();
        assert!(matches!(error, AppError::BadRequest(message) if message.contains("past")));
    }

    #[test]
    fn cell_values_cover_flexi_company_templates_and_custom_hours() {
        let template = morning();
        let templates = [template.clone()];
        assert!(matches!(
            classify_cell("Flexi", &templates),
            Ok(Some(Assignment::Open))
        ));
        assert!(matches!(
            classify_cell("Company", &templates),
            Ok(Some(Assignment::Default))
        ));
        assert!(matches!(
            classify_cell("Morning", &templates),
            Ok(Some(Assignment::Template(id))) if id == template.id
        ));
        assert!(matches!(
            classify_cell("22:00-07:00 grace 10", &templates),
            Ok(Some(Assignment::Custom { grace: 10, .. }))
        ));
        assert!(matches!(classify_cell("  ", &templates), Ok(None)));
        assert!(classify_cell("Nope", &templates).is_err());

        let mut person = EmployeeShiftOverviewRow {
            employee_id: Uuid::nil(),
            full_name: "Aina".into(),
            employee_number: "E01".into(),
            department: None,
            row_is_active: Some(true),
            row_is_day_off: Some(false),
            row_is_open: Some(true),
            row_start_time: None,
            row_end_time: None,
            row_grace_minutes: None,
            row_template_name: None,
            off_once: false,
            current_effective_from: None,
            next_effective_from: None,
        };
        assert_eq!(roster_cell_token(&person), "Flexi");
        person.row_is_open = Some(false);
        person.row_is_day_off = Some(true);
        assert_eq!(roster_cell_token(&person), "Off");
        person.row_is_day_off = Some(false);
        person.row_template_name = Some("Flexi".into());
        assert_eq!(roster_cell_token(&person), "Shift: Flexi");
        person.row_template_name = None;
        person.row_start_time = Some(NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        person.row_end_time = Some(NaiveTime::from_hms_opt(18, 0, 0).unwrap());
        person.row_grace_minutes = Some(15);
        assert_eq!(roster_cell_token(&person), "09:00-18:00");
        person.row_grace_minutes = Some(10);
        assert_eq!(roster_cell_token(&person), "09:00-18:00 grace 10");
        person.row_is_active = None;
        assert_eq!(roster_cell_token(&person), "Company");
    }
}
