//! Hotel "Duty Roster" workbook layout for the weekly shift import.
//!
//! The sheet holds one block per day, laid out in a grid (usually three
//! across). Each block starts with a header such as `28/12 ( MON )` or
//! `01/01 ( FRI ) PH`, followed by rows of `Name | Shift`. The title, for
//! example `Duty Roster : 28.12.2026 - 03.01.2027`, gives the year and handles
//! the December to January rollover.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use time::{Date, Duration};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};

const MAX_GRID_ROWS: usize = 2000;
const MAX_GRID_COLS: usize = 64;
const MAX_BLOCK_ROWS: usize = 200;
const WEEKDAY_SHORT: [&str; 7] = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];

fn invalid(message: impl Into<String>) -> AppError {
    AppError::BadRequest(message.into())
}

/// One `Name | Shift` row inside a day block.
#[derive(Debug, Clone)]
pub struct DutyEntry {
    pub date: Date,
    /// Excel row, 1-based, for messages.
    pub row: usize,
    pub name: String,
    pub shift: String,
}

#[derive(Debug, Clone)]
pub struct DutyRoster {
    pub sheet: String,
    pub entries: Vec<DutyEntry>,
    /// Distinct dates found, ascending.
    pub dates: Vec<Date>,
}

type Grid = BTreeMap<(usize, usize), String>;

fn cell_text(value: &Data) -> Option<String> {
    let text = match value {
        Data::Empty => return None,
        Data::String(value) => value.clone(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) => {
            if value.fract() == 0.0 {
                format!("{value:.0}")
            } else {
                value.to_string()
            }
        }
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => {
            let (_, month, day, ..) = value.to_ymd_hms_milli();
            format!("{day:02}/{month:02}")
        }
        Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Error(_) => return None,
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

fn read_grid(workbook: &mut Xlsx<Cursor<&[u8]>>, sheet: &str) -> AppResult<Grid> {
    let range = workbook
        .worksheet_range(sheet)
        .map_err(|error| invalid(format!("Invalid roster workbook: {error}")))?;
    let mut grid = Grid::new();
    let Some((start_row, start_col)) = range.start() else {
        return Ok(grid);
    };
    for (row, col, value) in range.cells() {
        let row = row + start_row as usize;
        let col = col + start_col as usize;
        if row >= MAX_GRID_ROWS || col >= MAX_GRID_COLS {
            continue;
        }
        if let Some(text) = cell_text(value) {
            grid.insert((row, col), text);
        }
    }
    Ok(grid)
}

fn weekday_index(label: &str) -> Option<usize> {
    let upper = label.trim().to_ascii_uppercase();
    let short = upper.get(..3)?;
    WEEKDAY_SHORT.iter().position(|day| *day == short)
}

/// `28/12 ( MON )`, `01/01 ( FRI ) PH`, `1/1 (Fri)`. Returns day, month and weekday.
pub fn day_header(text: &str) -> Option<(u32, u32, Option<usize>)> {
    let text = text.trim();
    let (day, rest) = split_number(text)?;
    let rest = rest.trim_start().strip_prefix('/')?;
    let (month, rest) = split_number(rest.trim_start())?;
    let rest = rest.trim_start().strip_prefix('(')?;
    let close = rest.find(')')?;
    let weekday = weekday_index(&rest[..close])?;
    if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
        return None;
    }
    Some((day, month, Some(weekday)))
}

fn split_number(text: &str) -> Option<(u32, &str)> {
    let end = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map_or(text.len(), |(index, _)| index);
    if end == 0 || end > 4 {
        return None;
    }
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// Finds `dd.mm.yyyy - dd.mm.yyyy` (also `/` or `-` separators) in a title.
fn title_range(text: &str) -> Option<(Date, Date)> {
    let mut dates = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_digit() || matches!(chars[index], '.' | '/' | '-'))
            {
                index += 1;
            }
            let token: String = chars[start..index].iter().collect();
            if let Some(date) = full_date(&token) {
                dates.push(date);
            }
        } else {
            index += 1;
        }
    }
    match dates.as_slice() {
        [start, end, ..] if end >= start => Some((*start, *end)),
        [start] => Some((*start, *start + Duration::days(6))),
        _ => None,
    }
}

