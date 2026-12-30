use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use calamine::{DataRef, Reader, Xlsx, open_workbook_from_rs};
use rust_xlsxwriter::{DataValidation, DataValidationErrorStyle, Format, Workbook, XlsxError};
use sqlx::PgPool;
use time::{Date, Duration, Time, Weekday};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{
    BulkShiftPublished, PublishRosterImport, RosterImportBatch, RosterImportEmployee,
    RosterImportPreview, RosterImportRow, RosterScope, RosterSetting,
};
use crate::repositories::{reads::shifts, shift_templates};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::employee_import_service::validate_xlsx_archive;

use super::bulk::{Assignment, EmployeePattern, Publication, validate_date};

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const EMPLOYEE_HEADER: &str = "Employee no.";
const NAME_HEADER: &str = "Name";
const ROSTER_SHEET: &str = "Employee roster";
const SETTINGS_SHEET: &str = "Shift settings";
const SETTINGS_HEADERS: [&str; 6] = [
    "Shift name",
    "Mode",
    "Start time",
    "End time",
    "Grace minutes",
    "Template ID",
];
const BUILTINS: [&str; 3] = ["Flexi", "Off", "Company"];
/// Shown on every downloaded template. Kept out of import until the name is changed.
const SAMPLE_SHIFT: &str = "Example Night";
const MAX_SETTINGS: usize = 1000;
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
    effective_from: Date,
    today: Date,
    scope: RosterScope,
) -> AppResult<RosterImportBatch> {
    validate_xlsx_archive(bytes)?;
    if let Some(roster) = super::duty_roster::detect_duty_roster(bytes, effective_from)? {
        return duty_roster_batch(roster, today);
    }
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).map_err(bad_sheet)?;
    let names = workbook.sheet_names();
    let sheet = names
        .iter()
        .find(|name| name.as_str() == ROSTER_SHEET || name.as_str() == "Weekly roster")
        .or_else(|| {
            names
                .first()
                .filter(|_| !names.iter().any(|name| name == SETTINGS_SHEET))
        })
        .ok_or_else(|| invalid("The workbook is missing the Employee roster sheet"))?;
    let settings = if names.iter().any(|name| name == SETTINGS_SHEET) {
        parse_settings(read_rows(&mut workbook, SETTINGS_SHEET, true)?)?
    } else {
        Vec::new()
    };
    let mut rows = read_rows(&mut workbook, sheet, false)?;
    let header = rows.remove(&1).unwrap_or_default();
    let layout = roster_layout(&header)?;
    let effective_from = match (&layout, scope) {
        (RosterLayout::Dates(dates), RosterScope::WeekOnly) => *dates
            .iter()
            .find(|date| **date >= today)
            .ok_or_else(|| invalid("This roster week is in the past"))?,
        _ => effective_from,
    };
    let first_day = match scope {
        RosterScope::RepeatWeekly => 0,
        RosterScope::WeekOnly => effective_from.weekday().number_days_from_monday() as usize,
    };
    let mut assignments = Vec::new();
    for (row, cells) in rows {
        if let Some(person) = roster_row(row, cells, &layout, first_day)? {
            assignments.push(person);
        }
    }
    Ok(RosterImportBatch {
        effective_from,
        scope,
        settings,
        rows: assignments,
        duty_roster: None,
    })
}

/// Converts a hotel Duty Roster into the same dated, this-week-only batch the
/// existing template produces. Rows carry the roster name in `employee_number`
/// until names are matched to staff during preview.
fn duty_roster_batch(
    roster: super::duty_roster::DutyRoster,
    today: Date,
) -> AppResult<RosterImportBatch> {
    use super::duty_roster::{DutyShift, monday_of, parse_shift};
    use crate::models::shift::{DutyRosterBatch, DutyRosterNote};

    let Some(&first) = roster.dates.first() else {
        return Err(invalid("The Duty Roster has no day headings"));
    };
    let week_start = monday_of(first);
    let week_end = week_start + Duration::days(6);
    if roster
        .dates
        .iter()
        .any(|date| monday_of(*date) != week_start)
    {
        return Err(invalid(
            "A Duty Roster must cover one Monday to Sunday week",
        ));
    }
    let effective_from = *roster
        .dates
        .iter()
        .find(|date| **date >= today)
        .ok_or_else(|| invalid("This roster week is in the past"))?;
    let past_dates = roster
        .dates
        .iter()
        .copied()
        .filter(|date| *date < today)
        .collect();

    // Keep roster names in order of first appearance.
    let mut order: Vec<String> = Vec::new();
    let mut by_name: BTreeMap<String, (String, [String; 7], usize)> = BTreeMap::new();
    let mut notes = Vec::new();
    let mut unreadable = Vec::new();
    let mut problems = Vec::new();
    for entry in &roster.entries {
        if entry.name.is_empty() {
            if !entry.shift.is_empty() {
                problems.push(format!(
                    "{} row {}: a shift is written without a name",
                    roster.sheet, entry.row
                ));
            }
            continue;
        }
        let key = super::duty_roster::alias_key(&entry.name);
        if !by_name.contains_key(&key) {
            order.push(key.clone());
        }
        let person = by_name.entry(key).or_insert_with(|| {
            (
                entry.name.clone(),
                std::array::from_fn(|_| String::new()),
                entry.row,
            )
        });
        let index = entry.date.weekday().number_days_from_monday() as usize;
        let token = match parse_shift(&entry.shift) {
            DutyShift::Unchanged => String::new(),
            DutyShift::Work { start, end, note } => {
                if let Some(note) = note {
                    notes.push(DutyRosterNote {
                        name: entry.name.clone(),
                        date: entry.date,
                        text: note,
                    });
                }
                format!("{}-{}", format_time(start), format_time(end))
            }
            DutyShift::Off { label } => {
                notes.push(DutyRosterNote {
                    name: entry.name.clone(),
                    date: entry.date,
                    text: label,
                });
                "Off".to_owned()
            }
            DutyShift::Unknown => {
                unreadable.push(DutyRosterNote {
                    name: entry.name.clone(),
                    date: entry.date,
                    text: entry.shift.clone(),
                });
                String::new()
            }
        };
        let existing = &person.1[index];
        if !existing.is_empty() && !token.is_empty() && *existing != token {
            problems.push(format!(
                "{} row {}: {} is listed twice on {} with different shifts",
                roster.sheet,
                entry.row,
                entry.name,
                super::duty_roster::month_day(entry.date)
            ));
        }
        if person.1[index].is_empty() {
            person.1[index] = token;
        }
    }
    if !problems.is_empty() {
        problems.truncate(MAX_ERRORS);
        return Err(invalid(problems.join("\n")));
    }
    let rows = order
        .iter()
        .map(|key| {
            let (name, weekdays, row) = &by_name[key];
            RosterImportRow {
                row: *row,
                employee_number: name.clone(),
                weekdays: weekdays.clone(),
            }
        })
        .collect();
    Ok(RosterImportBatch {
        effective_from,
        scope: RosterScope::WeekOnly,
        settings: Vec::new(),
        rows,
        duty_roster: Some(DutyRosterBatch {
            week_start,
            week_end,
            past_dates,
            name_choices: Vec::new(),
            notes,
            unreadable,
        }),
    })
}

