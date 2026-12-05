//! Date/time helpers and Serde wire-format adapters on top of [`time`].
//!
//! All API responses and backup JSON files keep exact RFC 3339 UTC strings for
//! [`time::OffsetDateTime`] and `HH:MM[:SS]` strings for [`time::Time`], matching
//! historical `chrono` wire behavior without transitive `chrono` dependencies.

use time::format_description::{BorrowedFormatItem, well_known::Rfc3339};
use time::macros::format_description;
use time::{Date, Month, OffsetDateTime, Time, UtcOffset};

const FMT_YMD: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");
const FMT_YMD_COMPACT: &[BorrowedFormatItem<'static>] = format_description!("[year][month][day]");
const FMT_HM: &[BorrowedFormatItem<'static>] = format_description!("[hour]:[minute]");
const FMT_HMS: &[BorrowedFormatItem<'static>] = format_description!("[hour]:[minute]:[second]");
const FMT_HMS_SUBSEC: &[BorrowedFormatItem<'static>] =
    format_description!("[hour]:[minute]:[second].[subsecond]");
const FMT_BACKUP_STAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year][month][day]_[hour][minute][second]");
const FMT_PARSE_HM_FLEX: &[BorrowedFormatItem<'static>] =
    format_description!("[hour padding:none]:[minute]");

/// Build a calendar [`Date`] from `(year, month 1..=12, day 1..=31)`.
pub fn ymd(year: i32, month: u32, day: u32) -> Option<Date> {
    let m = u8::try_from(month)
        .ok()
        .and_then(|v| Month::try_from(v).ok())?;
    let d = u8::try_from(day).ok()?;
    Date::from_calendar_date(year, m, d).ok()
}

/// Build a wall-clock [`Time`] from `(hour, minute, second)`.
pub fn hms(hour: u32, minute: u32, second: u32) -> Option<Time> {
    let h = u8::try_from(hour).ok()?;
    let m = u8::try_from(minute).ok()?;
    let s = u8::try_from(second).ok()?;
    Time::from_hms(h, m, s).ok()
}

/// Build a wall-clock [`Time`] with nanoseconds.
pub fn hms_nano(hour: u32, minute: u32, second: u32, nano: u32) -> Option<Time> {
    let h = u8::try_from(hour).ok()?;
    let m = u8::try_from(minute).ok()?;
    let s = u8::try_from(second).ok()?;
    Time::from_hms_nano(h, m, s, nano).ok()
}

/// Build a UTC [`OffsetDateTime`] from `(year, month, day, hour, minute, second)`.
pub fn utc_ymd_hms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<OffsetDateTime> {
    let d = ymd(year, month, day)?;
    let t = hms(hour, minute, second)?;
    Some(d.with_time(t).assume_utc())
}

/// 1-based month number (`1..=12`) for ergonomics across arithmetic & SQL binds.
pub fn month_num(d: Date) -> u32 {
    u32::from(u8::from(d.month()))
}

pub fn format_ymd(d: Date) -> String {
    d.format(&FMT_YMD)
        .unwrap_or_else(|_| format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day()))
}

pub fn format_ymd_compact(d: Date) -> String {
    d.format(&FMT_YMD_COMPACT)
        .unwrap_or_else(|_| format!("{:04}{:02}{:02}", d.year(), u8::from(d.month()), d.day()))
}

pub fn format_hm(t: Time) -> String {
    t.format(&FMT_HM)
        .unwrap_or_else(|_| format!("{:02}:{:02}", t.hour(), t.minute()))
}

pub fn format_hms(t: Time) -> String {
    if t.nanosecond() == 0 {
        t.format(&FMT_HMS)
            .unwrap_or_else(|_| format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second()))
    } else {
        t.format(&FMT_HMS_SUBSEC)
            .unwrap_or_else(|_| format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second()))
    }
}

pub fn format_rfc3339(dt: OffsetDateTime) -> String {
    dt.to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_else(|_| {
            let utc = dt.to_offset(UtcOffset::UTC);
            format!("{}T{}Z", format_ymd(utc.date()), format_hms(utc.time()))
        })
}

pub fn format_backup_stamp(dt: OffsetDateTime) -> String {
    dt.to_offset(UtcOffset::UTC)
        .format(&FMT_BACKUP_STAMP)
        .unwrap_or_else(|_| {
            let utc = dt.to_offset(UtcOffset::UTC);
            let d = utc.date();
            let t = utc.time();
            format!(
                "{:04}{:02}{:02}_{:02}{:02}{:02}",
                d.year(),
                u8::from(d.month()),
                d.day(),
                t.hour(),
                t.minute(),
                t.second()
            )
        })
}

pub fn parse_ymd(s: &str) -> Option<Date> {
    Date::parse(s.trim(), &FMT_YMD).ok()
}

pub fn parse_ymd_compact(s: &str) -> Option<Date> {
    Date::parse(s.trim(), &FMT_YMD_COMPACT).ok()
}

/// Parses `HH:MM` or `H:MM`.
pub fn parse_hm(s: &str) -> Option<Time> {
    let trimmed = s.trim();
    Time::parse(trimmed, &FMT_HM)
        .or_else(|_| Time::parse(trimmed, &FMT_PARSE_HM_FLEX))
        .ok()
}

/// Parses `HH:MM`, `H:MM`, `HH:MM:SS`, or `HH:MM:SS.f...`.
pub fn parse_hm_or_hms(s: &str) -> Option<Time> {
    let trimmed = s.trim();
    Time::parse(trimmed, &FMT_HMS_SUBSEC)
        .or_else(|_| Time::parse(trimmed, &FMT_HMS))
        .or_else(|_| Time::parse(trimmed, &FMT_HM))
        .or_else(|_| Time::parse(trimmed, &FMT_PARSE_HM_FLEX))
        .ok()
}

pub fn parse_rfc3339(s: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(s.trim(), &Rfc3339)
        .ok()
        .map(|dt| dt.to_offset(UtcOffset::UTC))
}

/// Milliseconds since Unix epoch (replacement for `chrono::DateTime::timestamp_millis`).
pub fn timestamp_millis(dt: OffsetDateTime) -> i64 {
    i64::try_from(dt.unix_timestamp_nanos() / 1_000_000).unwrap_or(0)
}

/// Serde adapter preserving RFC 3339 UTC wire format for [`OffsetDateTime`].
pub mod serde_rfc3339 {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
    use time::OffsetDateTime;

    pub fn serialize<S>(dt: &OffsetDateTime, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        super::format_rfc3339(*dt).serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<OffsetDateTime, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        super::parse_rfc3339(&raw)
            .ok_or_else(|| de::Error::custom(format!("invalid RFC 3339 timestamp: {raw}")))
    }

    pub mod option {
        use super::*;

        pub fn serialize<S>(dt: &Option<OffsetDateTime>, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: Serializer,
        {
            match dt {
                Some(v) => serializer.serialize_some(&crate::core::datetime::format_rfc3339(*v)),
                None => serializer.serialize_none(),
            }
        }

        pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<OffsetDateTime>, D::Error>
        where
            D: Deserializer<'de>,
        {
            let raw = Option::<String>::deserialize(deserializer)?;
            match raw {
                Some(s) => crate::core::datetime::parse_rfc3339(&s)
                    .map(Some)
                    .ok_or_else(|| de::Error::custom(format!("invalid RFC 3339 timestamp: {s}"))),
                None => Ok(None),
            }
        }
    }
}

/// Serde adapter preserving `HH:MM[:SS]` wire format for [`Time`].
pub mod serde_time {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
    use time::Time;

    pub fn serialize<S>(t: &Time, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        super::format_hms(*t).serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Time, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        super::parse_hm_or_hms(&raw)
            .ok_or_else(|| de::Error::custom(format!("invalid wall-clock time: {raw}")))
    }

    pub mod option {
        use super::*;

        pub fn serialize<S>(t: &Option<Time>, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: Serializer,
        {
            match t {
                Some(v) => serializer.serialize_some(&crate::core::datetime::format_hms(*v)),
                None => serializer.serialize_none(),
            }
        }

        pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Time>, D::Error>
        where
            D: Deserializer<'de>,
        {
            let raw = Option::<String>::deserialize(deserializer)?;
            match raw {
                Some(s) => crate::core::datetime::parse_hm_or_hms(&s)
                    .map(Some)
                    .ok_or_else(|| de::Error::custom(format!("invalid wall-clock time: {s}"))),
                None => Ok(None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::path::Path;

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct WireSample {
        date: Date,
        #[serde(with = "serde_time")]
        time: Time,
        #[serde(default, with = "serde_time::option")]
        opt_time: Option<Time>,
        #[serde(with = "serde_rfc3339")]
        ts: OffsetDateTime,
        #[serde(default, with = "serde_rfc3339::option")]
        opt_ts: Option<OffsetDateTime>,
    }

    #[test]
    fn wire_formats_match_legacy_chrono_json() {
        let sample = WireSample {
            date: ymd(2026, 12, 5).expect("date"),
            time: hms(9, 0, 0).expect("time"),
            opt_time: None,
            ts: utc_ymd_hms(2026, 12, 5, 6, 30, 0).expect("ts"),
            opt_ts: Some(utc_ymd_hms(2026, 12, 5, 8, 15, 30).expect("opt_ts")),
        };
        let encoded = serde_json::to_string(&sample).expect("serialize");
        assert!(encoded.contains(r#""date":"2026-12-05""#), "{encoded}");
        assert!(encoded.contains(r#""time":"09:00:00""#), "{encoded}");
        assert!(
            encoded.contains(r#""ts":"2026-12-05T06:30:00Z""#),
            "{encoded}"
        );

        // Accept HH:MM without seconds, +08:00 offsets normalized to UTC, and missing optional fields.
        let decoded: WireSample = serde_json::from_str(
            r#"{"date":"2026-12-05","time":"09:00","ts":"2026-12-05T14:30:00+08:00"}"#,
        )
        .expect("deserialize");
        assert_eq!(decoded.time, hms(9, 0, 0).expect("time"));
        assert_eq!(decoded.ts, utc_ymd_hms(2026, 12, 5, 6, 30, 0).expect("ts"));
        assert_eq!(decoded.opt_time, None);
        assert_eq!(decoded.opt_ts, None);
    }

    #[test]
    fn all_serde_datetime_fields_have_wire_guards() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut violations = Vec::new();
        for dir in ["models", "handlers", "services"] {
            scan_dir(&root.join(dir), &mut violations);
        }
        assert!(
            violations.is_empty(),
            "Serde structs with OffsetDateTime or Time must specify serde_rfc3339 / serde_time:\n{}",
            violations.join("\n")
        );
    }

    fn scan_dir(dir: &Path, violations: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_dir(&path, violations);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                check_file(&path, violations);
            }
        }
    }

    fn check_file(path: &Path, violations: &mut Vec<String>) {
        let content = fs::read_to_string(path).unwrap_or_default();
        let lines: Vec<&str> = content.lines().collect();
        let mut i = 0usize;
        while i < lines.len() {
            let trimmed = lines[i].trim();
            if trimmed.starts_with("#[derive(") {
                let mut derive_block = String::from(trimmed);
                let mut j = i;
                while !derive_block.contains(")]") && j + 1 < lines.len() {
                    j += 1;
                    derive_block.push(' ');
                    derive_block.push_str(lines[j].trim());
                }
                let is_serde =
                    derive_block.contains("Serialize") || derive_block.contains("Deserialize");
                if is_serde {
                    // Advance past attributes to `struct` header
                    let mut k = j + 1;
                    while k < lines.len() {
                        let t = lines[k].trim();
                        if t.starts_with('#') || t.starts_with("///") || t.is_empty() {
                            k += 1;
                            continue;
                        }
                        if t.contains("struct ") && t.contains('{') {
                            check_struct_body(path, &lines, k + 1, violations);
                        }
                        break;
                    }
                }
            }
            i += 1;
        }
    }

    fn check_struct_body(path: &Path, lines: &[&str], start: usize, violations: &mut Vec<String>) {
        let mut idx = start;
        let mut attrs = Vec::new();
        while idx < lines.len() {
            let t = lines[idx].trim();
            if t == "}" || t.starts_with("}") {
                break;
            }
            if t.starts_with('#') {
                attrs.push(t.to_string());
                // Collect multi-line attribute
                let mut open = t.matches('[').count() as isize - t.matches(']').count() as isize;
                while open > 0 && idx + 1 < lines.len() {
                    idx += 1;
                    let next = lines[idx].trim();
                    attrs.push(next.to_string());
                    open += next.matches('[').count() as isize - next.matches(']').count() as isize;
                }
                idx += 1;
                continue;
            }
            if t.starts_with("//") || t.is_empty() {
                idx += 1;
                continue;
            }
            if let Some((_name, ty)) = t.split_once(':') {
                let joined_attrs = attrs.join(" ");
                let ty_clean = ty.trim().trim_end_matches(',').trim();
                let skipped = joined_attrs.contains("serde(skip");
                if !skipped {
                    let is_odt = matches!(
                        ty_clean,
                        "OffsetDateTime"
                            | "time::OffsetDateTime"
                            | "Option<OffsetDateTime>"
                            | "Option<time::OffsetDateTime>"
                    );
                    if is_odt && !joined_attrs.contains("serde_rfc3339") {
                        violations.push(format!(
                            "{}:{}: missing serde_rfc3339 on `{t}`",
                            path.display(),
                            idx + 1
                        ));
                    }
                    let is_time = matches!(
                        ty_clean,
                        "Time" | "time::Time" | "Option<Time>" | "Option<time::Time>"
                    );
                    if is_time && !joined_attrs.contains("serde_time") {
                        violations.push(format!(
                            "{}:{}: missing serde_time on `{t}`",
                            path.display(),
                            idx + 1
                        ));
                    }
                }
                attrs.clear();
            }
            idx += 1;
        }
    }
}