fn full_date(token: &str) -> Option<Date> {
    let parts: Vec<&str> = token
        .trim_matches(|c| matches!(c, '.' | '/' | '-'))
        .split(['.', '/', '-'])
        .collect();
    if parts.len() != 3 || parts[2].len() != 4 {
        return None;
    }
    let day = parts[0].parse().ok()?;
    let month = parts[1].parse().ok()?;
    let year = parts[2].parse().ok()?;
    crate::core::datetime::ymd(year, month, day)
}

fn make_date(year: i32, month: u32, day: u32) -> Option<Date> {
    crate::core::datetime::ymd(year, month, day)
}

/// Picks the year for a `dd/mm` header.
fn resolve_date(
    day: u32,
    month: u32,
    weekday: Option<usize>,
    range: Option<(Date, Date)>,
    fallback: Date,
) -> Option<Date> {
    if let Some((start, end)) = range {
        for year in start.year()..=end.year() {
            if let Some(date) = make_date(year, month, day)
                && date >= start - Duration::days(3)
                && date <= end + Duration::days(3)
            {
                return Some(date);
            }
        }
        // Outside the title range: still use the title's year nearest the range.
        return make_date(start.year(), month, day);
    }
    // No title: choose the year that puts the date closest to the chosen week
    // and, when possible, matches the weekday written in the header.
    let mut best: Option<(i64, Date)> = None;
    for year in (fallback.year() - 1)..=(fallback.year() + 1) {
        let Some(date) = make_date(year, month, day) else {
            continue;
        };
        if weekday.is_some_and(|w| date.weekday().number_days_from_monday() as usize != w) {
            continue;
        }
        let distance = (date - fallback).whole_days().abs();
        if best.is_none_or(|(best_distance, _)| distance < best_distance) {
            best = Some((distance, date));
        }
    }
    best.map(|(_, date)| date)
        .or_else(|| make_date(fallback.year(), month, day))
}

/// Returns the parsed Duty Roster when any sheet has `dd/mm ( DAY )` headers.
/// `fallback` is the week chosen in the dialog, used only when no title gives the year.
pub fn detect_duty_roster(bytes: &[u8], fallback: Date) -> AppResult<Option<DutyRoster>> {
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes))
        .map_err(|error| invalid(format!("Invalid roster workbook: {error}")))?;
    let mut best: Option<(usize, DutyRoster)> = None;
    for sheet in workbook.sheet_names() {
        let grid = read_grid(&mut workbook, &sheet)?;
        // The existing template has "Employee no." in its first column.
        if grid.iter().any(|((row, col), value)| {
            *row < 5 && *col == 0 && value.eq_ignore_ascii_case("Employee no.")
        }) {
            continue;
        }
        let headers: Vec<_> = grid
            .iter()
            .filter_map(|(&(row, col), value)| day_header(value).map(|h| (row, col, h)))
            .collect();
        if headers.is_empty() {
            continue;
        }
        let range = grid.values().find_map(|value| title_range(value));
        let header_positions: std::collections::HashSet<(usize, usize)> =
            headers.iter().map(|(row, col, _)| (*row, *col)).collect();
        let mut entries = Vec::new();
        let mut dates = Vec::new();
        let mut filled = 0;
        for (row, col, (day, month, weekday)) in headers {
            let Some(date) = resolve_date(day, month, weekday, range, fallback) else {
                return Err(invalid(format!(
                    "{sheet}: {day:02}/{month:02} is not a valid date"
                )));
            };
            if !dates.contains(&date) {
                dates.push(date);
            }
            for offset in 1..=MAX_BLOCK_ROWS {
                let current = row + offset;
                if current >= MAX_GRID_ROWS {
                    break;
                }
                // Stop at the next day header in this block's columns.
                if header_positions.contains(&(current, col))
                    || header_positions.contains(&(current, col + 1))
                {
                    break;
                }
                let name = grid.get(&(current, col)).cloned().unwrap_or_default();
                let shift = grid.get(&(current, col + 1)).cloned().unwrap_or_default();
                if name.is_empty() && shift.is_empty() {
                    break;
                }
                if day_header(&name).is_some() || day_header(&shift).is_some() {
                    break;
                }
                if !shift.is_empty() {
                    filled += 1;
                }
                entries.push(DutyEntry {
                    date,
                    row: current + 1,
                    name,
                    shift,
                });
            }
        }
        dates.sort();
        let roster = DutyRoster {
            sheet,
            entries,
            dates,
        };
        if best.as_ref().is_none_or(|(count, _)| filled > *count) {
            best = Some((filled, roster));
        }
    }
    Ok(best.map(|(_, roster)| roster))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DutyShift {
    /// Empty cell: keep the current assignment.
    Unchanged,
    Work {
        start: time::Time,
        end: time::Time,
        note: Option<String>,
    },
    Off {
        label: String,
    },
    Unknown,
}