/// Blank hotel Duty Roster for the week containing the chosen date: dates filled in,
/// company staff names prefilled in every day block, shift cells empty.
pub async fn download_duty_roster_template(
    pool: &PgPool,
    company: Uuid,
    week_of: Option<Date>,
) -> AppResult<Vec<u8>> {
    let today = super::company_today(pool, company).await?;
    let start = monday_on_or_before(week_of.unwrap_or(today));
    let mut staff: Vec<(Uuid, String, String)> =
        shifts::overview_for_date(pool, company, start, true)
            .await?
            .into_iter()
            .map(|p| (p.employee_id, p.full_name, p.employee_number))
            .collect();
    staff.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)));
    let aliases = crate::repositories::roster_name_aliases::list(pool, company).await?;
    let names: Vec<String> = staff
        .iter()
        .map(|person| short_roster_name(person, &staff, &aliases))
        .collect();
    let holidays: HashSet<Date> = crate::repositories::holidays::list_for_range(
        pool,
        company,
        start,
        start + Duration::days(6),
    )
    .await?
    .into_iter()
    .filter(|h| matches!(h.holiday_type.as_str(), "public_holiday" | "state_holiday"))
    .map(|h| h.date)
    .collect();
    tokio::task::spawn_blocking(move || build_duty_roster_workbook(start, &names, &holidays))
        .await
        .map_err(|e| AppError::Internal(format!("Duty roster template task failed: {e}")))?
}

/// A short name for the hotel-style template, only when it imports back to the same employee.
fn short_roster_name(
    person: &(Uuid, String, String),
    staff: &[(Uuid, String, String)],
    aliases: &std::collections::HashMap<String, Uuid>,
) -> String {
    use super::duty_roster::{NameMatch, match_name};
    let mut saved: Vec<&String> = aliases
        .iter()
        .filter(|(_, id)| **id == person.0)
        .map(|(alias, _)| alias)
        .collect();
    saved.sort_by_key(|alias| (alias.chars().count(), (*alias).clone()));
    let mut candidates: Vec<String> = saved
        .into_iter()
        .map(|alias| {
            alias
                .split_whitespace()
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    for word in person.1.split_whitespace() {
        if !matches!(
            word.to_lowercase().as_str(),
            "anak" | "bin" | "binti" | "binte" | "a/l" | "a/p"
        ) {
            candidates.push(word.to_owned());
        }
    }
    candidates
        .into_iter()
        .find(|candidate| match_name(candidate, staff, aliases) == NameMatch::Matched(person.0))
        .unwrap_or_else(|| {
            if match_name(&person.1, staff, aliases) == NameMatch::Matched(person.0) {
                person.1.clone()
            } else {
                person.2.clone()
            }
        })
}

fn build_duty_roster_workbook(
    start: Date,
    names: &[String],
    holidays: &HashSet<Date>,
) -> AppResult<Vec<u8>> {
    use rust_xlsxwriter::{Color, ConditionalFormatFormula, FormatAlign, FormatBorder};
    let excel_error = |error: XlsxError| AppError::Internal(error.to_string());
    let mut workbook = Workbook::new();
    let sheet = workbook
        .add_worksheet()
        .set_name("Duty Roster")
        .map_err(excel_error)?;
    let base = Format::new()
        .set_font_name("Times New Roman")
        .set_font_size(12)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let title = base.clone().set_bold().set_font_size(20);
    let end = start + Duration::days(6);
    sheet
        .merge_range(
            0,
            0,
            0,
            7,
            &format!(
                "✿✿✿  Duty Roster : {} - {}  ✿✿✿",
                super::duty_roster::dotted(start),
                super::duty_roster::dotted(end)
            ),
            &title,
        )
        .map_err(excel_error)?;
    sheet.set_row_height(0, 34).map_err(excel_error)?;
    let slots = names.len().max(8);
    let rows_per_block = slots as u32 + 1;
    let bold = base.clone().set_bold();
    let holiday = base.clone().set_bold().set_font_color("#0000FF");
    for index in 0..7u32 {
        let date = start + Duration::days(i64::from(index));
        let block_row = 1 + (index / 3) * (rows_per_block + 1);
        let block_col = (index % 3) as u16 * 3;
        let last = block_row + slots as u32;
        let cell_format = |row: u32, right: bool| {
            let edge = |outer: bool| {
                if outer {
                    FormatBorder::Medium
                } else {
                    FormatBorder::Thin
                }
            };
            let mut format = base
                .clone()
                .set_border_top(edge(row == block_row))
                .set_border_bottom(edge(row == last))
                .set_border_left(edge(!right))
                .set_border_right(edge(right))
                .set_border_color(Color::Black)
                .set_shrink();
            if row == block_row {
                format = format.set_bold();
            }
            format
        };
        let label = format!(
            "{} ( {} )",
            super::duty_roster::month_day(date),
            super::duty_roster::weekday_label(date)
        );
        let header_format = cell_format(block_row, false);
        sheet
            .merge_range(
                block_row,
                block_col,
                block_row,
                block_col + 1,
                &label,
                &header_format,
            )
            .map_err(excel_error)?;
        if holidays.contains(&date) {
            sheet
                .write_rich_string_with_format(
                    block_row,
                    block_col,
                    &[(&bold, label.as_str()), (&holiday, " PH")],
                    &header_format,
                )
                .map_err(excel_error)?;
        }
        sheet
            .write_blank(block_row, block_col + 1, &cell_format(block_row, true))
            .map_err(excel_error)?;
        sheet.set_row_height(block_row, 20).map_err(excel_error)?;
        for slot in 0..slots {
            let row = block_row + 1 + slot as u32;
            let name = names.get(slot).map(String::as_str).unwrap_or("");
            sheet
                .write_string_with_format(row, block_col, name, &cell_format(row, false))
                .map_err(excel_error)?;
            sheet
                .write_blank(row, block_col + 1, &cell_format(row, true))
                .map_err(excel_error)?;
            sheet.set_row_height(row, 19).map_err(excel_error)?;
        }
        if index % 3 == 0 {
            sheet.set_row_height(last + 1, 12).map_err(excel_error)?;
        }
        sheet.set_column_width(block_col, 15).map_err(excel_error)?;
        sheet
            .set_column_width(block_col + 1, 25)
            .map_err(excel_error)?;
        if block_col + 2 < 8 {
            sheet
                .set_column_width(block_col + 2, 8)
                .map_err(excel_error)?;
        }
        // OFF, Offday, PH and AL colour both cells yellow, like the hotel roster.
        let first = block_row + 1;
        let shift_col = (b'A' + (block_col + 1) as u8) as char;
        let value = format!("UPPER(TRIM(${shift_col}{}))", first + 1);
        let formula = format!(
            r#"=OR(LEFT({0},3)="OFF",LEFT({0},2)="PH",LEFT({0},2)="AL")"#,
            value
        );
        let rule = ConditionalFormatFormula::new()
            .set_rule(formula.as_str())
            .set_format(Format::new().set_background_color("#FFFF00"));
        sheet
            .add_conditional_format(first, block_col, last, block_col + 1, &rule)
            .map_err(excel_error)?;
    }

    // Instructions sit below the last block, separated by a blank row.
    let note_row = 1 + 3 * (rows_per_block + 1);
    let instruction = base.clone().set_font_size(10).set_align(FormatAlign::Left);
    sheet
        .merge_range(
            note_row,
            0,
            note_row,
            7,
            "Shifts: write a time range; put a break in brackets. Rest days: OFF, Offday 26/12, PH 25/12 or AL (the row turns yellow). Leave a shift empty to keep the current one.",
            &instruction,
        )
        .map_err(excel_error)?;
    let red = base.clone().set_font_size(11).set_font_color("#FF0000");
    let example = base.clone().set_font_size(11);
    let example_cell = example
        .clone()
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::Black);
    sheet
        .write_string_with_format(
            note_row + 1,
            0,
            "Example:",
            &instruction.clone().set_align(FormatAlign::Right),
        )
        .map_err(excel_error)?;
    sheet
        .write_rich_string_with_format(
            note_row + 1,
            1,
            &[(&example, "7am - 2.30pm "), (&red, "(2.30-3)")],
            &example_cell,
        )
        .map_err(excel_error)?;

    sheet.set_screen_gridlines(false);
    sheet.set_landscape();
    sheet.set_paper_size(9);
    sheet.set_print_fit_to_pages(1, 1);
    sheet.set_print_center_horizontally(true);
    sheet.set_margins(0.3, 0.3, 0.3, 0.3, 0.1, 0.1);
    sheet
        .set_print_area(0, 0, note_row + 1, 7)
        .map_err(excel_error)?;

    let notes = workbook
        .add_worksheet()
        .set_name("Notes")
        .map_err(excel_error)?;
    for (row, text) in [
        "Write each person's shift as a time range, for example 7am - 2.30pm or 10.30pm - 6am.",
        "A shift that crosses midnight belongs to the day it starts.",
        "Write OFF, PH or AL for a rest day. The row turns yellow.",
        "Leave a shift cell empty to keep the current shift.",
        "Names can be nicknames. Names that do not match one employee are shown in the preview.",
    ]
    .iter()
    .enumerate()
    {
        notes
            .write_string(row as u32, 0, *text)
            .map_err(excel_error)?;
    }
    notes.set_column_width(0, 90).map_err(excel_error)?;
    workbook.save_to_buffer().map_err(excel_error)
}

fn bad_sheet(error: calamine::XlsxError) -> AppError {
    invalid(format!("Invalid roster workbook: {error}"))
}

fn read_rows(
    workbook: &mut Xlsx<Cursor<&[u8]>>,
    sheet: &str,
    settings: bool,
) -> AppResult<BTreeMap<usize, [String; MAX_COLUMNS]>> {
    let mut reader = workbook.worksheet_cells_reader(sheet).map_err(bad_sheet)?;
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
                "{sheet} row {row}, column {}: paste values instead of formulas",
                column + 1
            )));
        }
        let value = match cell.value {
            DataRef::Empty => continue,
            DataRef::String(value) => value.trim().to_owned(),
            DataRef::SharedString(value) => value.trim().to_owned(),
            DataRef::Float(value) if settings && matches!(column, 2 | 3) => {
                hour_or_excel_time(value, row)?
            }
            DataRef::Int(value) if settings && matches!(column, 2 | 3) => {
                hour_or_excel_time(value as f64, row)?
            }
            DataRef::DateTime(value)
                if settings && matches!(column, 2 | 3) && value.is_datetime() =>
            {
                // A time format makes calamine report the raw serial, including a whole hour 1–24.
                hour_or_excel_time(value.as_f64(), row)?
            }
            DataRef::Int(value) if column == 0 || (settings && column == 4) => value.to_string(),
            DataRef::Float(value)
                if (column == 0 || (settings && column == 4))
                    && value.is_finite()
                    && value.fract() == 0.0 =>
            {
                format!("{value:.0}")
            }
            _ => {
                return Err(invalid(format!(
                    "{sheet} row {row}, column {}: use text",
                    column + 1
                )));
            }
        };
        if value.is_empty() {
            continue;
        }
        let outside = if settings {
            // Header, the sample row, the built-ins, then up to 1000 settings.
            row > MAX_SETTINGS + BUILTINS.len() + 2 || column >= SETTINGS_HEADERS.len()
        } else {
            row > MAX_SHEET_ROWS || column >= MAX_COLUMNS
        };
        if outside || value.len() > MAX_CELL_BYTES {
            return Err(invalid(format!(
                "{sheet} row {row}, column {} exceeds the template limits",
                column + 1
            )));
        }
        rows.entry(row).or_default()[column] = value;
    }
    Ok(rows)
}

/// Dropdown hours are whole numbers 1–24. 24 is midnight. Other numbers stay Excel times.
fn hour_or_excel_time(value: f64, row: usize) -> AppResult<String> {
    if value.fract() == 0.0 && (1.0..=24.0).contains(&value) {
        let hour = if value == 24.0 { 0 } else { value as u32 };
        return Ok(format!("{hour:02}:00"));
    }
    excel_time(value, row)
}

// Excel represents a time of day as a fraction of 24 hours.
fn excel_time(value: f64, row: usize) -> AppResult<String> {
    let seconds = value * 86400.0;
    if !(0.0..1.0).contains(&value)
        || (seconds - seconds.round()).abs() > 0.000001
        || seconds.round() >= 86400.0
    {
        return Err(invalid(format!(
            "Shift settings row {row}: enter a time of day"
        )));
    }
    let secs = seconds.round() as u32;
    let time = crate::core::datetime::hms(secs / 3600, (secs % 3600) / 60, secs % 60).unwrap();
    Ok(format_time(time))
}

fn format_time(time: Time) -> String {
    let display = crate::core::datetime::format_hms(time);
    display.strip_suffix(":00").unwrap_or(&display).to_owned()
}

fn normalize_clock(value: &str) -> String {
    let trimmed = value.trim();
    if let Ok(hour) = trimmed.parse::<u32>()
        && (1..=24).contains(&hour)
    {
        let hour = if hour == 24 { 0 } else { hour };
        return format!("{hour:02}:00");
    }
    super::parse_time(trimmed)
        .map(format_time)
        .unwrap_or_else(|_| trimmed.to_owned())
}

fn is_sample_name(token: &str) -> bool {
    let name = token.trim().strip_prefix("Shift: ").unwrap_or(token.trim());
    name.eq_ignore_ascii_case(SAMPLE_SHIFT)
}

fn shift_cell_problem(cell: &str) -> &'static str {
    if is_sample_name(cell) {
        "uses Example Night. Copy it onto a blank Shift settings row and rename it before using it"
    } else {
        "has an unknown shift"
    }
}

fn parse_settings(
    mut rows: BTreeMap<usize, [String; MAX_COLUMNS]>,
) -> AppResult<Vec<RosterSetting>> {
    let header = rows.remove(&1).unwrap_or_default();
    if !SETTINGS_HEADERS
        .iter()
        .zip(&header)
        .all(|(expected, cell)| cell.eq_ignore_ascii_case(expected))
    {
        return Err(invalid(
            "Use the column headings from the Shift settings sheet",
        ));
    }
    let mut settings = Vec::new();
    for (row, [token, mode, start, end, grace, id, _, _, _]) in rows {
        let mode = mode.to_ascii_lowercase();
        if BUILTINS
            .iter()
            .any(|value| token.eq_ignore_ascii_case(value))
        {
            if mode == "built-in" && [&start, &end, &grace, &id].iter().all(|v| v.is_empty()) {
                continue;
            }
            return Err(invalid(format!(
                "Shift settings row {row}: use the Shift: prefix for a reserved name"
            )));
        }
        let template_id =
            if id.is_empty() {
                None
            } else {
                Some(Uuid::parse_str(&id).map_err(|_| {
                    invalid(format!("Shift settings row {row}: invalid template ID"))
                })?)
            };
        // An empty ID marks the instructional row. A saved template keeps its ID.
        if template_id.is_none() && is_sample_name(&token) {
            continue;
        }
        let grace_minutes = if grace.is_empty() {
            None
        } else {
            Some(grace.parse::<i32>().map_err(|_| {
                invalid(format!(
                    "Shift settings row {row}: enter whole grace minutes"
                ))
            })?)
        };
        settings.push(RosterSetting {
            row,
            name: token.strip_prefix("Shift: ").unwrap_or(&token).to_owned(),
            mode,
            template_id,
            start_time: (!start.is_empty()).then(|| normalize_clock(&start)),
            end_time: (!end.is_empty()).then(|| normalize_clock(&end)),
            grace_minutes,
        });
    }
    validate_settings(&settings)?;
    Ok(settings)
}