/// Removes bracketed notes such as `(2.30-3)` and returns the rest plus the notes.
fn split_notes(text: &str) -> (String, Vec<String>) {
    let mut rest = String::new();
    let mut notes = Vec::new();
    let mut depth = 0usize;
    let mut note = String::new();
    for c in text.chars() {
        match c {
            '(' | '（' => {
                depth += 1;
                if depth > 1 {
                    note.push(c);
                }
            }
            ')' | '）' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let note_text = note.trim().to_owned();
                    if !note_text.is_empty() {
                        notes.push(note_text);
                    }
                    note.clear();
                } else {
                    note.push(c);
                }
            }
            _ if depth > 0 => note.push(c),
            _ => rest.push(c),
        }
    }
    if depth > 0 {
        rest.push_str(&note);
    }
    (rest.split_whitespace().collect::<Vec<_>>().join(" "), notes)
}

/// `7am`, `2.30pm`, `10.30 pm`, `7:30am`, `12am`, `14:30`.
fn clock(text: &str) -> Option<time::Time> {
    let lower = text.trim().to_ascii_lowercase();
    let (body, meridiem) = if let Some(body) = lower.strip_suffix("am") {
        (body, Some(false))
    } else if let Some(body) = lower.strip_suffix("pm") {
        (body, Some(true))
    } else {
        (lower.as_str(), None)
    };
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let (hour_text, minute_text) = match body.split_once(['.', ':']) {
        Some((hour, minute)) => (hour, minute),
        None => (body, "0"),
    };
    let mut hour: u32 = hour_text.trim().parse().ok()?;
    let minute: u32 = minute_text.trim().parse().ok()?;
    if minute > 59 {
        return None;
    }
    match meridiem {
        Some(pm) => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour == 12 {
                hour = 0;
            }
            if pm {
                hour += 12;
            }
        }
        None => {
            // Bare numbers are ambiguous on a roster; require am/pm or a colon.
            if !body.contains(':') || hour > 23 {
                return None;
            }
        }
    }
    crate::core::datetime::hms(hour, minute, 0)
}

fn is_off_label(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    let word = |prefix: &str| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_ascii_alphabetic()))
    };
    word("OFF")
        || word("OFFDAY")
        || word("PH")
        || word("AL")
        || word("RD")
        || word("REST")
        || upper.starts_with("OFF DAY")
        || upper.starts_with("DAY OFF")
        || upper.starts_with("ANNUAL LEAVE")
        || upper.starts_with("PUBLIC HOLIDAY")
}

pub fn parse_shift(text: &str) -> DutyShift {
    let text = text.trim();
    if text.is_empty() {
        return DutyShift::Unchanged;
    }
    if is_off_label(text) {
        return DutyShift::Off {
            label: text.to_owned(),
        };
    }
    let (rest, notes) = split_notes(text);
    if is_off_label(&rest) {
        return DutyShift::Off {
            label: text.to_owned(),
        };
    }
    let normalized = rest.replace(['–', '—', '~'], "-").replace(" to ", "-");
    if let Some((start, end)) = normalized.split_once('-')
        && let (Some(start), Some(end)) = (clock(start), clock(end))
        && start != end
    {
        return DutyShift::Work {
            start,
            end,
            note: (!notes.is_empty()).then(|| notes.join("; ")),
        };
    }
    DutyShift::Unknown
}

fn normalize_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn alias_key(name: &str) -> String {
    normalize_name(name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameMatch {
    Matched(Uuid),
    Ambiguous(Vec<Uuid>),
    Unmatched,
}

/// Matches a roster nickname against staff: saved alias, employee number,
/// full name, first word, any word, then a prefix of any word.
pub fn match_name(
    name: &str,
    staff: &[(Uuid, String, String)],
    aliases: &HashMap<String, Uuid>,
) -> NameMatch {
    let key = normalize_name(name);
    if key.is_empty() {
        return NameMatch::Unmatched;
    }
    if let Some(id) = aliases.get(&key)
        && staff.iter().any(|(staff_id, _, _)| staff_id == id)
    {
        return NameMatch::Matched(*id);
    }
    let words = |full: &str| -> Vec<String> {
        full.split(|c: char| c.is_whitespace() || matches!(c, '-' | '/' | ',' | '.'))
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    for tier in 0..5 {
        let mut ids: Vec<Uuid> = staff
            .iter()
            .filter(|(_, full, number)| {
                let parts = words(full);
                match tier {
                    0 => number.trim().to_lowercase() == key,
                    1 => normalize_name(full) == key,
                    2 => parts.first().is_some_and(|first| *first == key),
                    3 => parts.contains(&key),
                    _ => {
                        key.chars().count() >= 2 && parts.iter().any(|word| word.starts_with(&key))
                    }
                }
            })
            .map(|person| person.0)
            .collect();
        ids.dedup();
        match ids.len() {
            0 => continue,
            1 => return NameMatch::Matched(ids[0]),
            _ => return NameMatch::Ambiguous(ids),
        }
    }
    NameMatch::Unmatched
}

pub fn monday_of(date: Date) -> Date {
    date - Duration::days(date.weekday().number_days_from_monday() as i64)
}

pub fn month_day(date: Date) -> String {
    format!("{:02}/{:02}", date.day(), u8::from(date.month()))
}

pub fn dotted(date: Date) -> String {
    format!(
        "{:02}.{:02}.{}",
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}

pub fn weekday_label(date: Date) -> &'static str {
    WEEKDAY_SHORT[date.weekday().number_days_from_monday() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::shift::RosterScope;
    use crate::services::shift_schedule_service::import::parse_roster_workbook;

    fn fixture() -> Vec<u8> {
        std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/salim-inn-duty-roster-28dec-03jan.xlsx"
        ))
        .expect("fixture")
    }

    fn date(y: i32, m: u32, d: u32) -> Date {
        crate::core::datetime::ymd(y, m, d).unwrap()
    }

    #[test]
    fn day_headers_are_recognised() {
        assert_eq!(day_header("28/12 ( MON )"), Some((28, 12, Some(0))));
        assert_eq!(day_header("01/01 ( FRI ) PH"), Some((1, 1, Some(4))));
        assert_eq!(day_header("Siow"), None);
        assert_eq!(day_header("7am - 2.30pm"), None);
    }

    #[test]
    fn shift_text_forms_parse() {
        let t = |h, m| crate::core::datetime::hms(h, m, 0).unwrap();
        let cases = [
            ("7am - 2.30pm", (7, 0), (14, 30)),
            ("7am- 2.30pm", (7, 0), (14, 30)),
            ("7am - 2.30pm (2.30-3)", (7, 0), (14, 30)),
            ("7am- 2.30pm (2.30-3)", (7, 0), (14, 30)),
            ("10.30pm- 6am", (22, 30), (6, 0)),
            ("10.30pm - 6am", (22, 30), (6, 0)),
            ("10.30 pm - 6am", (22, 30), (6, 0)),
            ("11.30pm - 7am", (23, 30), (7, 0)),
            ("11.30pm- 7am", (23, 30), (7, 0)),
            ("9am - 5.30pm", (9, 0), (17, 30)),
            ("3pm - 10.30pm", (15, 0), (22, 30)),
            ("6am - 2.30pm", (6, 0), (14, 30)),
            ("8am - 4.30pm", (8, 0), (16, 30)),
        ];
        for (text, start, end) in cases {
            match parse_shift(text) {
                DutyShift::Work {
                    start: s, end: e, ..
                } => {
                    assert_eq!((s, e), (t(start.0, start.1), t(end.0, end.1)), "{text}");
                }
                other => panic!("{text}: {other:?}"),
            }
        }
        assert_eq!(
            parse_shift("7am - 2.30pm (2.30-3)"),
            DutyShift::Work {
                start: t(7, 0),
                end: t(14, 30),
                note: Some("2.30-3".into())
            }
        );
        for text in ["OFF", "Offday 26/12", "PH 25/12", "PH", "AL25", "AL"] {
            assert!(matches!(parse_shift(text), DutyShift::Off { .. }), "{text}");
        }
        assert_eq!(parse_shift(""), DutyShift::Unchanged);
        assert_eq!(parse_shift("maybe"), DutyShift::Unknown);
    }

    #[test]
    fn example_roster_parses_all_seven_days_and_eight_people() {
        let today = date(2026, 12, 30);
        let batch =
            parse_roster_workbook(&fixture(), today, today, RosterScope::RepeatWeekly).unwrap();
        let duty = batch.duty_roster.as_ref().expect("duty roster detected");
        assert_eq!(
            batch.scope,
            RosterScope::WeekOnly,
            "repeat weekly is ignored"
        );
        assert_eq!(duty.week_start, date(2026, 12, 28));
        assert_eq!(duty.week_end, date(2027, 1, 3));
        assert_eq!(batch.effective_from, today);
        assert_eq!(
            duty.past_dates,
            vec![date(2026, 12, 28), date(2026, 12, 29)]
        );
        assert!(duty.unreadable.is_empty(), "{:?}", duty.unreadable);

        let roster = detect_duty_roster(&fixture(), today).unwrap().unwrap();
        assert_eq!(roster.sheet, "Duty Roster");
        assert_eq!(roster.dates.len(), 7);
        assert_eq!(roster.dates[0], date(2026, 12, 28));
        assert_eq!(roster.dates[6], date(2027, 1, 3));
        assert_eq!(roster.entries.len(), 56);
        for d in &roster.dates {
            assert_eq!(
                roster.entries.iter().filter(|e| e.date == *d).count(),
                8,
                "{d}"
            );
        }
        let mut names: Vec<String> = batch
            .rows
            .iter()
            .map(|r| r.employee_number.clone())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Alisa", "Mahathir", "Morgan", "Ranny", "Rowes", "Rurin", "Shally", "Siow"
            ]
        );

        let cell = |name: &str, day: usize| {
            batch
                .rows
                .iter()
                .find(|r| r.employee_number == name)
                .unwrap()
                .weekdays[day]
                .clone()
        };
        // Monday 28/12
        assert_eq!(cell("Siow", 0), "07:00-14:30");
        assert_eq!(cell("Morgan", 0), "22:30-06:00");
        assert_eq!(cell("Mahathir", 0), "23:30-07:00");
        assert_eq!(cell("Shally", 0), "Off");
        assert_eq!(cell("Ranny", 0), "Off");
        // Tuesday 29/12
        assert_eq!(cell("Mahathir", 1), "Off");
        assert_eq!(cell("Alisa", 1), "Off");
        // Wednesday 30/12
        assert_eq!(cell("Alisa", 2), "Off");
        // Thursday 31/12
        assert_eq!(cell("Siow", 3), "Off");
        assert_eq!(cell("Shally", 3), "07:00-14:30");
        // Friday 01/01 (next year)
        assert_eq!(cell("Rowes", 4), "Off");
        assert_eq!(cell("Ranny", 4), "Off");
        assert_eq!(cell("Siow", 4), "07:00-14:30");
        // Saturday 02/01
        assert_eq!(cell("Morgan", 5), "Off");
        assert_eq!(cell("Alisa", 5), "Off");
        // Sunday 03/01
        assert_eq!(cell("Rowes", 6), "Off");
        assert_eq!(cell("Rurin", 6), "Off");
        assert_eq!(cell("Ranny", 6), "06:00-14:30");
        assert_eq!(cell("Mahathir", 6), "23:30-07:00");

        let note = |name: &str, d: Date| {
            duty.notes
                .iter()
                .find(|n| n.name == name && n.date == d)
                .map(|n| n.text.clone())
        };
        assert_eq!(note("Siow", date(2026, 12, 28)).as_deref(), Some("2.30-3"));
        assert_eq!(
            note("Mahathir", date(2026, 12, 29)).as_deref(),
            Some("Offday 26/12")
        );
        assert_eq!(
            note("Alisa", date(2026, 12, 29)).as_deref(),
            Some("PH 25/12")
        );
        assert_eq!(note("Alisa", date(2026, 12, 30)).as_deref(), Some("AL25"));
        assert_eq!(note("Rowes", date(2027, 1, 1)).as_deref(), Some("PH"));
    }

    #[test]
    fn blank_template_sheet_is_read_when_it_is_the_only_filled_layout() {
        // The Blank template sheet has the same layout for 04/01-10/01 with empty shifts.
        let roster = detect_duty_roster(&fixture(), date(2026, 12, 30))
            .unwrap()
            .unwrap();
        assert_eq!(roster.entries.len(), 56);
    }

    #[test]
    fn nicknames_match_salim_inn_staff() {
        let staff: Vec<(Uuid, String, String)> = [
            ("EMP01", "Siow Sing Mee"),
            ("EMP03", "Roweslee Anak Ganja"),
            ("EMP04", "Rurin Anak Jabong"),
            ("EMP05", "Ranny Anak Edward Mejah"),
            ("EMP06", "Mahathir Bin Bujang"),
            ("EMP07", "Alisa Lenyan Anak Abat"),
            ("EMP08", "Marshal Morgan Anak Majang"),
            ("EMP009", "Shally Natasha Abdullah"),
        ]
        .iter()
        .map(|(n, f)| (Uuid::new_v4(), f.to_string(), n.to_string()))
        .collect();
        let aliases = HashMap::new();
        for (nick, full) in [
            ("Siow", "Siow Sing Mee"),
            ("Rowes", "Roweslee Anak Ganja"),
            ("Morgan", "Marshal Morgan Anak Majang"),
            ("Mahathir", "Mahathir Bin Bujang"),
            ("Shally", "Shally Natasha Abdullah"),
            ("Rurin", "Rurin Anak Jabong"),
            ("Alisa", "Alisa Lenyan Anak Abat"),
            ("Ranny", "Ranny Anak Edward Mejah"),
            ("rowes", "Roweslee Anak Ganja"),
            ("EMP08", "Marshal Morgan Anak Majang"),
        ] {
            match match_name(nick, &staff, &aliases) {
                NameMatch::Matched(id) => {
                    assert_eq!(staff.iter().find(|p| p.0 == id).unwrap().1, full, "{nick}");
                }
                other => panic!("{nick}: {other:?}"),
            }
        }
        assert_eq!(match_name("Nobody", &staff, &aliases), NameMatch::Unmatched);
        let mut twins = staff.clone();
        twins.push((Uuid::new_v4(), "Lee Morgan Tan".into(), "EMP10".into()));
        assert!(
            matches!(match_name("Morgan", &twins, &aliases), NameMatch::Ambiguous(ids) if ids.len() == 2)
        );
        // A saved alias wins.
        let mut saved = HashMap::new();
        saved.insert("morgan".to_string(), twins[8].0);
        assert_eq!(
            match_name("Morgan", &twins, &saved),
            NameMatch::Matched(twins[8].0)
        );
    }

    #[test]
    fn generated_duty_roster_template_round_trips() {
        let names: Vec<String> = ["Alisa Lenyan Anak Abat", "Siow Sing Mee"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let bytes =
            crate::services::shift_schedule_service::import::build_duty_roster_workbook_for_test(
                date(2026, 12, 28),
                &names,
            )
            .unwrap();
        let roster = detect_duty_roster(&bytes, date(2026, 12, 30))
            .unwrap()
            .unwrap();
        assert_eq!(roster.dates.len(), 7);
        assert_eq!(roster.dates[0], date(2026, 12, 28));
        assert_eq!(roster.dates[6], date(2027, 1, 3));
        assert_eq!(roster.entries.len(), 7 * 2);
        assert!(roster.entries.iter().all(|e| e.shift.is_empty()));
        assert!(roster.entries.iter().any(|e| e.name == "Siow Sing Mee"));
    }

    #[test]
    fn styled_duty_roster_template_is_importable_and_marks_holidays() {
        use calamine::Data;
        let holidays = std::collections::HashSet::from([date(2027, 1, 1)]);
        let names: Vec<String> = ["Siow Sing Mee", "Roweslee Anak Ganja"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let bytes = crate::services::shift_schedule_service::import::build_duty_roster_workbook_with_holidays_for_test(
            date(2026, 12, 28),
            &names,
            &holidays,
        )
        .unwrap();
        let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes.as_slice())).unwrap();
        let range = workbook.worksheet_range("Duty Roster").unwrap();
        let text = |r, c| {
            range
                .get_value((r, c))
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        assert_eq!(
            text(0, 0),
            "✿✿✿  Duty Roster : 28.12.2026 - 03.01.2027  ✿✿✿"
        );
        assert_eq!(text(1, 0), "28/12 ( MON )");
        assert_eq!(text(11, 3), "01/01 ( FRI ) PH");

        // Fill in the downloaded template as a user would, keeping everything else.
        let mut filled = rust_xlsxwriter::Workbook::new();
        for name in workbook.sheet_names() {
            let source = workbook.worksheet_range(&name).unwrap();
            let sheet = filled.add_worksheet().set_name(&name).unwrap();
            for (row, col, value) in source.cells() {
                if let Data::String(value) = value {
                    let row = row as u32;
                    let col = col as u16;
                    sheet.write_string(row, col, value).unwrap();
                }
            }
            if name == "Duty Roster" {
                sheet.write_string(2, 1, "7am - 2.30pm (2.30-3)").unwrap();
                sheet.write_string(12, 4, "PH").unwrap();
                sheet.write_string(22, 1, "AL25").unwrap();
            }
        }
        let filled = filled.save_to_buffer().unwrap();
        let today = date(2026, 12, 28);
        let batch =
            parse_roster_workbook(&filled, today, today, RosterScope::RepeatWeekly).unwrap();
        assert_eq!(batch.scope, RosterScope::WeekOnly);
        let duty = batch.duty_roster.as_ref().unwrap();
        assert_eq!(duty.week_start, date(2026, 12, 28));
        assert_eq!(duty.week_end, date(2027, 1, 3));
        let names: Vec<_> = batch
            .rows
            .iter()
            .map(|r| r.employee_number.as_str())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        let siow = batch
            .rows
            .iter()
            .find(|r| r.employee_number == "Siow Sing Mee")
            .unwrap();
        assert_eq!(siow.weekdays[0], "07:00-14:30");
        assert_eq!(siow.weekdays[4], "Off");
        assert_eq!(siow.weekdays[6], "Off");
        assert!(duty.unreadable.is_empty());

        let original =
            include_bytes!("../../../tests/fixtures/salim-inn-duty-roster-28dec-03jan.xlsx");
        let batch = parse_roster_workbook(original, today, today, RosterScope::WeekOnly).unwrap();
        assert!(batch.duty_roster.is_some());
        assert_eq!(batch.rows.len(), 8);
    }
}