pub(super) fn validate_settings(settings: &[RosterSetting]) -> AppResult<()> {
    if settings.len() > MAX_SETTINGS {
        return Err(invalid("Maximum 1000 shift settings per workbook"));
    }
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    for item in settings {
        let problem =
            |message: &str| invalid(format!("Shift settings row {}: {message}", item.row));
        if item.name.trim() != item.name || item.name.is_empty() || item.name.chars().count() > 60 {
            return Err(problem("enter a shift name of 1–60 characters"));
        }
        if !names.insert(item.name.to_lowercase())
            || item.template_id.is_some_and(|id| !ids.insert(id))
        {
            return Err(problem("duplicate shift name or template ID"));
        }
        match item.mode.as_str() {
            "work" => {
                let parse = |time: Option<&str>| {
                    super::parse_time(time.unwrap_or(""))
                        .map_err(|_| problem("enter valid start and end times"))
                };
                let start = parse(item.start_time.as_deref())?;
                let end = parse(item.end_time.as_deref())?;
                super::validate_timing(start, end, item.grace_minutes.unwrap_or(15))
                    .map_err(|_| problem("work shifts need different start and end times and grace minutes from 0 to 120"))?;
            }
            "open" => {
                if item.start_time.is_some()
                    || item.end_time.is_some()
                    || item.grace_minutes.is_some()
                {
                    return Err(problem(
                        "leave times and grace minutes blank for an open shift",
                    ));
                }
            }
            _ => return Err(problem("choose work or open")),
        }
    }
    Ok(())
}

enum RosterLayout {
    Weekdays,
    Dates([Date; 7]),
}

fn roster_layout(header: &[String; MAX_COLUMNS]) -> AppResult<RosterLayout> {
    if !header[0].eq_ignore_ascii_case(EMPLOYEE_HEADER) {
        return Err(invalid(
            "Expected Employee no. in the first column, then either a Name column and seven dates or Mon through Sun",
        ));
    }
    if header[1].eq_ignore_ascii_case(NAME_HEADER) {
        let mut dates = [crate::core::datetime::ymd(1970, 1, 1).expect("valid date"); 7];
        for (index, cell) in header[2..].iter().enumerate() {
            dates[index] = date_header(cell).ok_or_else(|| {
                invalid(
                    "Expected Employee no., Name, then seven consecutive dates starting on Monday",
                )
            })?;
        }
        if dates[0].weekday() != Weekday::Monday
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
fn date_header(cell: &str) -> Option<Date> {
    let (label, date) = cell
        .split_once(' ')
        .map(|(label, date)| (Some(label), date))
        .unwrap_or((None, cell));
    let date = crate::core::datetime::parse_ymd(date)?;
    let expected = WEEKDAYS[date.weekday().number_days_from_monday() as usize];
    if label.is_some_and(|label| !label.eq_ignore_ascii_case(expected)) {
        return None;
    }
    Some(date)
}

fn roster_row(
    row: usize,
    cells: [String; MAX_COLUMNS],
    layout: &RosterLayout,
    first_day: usize,
) -> AppResult<Option<RosterImportRow>> {
    let (employee_number, mut weekdays) = match layout {
        RosterLayout::Weekdays => {
            let [employee_number, mon, tue, wed, thu, fri, sat, sun, _] = cells;
            (employee_number, [mon, tue, wed, thu, fri, sat, sun])
        }
        RosterLayout::Dates(_) => {
            let [employee_number, _, mon, tue, wed, thu, fri, sat, sun] = cells;
            (employee_number, [mon, tue, wed, thu, fri, sat, sun])
        }
    };
    weekdays[..first_day].fill(String::new());
    if weekdays.iter().all(String::is_empty) {
        return Ok(None);
    }
    if employee_number.is_empty() {
        return Err(invalid(format!("Row {row}: enter the employee number")));
    }
    Ok(Some(RosterImportRow {
        row,
        employee_number,
        weekdays,
    }))
}

struct RosterSheetRow {
    employee_number: String,
    full_name: String,
    cells: [String; 7],
}

pub async fn download_template(
    pool: &PgPool,
    company: Uuid,
    week_of: Option<Date>,
) -> AppResult<Vec<u8>> {
    let today = super::company_today(pool, company).await?;
    let start = monday_on_or_before(week_of.unwrap_or(today));
    let dates: Vec<Date> = (0..7)
        .map(|offset| start + Duration::days(offset))
        .collect();
    let anchor = dates
        .iter()
        .copied()
        .find(|date| *date >= today)
        .unwrap_or(start);
    let templates = shift_templates::list(pool, company).await?;
    let mut people = BTreeMap::<Uuid, RosterSheetRow>::new();
    for person in shifts::overview_for_date(pool, company, anchor, true).await? {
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
        for person in shifts::overview_for_date(pool, company, *date, true).await? {
            if let Some(row) = people.get_mut(&person.employee_id) {
                let template = templates
                    .iter()
                    .find(|t| Some(t.id) == person.row_template_id);
                row.cells[index] = roster_cell_token(&person, template);
            }
        }
    }
    let mut rows: Vec<_> = people.into_values().collect();
    rows.sort_by(|left, right| {
        left.full_name
            .cmp(&right.full_name)
            .then(left.employee_number.cmp(&right.employee_number))
    });
    tokio::task::spawn_blocking(move || build_roster_workbook(start, &rows, &templates))
        .await
        .map_err(|e| AppError::Internal(format!("Roster template task failed: {e}")))?
}

fn monday_on_or_before(date: Date) -> Date {
    date - Duration::days(date.weekday().number_days_from_monday() as i64)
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

fn custom_token(start: Time, end: Time, grace: i32) -> String {
    let range = format!("{}-{}", format_time(start), format_time(end));
    if grace == 15 {
        range
    } else {
        format!("{range} grace {grace}")
    }
}

fn roster_cell_token(
    row: &crate::models::shift::EmployeeShiftOverviewRow,
    template: Option<&crate::models::shift::ShiftTemplate>,
) -> String {
    // Existing assignments snapshot their hours. Export custom hours when the catalog has since changed.
    let matching_template = template.filter(|t| {
        if row.row_is_open == Some(true) {
            t.is_open
        } else {
            !t.is_open
                && Some(t.start_time) == row.row_start_time
                && Some(t.end_time) == row.row_end_time
                && Some(t.grace_minutes) == row.row_grace_minutes
        }
    });

    if row.row_is_open == Some(true) {
        return matching_template
            .map(|t| template_token(&t.name))
            .unwrap_or_else(|| "Flexi".to_owned());
    }
    if row.row_is_active == Some(true) && row.row_is_day_off == Some(true) {
        return "Off".to_owned();
    }
    if row.row_is_active == Some(true) {
        if let Some(t) = matching_template {
            return template_token(&t.name);
        }
        if let (Some(start), Some(end)) = (row.row_start_time, row.row_end_time) {
            return custom_token(start, end, row.row_grace_minutes.unwrap_or(15));
        }
    }
    "Company".to_owned()
}

fn build_roster_workbook(
    start: Date,
    staff: &[RosterSheetRow],
    templates: &[crate::models::shift::ShiftTemplate],
) -> AppResult<Vec<u8>> {
    let excel_error = |error: XlsxError| AppError::Internal(error.to_string());
    let mut workbook = Workbook::new();
    let header_format = Format::new()
        .set_bold()
        .set_font_color("#FFFFFF")
        .set_background_color("#244E60");
    // A workbook name keeps cross-sheet validation valid in desktop Excel.
    // Include empty rows so a newly typed setting immediately becomes a roster choice.
    // Excel accepts only one contiguous list, so the sample stays on the row above it.
    let last_choice = 2 + BUILTINS.len() + MAX_SETTINGS;
    let sample_row = 1u32;
    let first_builtin_row = sample_row + 1;
    let first_template_row = first_builtin_row + BUILTINS.len() as u32;
    workbook
        .define_name("RosterChoices", &roster_choices())
        .map_err(excel_error)?;
    let roster = workbook
        .add_worksheet()
        .set_name(ROSTER_SHEET)
        .map_err(excel_error)?;
    let headers = [EMPLOYEE_HEADER.to_owned(), NAME_HEADER.to_owned()]
        .into_iter()
        .chain((0..7).map(|offset| {
            let date = start + Duration::days(offset);
            format!(
                "{} {}",
                WEEKDAYS[offset as usize],
                crate::core::datetime::format_ymd(date)
            )
        }));
    for (index, title) in headers.enumerate() {
        roster
            .write_string_with_format(0, index as u16, &title, &header_format)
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
    let validation = DataValidation::new()
        .allow_list_formula("RosterChoices".into())
        .set_error_style(DataValidationErrorStyle::Warning)
        .set_input_title("Shift").map_err(excel_error)?
        .set_input_message("Choose a shift from Shift settings or enter custom hours. Clear a cell to keep its assignment.").map_err(excel_error)?;
    roster
        .add_data_validation(1, 2, MAX_SHEET_ROWS as u32 - 1, 8, &validation)
        .map_err(excel_error)?;

    let settings = workbook
        .add_worksheet()
        .set_name(SETTINGS_SHEET)
        .map_err(excel_error)?;
    for (column, title) in SETTINGS_HEADERS.iter().enumerate() {
        settings
            .write_string_with_format(0, column as u16, *title, &header_format)
            .map_err(excel_error)?;
        settings
            .set_column_width(column as u16, if column == 0 { 32 } else { 18 })
            .map_err(excel_error)?;
    }
    settings.set_freeze_panes(1, 1).map_err(excel_error)?;
    settings.set_column_hidden(5).map_err(excel_error)?;
    for (index, name) in BUILTINS.iter().enumerate() {
        let row = first_builtin_row + index as u32;
        settings.write_string(row, 0, *name).map_err(excel_error)?;
        settings
            .write_string(row, 1, "built-in")
            .map_err(excel_error)?;
    }
    let modes = DataValidation::new()
        .allow_list_strings(&["work", "open"])
        .map_err(excel_error)?
        .set_input_message(
            "Work shifts need start and end times. Leave times and grace blank for open shifts.",
        )
        .map_err(excel_error)?;
    settings
        .add_data_validation(first_template_row, 1, last_choice as u32 - 1, 1, &modes)
        .map_err(excel_error)?;
    let hours: Vec<String> = (1..=24).map(|hour| hour.to_string()).collect();
    let hour_list: Vec<&str> = hours.iter().map(String::as_str).collect();
    let hours_validation = DataValidation::new()
        .allow_list_strings(&hour_list)
        .map_err(excel_error)?
        .set_error_style(DataValidationErrorStyle::Warning)
        .set_input_title("Hour")
        .map_err(excel_error)?
        .set_input_message(
            "Choose 1 to 24. 24 is midnight. Copy Example Night onto a blank row and rename it.",
        )
        .map_err(excel_error)?;
    settings
        .add_data_validation(
            first_template_row,
            2,
            last_choice as u32 - 1,
            3,
            &hours_validation,
        )
        .map_err(excel_error)?;
    for (index, item) in templates.iter().enumerate() {
        let row = first_template_row + index as u32;
        settings
            .write_string(row, 0, template_token(&item.name))
            .map_err(excel_error)?;
        settings
            .write_string(row, 1, if item.is_open { "open" } else { "work" })
            .map_err(excel_error)?;
        if !item.is_open {
            // Text keeps a chosen hour visible. A time format would show 1–24 as midnight.
            settings
                .write_string(row, 2, format_time(item.start_time))
                .map_err(excel_error)?;
            settings
                .write_string(row, 3, format_time(item.end_time))
                .map_err(excel_error)?;
            settings
                .write_number(row, 4, item.grace_minutes)
                .map_err(excel_error)?;
        }
        settings
            .write_string(row, 5, item.id.to_string())
            .map_err(excel_error)?;
    }
    let sample_format = Format::new().set_italic().set_font_color("#666666");
    for (column, value) in [
        (0, SAMPLE_SHIFT),
        (1, "work"),
        (2, "22"),
        (3, "7"),
        (4, "10"),
    ] {
        settings
            .write_string_with_format(sample_row, column, value, &sample_format)
            .map_err(excel_error)?;
    }
    workbook.save_to_buffer().map_err(excel_error)
}

/// Built-ins and shift rows in one column. Excel row 2 is the sample and stays outside.
fn roster_choices() -> String {
    let last = 2 + BUILTINS.len() + MAX_SETTINGS;
    format!("='{SETTINGS_SHEET}'!$A$3:$A${last}")
}

fn classify_cell(
    value: &str,
    templates: &std::collections::HashMap<String, Uuid>,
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
    if let Some(&template_id) = templates.get(&name.to_ascii_lowercase()) {
        return Ok(Some(Assignment::Template(template_id)));
    }
    if let Some((start, end, grace)) = custom_times(value) {
        return Ok(Some(Assignment::Custom { start, end, grace }));
    }
    Err(())
}

fn custom_times(value: &str) -> Option<(Time, Time, i32)> {
    let (range, grace) = match value.rsplit_once(" grace ") {
        Some((range, grace)) => (range, grace.parse::<i32>().ok()?),
        None => (value, 15),
    };
    if !(0..=120).contains(&grace) {
        return None;
    }
    let (start, end) = range.split_once('-')?;
    let start = super::parse_time(start).ok()?;
    let end = super::parse_time(end).ok()?;
    if start == end {
        return None;
    }
    Some((start, end, grace))
}

type DutyResolution = (
    Vec<EmployeePattern>,
    Vec<RosterImportEmployee>,
    crate::models::shift::DutyRosterReview,
);

/// Matches Duty Roster names to staff and drops cells in a payroll-locked period.
async fn resolve_duty_roster(
    conn: &mut sqlx::PgConnection,
    company: Uuid,
    batch: &RosterImportBatch,
    today: Date,
) -> AppResult<DutyResolution> {
    use super::duty_roster::{NameMatch, alias_key, match_name, monday_of};
    use crate::models::shift::{DutyRosterName, DutyRosterReview, DutyRosterSkipped};

    let duty = batch
        .duty_roster
        .as_ref()
        .ok_or_else(|| invalid("Not a Duty Roster"))?;
    if batch.rows.len() > MAX_ROWS {
        return Err(invalid("Maximum 1000 employee rows per workbook"));
    }
    if !duty.unreadable.is_empty() {
        let problems: Vec<String> = duty
            .unreadable
            .iter()
            .take(MAX_ERRORS)
            .map(|cell| {
                format!(
                    "{} · {} · \"{}\" is not a shift time, OFF, PH or AL",
                    cell.name,
                    super::duty_roster::month_day(cell.date),
                    cell.text
                )
            })
            .collect();
        return Err(invalid(problems.join("\n")));
    }
    let staff_rows =
        shifts::overview_for_date(&mut *conn, company, batch.effective_from, true).await?;
    let staff: Vec<(Uuid, String, String)> = staff_rows
        .iter()
        .map(|p| {
            (
                p.employee_id,
                p.full_name.clone(),
                p.employee_number.clone(),
            )
        })
        .collect();
    let aliases = crate::repositories::roster_name_aliases::list(&mut *conn, company).await?;
    let choices: std::collections::HashMap<String, Uuid> = duty
        .name_choices
        .iter()
        .filter(|choice| staff.iter().any(|p| p.0 == choice.employee_id))
        .map(|choice| (alias_key(&choice.name), choice.employee_id))
        .collect();

    let mut names = Vec::new();
    let mut skipped = Vec::new();
    let mut by_employee: BTreeMap<Uuid, ([Option<Assignment>; 7], Vec<String>)> = BTreeMap::new();
    let templates = std::collections::HashMap::new();
    for row in &batch.rows {
        let name = row.employee_number.trim().to_owned();
        let key = alias_key(&name);
        let (status, employee_id, candidates) = if let Some(&id) = choices.get(&key) {
            ("chosen", Some(id), Vec::new())
        } else {
            match match_name(&name, &staff, &aliases) {
                NameMatch::Matched(id) => ("matched", Some(id), Vec::new()),
                NameMatch::Ambiguous(ids) => ("ambiguous", None, ids),
                NameMatch::Unmatched => ("unmatched", None, Vec::new()),
            }
        };
        names.push(DutyRosterName {
            name: name.clone(),
            status: status.to_owned(),
            employee_id,
            candidates,
        });
        let Some(employee_id) = employee_id else {
            skipped.push(DutyRosterSkipped {
                name,
                reason: status.to_owned(),
                date: None,
                detail: String::new(),
            });
            continue;
        };
        let mut pattern = [None; 7];
        for (index, cell) in row.weekdays.iter().enumerate() {
            let date = duty.week_start + Duration::days(index as i64);
            if date < today || date < batch.effective_from {
                continue;
            }
            if let Ok(assignment) = classify_cell(cell, &templates) {
                pattern[(index + 1) % 7] = assignment;
            }
        }
        let entry = by_employee
            .entry(employee_id)
            .or_insert_with(|| ([None; 7], Vec::new()));
        for (slot, value) in entry.0.iter_mut().zip(pattern) {
            if let Some(value) = value {
                if slot.is_some_and(|existing| {
                    std::mem::discriminant(&existing) != std::mem::discriminant(&value)
                }) {
                    return Err(invalid(format!(
                        "{name}: two roster names point to the same employee with different shifts"
                    )));
                }
                *slot = Some(value);
            }
        }
        entry.1.push(name);
    }

    // Payroll lock: never change a date that a processed payroll run covers.
    let ids: Vec<Uuid> = by_employee.keys().copied().collect();
    let dates: Vec<Date> = (0..7)
        .map(|i| duty.week_start + Duration::days(i))
        .filter(|d| *d >= today)
        .collect();
    let locked: HashSet<(Uuid, Date)> =
        crate::repositories::roster_name_aliases::payroll_locked_dates(&mut *conn, &ids, &dates)
            .await?
            .into_iter()
            .collect();
    let mut patterns = Vec::new();
    let mut matched = Vec::new();
    for (employee_id, (mut pattern, roster_names)) in by_employee {
        for index in 0..7 {
            let date = monday_of(duty.week_start) + Duration::days(index as i64);
            if pattern[(index + 1) % 7].is_some() && locked.contains(&(employee_id, date)) {
                pattern[(index + 1) % 7] = None;
                skipped.push(DutyRosterSkipped {
                    name: roster_names.join(", "),
                    reason: "payroll_locked".to_owned(),
                    date: Some(date),
                    detail: String::new(),
                });
            }
        }
        if pattern.iter().all(Option::is_none) {
            continue;
        }
        let person = staff_rows
            .iter()
            .find(|p| p.employee_id == employee_id)
            .ok_or_else(|| invalid("An employee is unavailable for scheduling"))?;
        matched.push(RosterImportEmployee {
            employee_id,
            full_name: person.full_name.clone(),
            employee_number: person.employee_number.clone(),
        });
        patterns.push((employee_id, pattern));
    }
    let review = DutyRosterReview {
        week_start: duty.week_start,
        week_end: duty.week_end,
        names,
        skipped,
        notes: duty.notes.clone(),
        staff: staff_rows
            .iter()
            .map(|p| RosterImportEmployee {
                employee_id: p.employee_id,
                employee_number: p.employee_number.clone(),
                full_name: p.full_name.clone(),
            })
            .collect(),
    };
    Ok((patterns, matched, review))
}

async fn resolve_batch(
    conn: &mut sqlx::PgConnection,
    company: Uuid,
    batch: &RosterImportBatch,
    templates: &[crate::models::shift::ShiftTemplate],
    today: Date,
) -> AppResult<(Vec<EmployeePattern>, Vec<RosterImportEmployee>)> {
    if batch.rows.len() > MAX_ROWS {
        return Err(invalid("Maximum 1000 employee rows per workbook"));
    }
    if batch.duty_roster.is_some() {
        let (patterns, matched, _) = resolve_duty_roster(conn, company, batch, today).await?;
        return Ok((patterns, matched));
    }
    let staff = shifts::overview_for_date(&mut *conn, company, batch.effective_from, true).await?;
    let staff_by_number: std::collections::HashMap<&str, _> = staff
        .iter()
        .map(|person| (person.employee_number.as_str(), person))
        .collect();
    let templates_by_name: std::collections::HashMap<String, Uuid> = templates
        .iter()
        .map(|item| (item.name.to_ascii_lowercase(), item.id))
        .collect();

    let mut seen = HashSet::new();
    let mut problems = Vec::new();
    let mut patterns = Vec::new();
    let mut matched = Vec::new();
    for row in &batch.rows {
        let number = row.employee_number.trim();
        if row.weekdays.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let Some(&person) = staff_by_number.get(number) else {
            problems.push(format!(
                "Employee roster row {} · Enter a valid employee number for this company",
                row.row
            ));
            if problems.len() >= MAX_ERRORS {
                break;
            }
            continue;
        };
        if !seen.insert(person.employee_id) {
            problems.push(format!(
                "Employee roster row {} · Duplicate employee number",
                row.row
            ));
            if problems.len() >= MAX_ERRORS {
                break;
            }
            continue;
        }
        let mut pattern = [None; 7];
        for (index, cell) in row.weekdays.iter().enumerate() {
            match classify_cell(cell, &templates_by_name) {
                Ok(assignment) => pattern[(index + 1) % 7] = assignment,
                Err(()) => problems.push(format!(
                    "Employee roster row {} · {} {}",
                    row.row,
                    WEEKDAYS[index],
                    shift_cell_problem(cell)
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
    if patterns.is_empty() && batch.settings.is_empty() && batch.duty_roster.is_none() {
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
    today: Date,
) -> AppResult<RosterImportPreview> {
    validate_date(pool, company, batch.effective_from).await?;
    let mut conn = pool.acquire().await?;
    let (settings, plan, staff) = review_import(&mut conn, company, &batch, false, today).await?;
    let duty_roster = if batch.duty_roster.is_some() {
        Some(
            resolve_duty_roster(&mut conn, company, &batch, today)
                .await?
                .2,
        )
    } else {
        None
    };
    Ok(RosterImportPreview {
        setting_changes: settings.changes(),
        batch,
        preview: plan.into_preview(),
        staff,
        duty_roster,
    })
}

async fn review_import(
    conn: &mut sqlx::PgConnection,
    company: Uuid,
    batch: &RosterImportBatch,
    lock: bool,
    today: Date,
) -> AppResult<(
    super::import_settings::SettingsPlan,
    super::bulk::BatchPlan,
    Vec<RosterImportEmployee>,
)> {
    if lock {
        shift_templates::lock_for_import(&mut *conn, company).await?;
    }
    let existing = shift_templates::list(&mut *conn, company).await?;
    let settings = super::import_settings::stage(company, &existing, &batch.settings)?;
    // Prefilled roster cells may still carry the original name of a renamed definition.
    let mut choices = settings.templates.clone();
    choices.extend(
        existing
            .iter()
            .filter(|old| !settings.templates.iter().any(|t| t.name == old.name))
            .cloned(),
    );
    let (patterns, staff) = resolve_batch(conn, company, batch, &choices, today).await?;
    if lock {
        let ids: Vec<_> = patterns.iter().map(|(id, _)| *id).collect();
        crate::repositories::employees::lock_many_for_update(&mut *conn, &ids, company).await?;
    }
    let mut plan = super::bulk::plan(
        conn,
        company,
        batch.effective_from,
        &patterns,
        batch.scope,
        &settings.templates,
    )
    .await?;
    // Bind the reviewed assignments and their input definitions to this publication.
    let token_data = serde_json::to_vec(&(&plan.token, batch, existing))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    plan.token = crate::core::crypto::sha256_hex(&token_data);
    Ok((settings, plan, staff))
}

pub async fn publish_import(
    pool: &PgPool,
    company: Uuid,
    request: &PublishRosterImport,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<BulkShiftPublished> {
    validate_date(pool, company, request.batch.effective_from).await?;
    let tz = crate::services::attendance_service::get_company_timezone(pool, company).await;
    let mut tx = pool.begin().await?;
    let (today, _) = crate::repositories::clock::date_and_time_in_tz(&mut *tx, &tz).await?;
    let (settings, plan, _) = review_import(&mut tx, company, &request.batch, true, today).await?;
    if request.token != plan.token {
        return Err(AppError::Conflict(
            "Schedules or shift settings changed. Preview the workbook again.".into(),
        ));
    }
    settings.save(&mut tx, actor, audit_meta).await?;
    if let Some(duty) = &request.batch.duty_roster {
        for choice in &duty.name_choices {
            let alias = super::duty_roster::alias_key(&choice.name);
            if !alias.is_empty() && alias.chars().count() <= 100 {
                crate::repositories::roster_name_aliases::upsert(
                    &mut *tx,
                    company,
                    &alias,
                    choice.employee_id,
                    actor,
                )
                .await?;
            }
        }
    }
    let (result, notified_ids) = super::bulk::apply_plan(
        &mut tx,
        company,
        request.batch.effective_from,
        request.batch.scope,
        plan,
        Publication {
            token: &request.token,
            replace_ids: &request.replace_ids,
            exclude_ids: &request.exclude_ids,
        },
        actor,
        audit_meta,
        &tz,
    )
    .await?;
    tx.commit().await?;
    if !notified_ids.is_empty() {
        let _ = crate::services::notification_service::notify_shift_published(
            pool,
            company,
            &notified_ids,
            &format!(
                "Your shift roster starting {} has been published.",
                request.batch.effective_from
            ),
        )
        .await;
    }
    Ok(result)
}

#[cfg(test)]
pub fn build_duty_roster_workbook_for_test(start: Date, names: &[String]) -> AppResult<Vec<u8>> {
    build_duty_roster_workbook(start, names, &HashSet::new())
}

#[cfg(test)]
pub fn build_duty_roster_workbook_with_holidays_for_test(
    start: Date,
    names: &[String],
    holidays: &HashSet<Date>,
) -> AppResult<Vec<u8>> {
    build_duty_roster_workbook(start, names, holidays)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::error::AppError;
    use crate::models::shift::{EmployeeShiftOverviewRow, ShiftTemplate};

    fn row(number: &str, name: &str, cells: [&str; 7]) -> RosterSheetRow {
        RosterSheetRow {
            employee_number: number.into(),
            full_name: name.into(),
            cells: cells.map(str::to_owned),
        }
    }

    fn morning() -> ShiftTemplate {
        let at = crate::core::datetime::utc_ymd_hms(2026, 12, 2, 0, 0, 0).unwrap();
        ShiftTemplate {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            name: "Morning".into(),
            is_open: false,
            start_time: crate::core::datetime::hms(9, 0, 0).unwrap(),
            end_time: crate::core::datetime::hms(18, 0, 0).unwrap(),
            grace_minutes: 15,
            unpaid_break_minutes: None,
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn dated_roster_round_trips_the_name_and_skips_past_dates() {
        let monday = crate::core::datetime::ymd(2026, 11, 30).unwrap();
        let today = crate::core::datetime::ymd(2026, 12, 2).unwrap();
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
        let sheet = workbook.worksheet_range(ROSTER_SHEET).unwrap();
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

        let batch = parse_roster_workbook(
            &bytes,
            crate::core::datetime::ymd(2026, 1, 1).unwrap(),
            today,
            RosterScope::WeekOnly,
        )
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
    fn repeating_week_keeps_monday_when_activation_is_midweek() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let wednesday = monday + Duration::days(2);
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Morning", "", "", "", "", "", ""])],
            &[morning()],
        )
        .unwrap();
        let batch =
            parse_roster_workbook(&bytes, wednesday, wednesday, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.rows[0].weekdays[0], "Morning");
        assert_eq!(batch.effective_from, wednesday);
        assert_eq!(batch.settings[0].template_id, Some(Uuid::nil()));
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("09:00"));
        assert!(
            parse_roster_workbook(
                &bytes,
                wednesday + Duration::days(7),
                wednesday,
                RosterScope::RepeatWeekly
            )
            .is_ok()
        );
    }

    #[test]
    fn reserved_template_names_and_open_settings_round_trip() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let mut shift = morning();
        shift.name = "Flexi".into();
        shift.is_open = true;
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Shift: Flexi", "", "", "", "", "", ""])],
            &[shift],
        )
        .unwrap();
        let batch = parse_roster_workbook(&bytes, monday, monday, RosterScope::WeekOnly).unwrap();
        assert_eq!(batch.settings.len(), 1);
        assert_eq!(batch.settings[0].name, "Flexi");
        assert_eq!(batch.settings[0].mode, "open");
        assert!(batch.settings[0].start_time.is_none());
        assert!(batch.settings[0].grace_minutes.is_none());
        assert_eq!(batch.rows[0].weekdays[0], "Shift: Flexi");
    }

    #[test]
    fn validates_new_and_edited_settings_without_requiring_a_template_id() {
        let mut setting = RosterSetting {
            row: 5,
            template_id: None,
            name: "Night".into(),
            mode: "work".into(),
            start_time: Some("22:00".into()),
            end_time: Some("07:00".into()),
            grace_minutes: Some(0),
        };
        assert!(validate_settings(std::slice::from_ref(&setting)).is_ok());
        let mut duplicate = setting.clone();
        duplicate.name = "NIGHT".into();
        assert!(validate_settings(&[setting.clone(), duplicate]).is_err());
        setting.grace_minutes = Some(-1);
        assert!(validate_settings(std::slice::from_ref(&setting)).is_err());
        setting.grace_minutes = None;
        setting.mode = "open".into();
        assert!(validate_settings(std::slice::from_ref(&setting)).is_err());
        setting.start_time = None;
        setting.end_time = None;
        assert!(validate_settings(&[setting]).is_ok());
    }

    #[test]
    fn a_future_week_starts_on_its_monday() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Flexi", "", "", "", "", "", ""])],
            &[],
        )
        .unwrap();
        let batch = parse_roster_workbook(
            &bytes,
            monday,
            crate::core::datetime::ymd(2026, 12, 2).unwrap(),
            RosterScope::WeekOnly,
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
        let start = crate::core::datetime::ymd(2026, 12, 8).unwrap();
        let batch = parse_roster_workbook(
            &bytes,
            start,
            crate::core::datetime::ymd(2026, 12, 2).unwrap(),
            RosterScope::RepeatWeekly,
        )
        .unwrap();
        assert_eq!(batch.effective_from, start);
        assert_eq!(batch.rows[0].weekdays[0], "Flexi");
    }

    #[test]
    fn a_past_week_is_rejected() {
        let monday = crate::core::datetime::ymd(2026, 11, 23).unwrap();
        let bytes = build_roster_workbook(
            monday,
            &[row("E01", "Aina", ["Flexi", "", "", "", "", "", ""])],
            &[],
        )
        .unwrap();
        let error = parse_roster_workbook(
            &bytes,
            monday,
            crate::core::datetime::ymd(2026, 12, 2).unwrap(),
            RosterScope::WeekOnly,
        )
        .unwrap_err();
        assert!(matches!(error, AppError::BadRequest(message) if message.contains("past")));
    }

    #[test]
    fn every_template_includes_an_example_shift_that_is_not_imported() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let bytes = build_roster_workbook(monday, &[], &[morning()]).unwrap();
        let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes.as_slice())).unwrap();
        let sheet = workbook.worksheet_range(SETTINGS_SHEET).unwrap();
        assert_eq!(cell(&sheet, 1, 0).as_deref(), Some(SAMPLE_SHIFT));
        assert_eq!(cell(&sheet, 1, 1).as_deref(), Some("work"));
        assert_eq!(cell(&sheet, 1, 2).as_deref(), Some("22"));
        assert_eq!(cell(&sheet, 1, 3).as_deref(), Some("7"));
        assert_eq!(cell(&sheet, 1, 4).as_deref(), Some("10"));
        assert_eq!(cell(&sheet, 2, 0).as_deref(), Some("Flexi"));
        assert_eq!(cell(&sheet, 5, 0).as_deref(), Some("Morning"));
        let batch = parse_roster_workbook(&bytes, monday, monday, RosterScope::WeekOnly).unwrap();
        assert_eq!(batch.settings.len(), 1);
        assert_eq!(batch.settings[0].name, "Morning");
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("09:00"));
        let choices = workbook
            .defined_names()
            .iter()
            .find(|(name, _)| name == "RosterChoices")
            .map(|(_, formula)| formula.as_str())
            .unwrap_or("");
        assert_eq!(choices, roster_choices().trim_start_matches('='));
        assert!(!choices.contains(','));
        assert!(!choices.contains("$A$2"));
        assert!(classify_cell(SAMPLE_SHIFT, &template_lookup(&[])).is_err());
        assert_eq!(
            shift_cell_problem(SAMPLE_SHIFT),
            "uses Example Night. Copy it onto a blank Shift settings row and rename it before using it"
        );
        let mut named = morning();
        named.name = SAMPLE_SHIFT.into();
        assert!(matches!(
            classify_cell(SAMPLE_SHIFT, &template_lookup(&[named])),
            Ok(Some(Assignment::Template(_)))
        ));
    }

    #[test]
    fn hour_numbers_from_1_to_24_configure_a_new_shift() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let bytes = settings_workbook(|settings| {
            settings.write_string(1, 0, "Night").unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings.write_number(1, 2, 24).unwrap();
            settings.write_number(1, 3, 8).unwrap();
            settings.write_number(1, 4, 10).unwrap();
        });
        let batch =
            parse_roster_workbook(&bytes, monday, monday, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.settings[0].name, "Night");
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("00:00"));
        assert_eq!(batch.settings[0].end_time.as_deref(), Some("08:00"));
        assert_eq!(batch.settings[0].grace_minutes, Some(10));

        let text_hours = settings_workbook(|settings| {
            settings.write_string(1, 0, "Split").unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings.write_string(1, 2, "1").unwrap();
            settings.write_string(1, 3, "24").unwrap();
        });
        let batch =
            parse_roster_workbook(&text_hours, monday, monday, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("01:00"));
        assert_eq!(batch.settings[0].end_time.as_deref(), Some("00:00"));

        let invalid = settings_workbook(|settings| {
            settings.write_string(1, 0, "Bad").unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings.write_number(1, 2, 25).unwrap();
            settings.write_number(1, 3, 8).unwrap();
        });
        let error =
            parse_roster_workbook(&invalid, monday, monday, RosterScope::RepeatWeekly).unwrap_err();
        assert!(matches!(error, AppError::BadRequest(message) if message.contains("time of day")));

        let formatted = settings_workbook(|settings| {
            let time_format = Format::new().set_num_format("hh:mm:ss");
            settings.write_string(1, 0, "Clock").unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings
                .write_number_with_format(1, 2, 22.0, &time_format)
                .unwrap();
            settings
                .write_number_with_format(1, 3, 24.0, &time_format)
                .unwrap();
        });
        let batch =
            parse_roster_workbook(&formatted, monday, monday, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("22:00"));
        assert_eq!(batch.settings[0].end_time.as_deref(), Some("00:00"));
    }

    #[test]
    fn a_saved_example_night_template_still_round_trips() {
        let monday = crate::core::datetime::ymd(2026, 12, 7).unwrap();
        let kept = settings_workbook(|settings| {
            settings.write_string(1, 0, SAMPLE_SHIFT).unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings.write_string(1, 2, "22").unwrap();
            settings.write_string(1, 3, "6").unwrap();
            settings
                .write_string(1, 5, Uuid::nil().to_string())
                .unwrap();
        });
        let batch =
            parse_roster_workbook(&kept, monday, monday, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.settings[0].name, SAMPLE_SHIFT);
        assert_eq!(batch.settings[0].template_id, Some(Uuid::nil()));
        assert_eq!(batch.settings[0].start_time.as_deref(), Some("22:00"));
        assert_eq!(batch.settings[0].end_time.as_deref(), Some("06:00"));

        let sample_only = settings_workbook(|settings| {
            settings.write_string(1, 0, SAMPLE_SHIFT).unwrap();
            settings.write_string(1, 1, "work").unwrap();
            settings.write_string(1, 2, "1").unwrap();
            settings.write_string(1, 3, "2").unwrap();
        });
        let batch =
            parse_roster_workbook(&sample_only, monday, monday, RosterScope::RepeatWeekly).unwrap();
        assert!(batch.settings.is_empty());
    }

    fn cell(sheet: &calamine::Range<calamine::Data>, row: usize, column: usize) -> Option<String> {
        sheet.get((row, column)).map(ToString::to_string)
    }

    fn settings_workbook(fill: impl FnOnce(&mut rust_xlsxwriter::Worksheet)) -> Vec<u8> {
        let mut workbook = Workbook::new();
        let settings = workbook.add_worksheet().set_name(SETTINGS_SHEET).unwrap();
        for (column, title) in SETTINGS_HEADERS.iter().enumerate() {
            settings.write_string(0, column as u16, *title).unwrap();
        }
        fill(settings);
        let roster = workbook.add_worksheet().set_name(ROSTER_SHEET).unwrap();
        for (column, title) in std::iter::once(EMPLOYEE_HEADER).chain(WEEKDAYS).enumerate() {
            roster.write_string(0, column as u16, title).unwrap();
        }
        workbook.save_to_buffer().unwrap()
    }

    fn template_lookup(list: &[ShiftTemplate]) -> std::collections::HashMap<String, Uuid> {
        let mut map = std::collections::HashMap::with_capacity(list.len());
        for t in list {
            map.entry(t.name.to_ascii_lowercase()).or_insert(t.id);
        }
        map
    }

    #[test]
    fn cell_values_cover_flexi_company_templates_and_custom_hours() {
        let template = morning();
        let templates = template_lookup(std::slice::from_ref(&template));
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
            row_template_id: None,
            has_date_override: false,
            off_once: false,
            current_effective_from: None,
            next_effective_from: None,
        };
        assert_eq!(roster_cell_token(&person, None), "Flexi");
        person.row_is_open = Some(false);
        person.row_is_day_off = Some(true);
        assert_eq!(roster_cell_token(&person, None), "Off");
        person.row_is_day_off = Some(false);
        person.row_template_name = Some("Flexi".into());
        let mut named = template.clone();
        named.name = "Flexi".into();
        person.row_start_time = Some(named.start_time);
        person.row_end_time = Some(named.end_time);
        person.row_grace_minutes = Some(named.grace_minutes);
        assert_eq!(roster_cell_token(&person, Some(&named)), "Shift: Flexi");
        person.row_template_name = None;
        person.row_start_time = Some(crate::core::datetime::hms(9, 0, 0).unwrap());
        person.row_end_time = Some(crate::core::datetime::hms(18, 0, 0).unwrap());
        person.row_grace_minutes = Some(15);
        assert_eq!(roster_cell_token(&person, None), "09:00-18:00");
        person.row_grace_minutes = Some(10);
        assert_eq!(roster_cell_token(&person, None), "09:00-18:00 grace 10");
        person.row_is_active = None;
        assert_eq!(roster_cell_token(&person, None), "Company");
    }
}
