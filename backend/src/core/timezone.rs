//! IANA timezone handling: the single definition of the platform fallback plus
//! the two guards around a stored zone.
//!
//! Every attendance and payroll date bucket ends in `AT TIME ZONE $n` fed from
//! `company_work_schedules.timezone` (or `companies.timezone`) — free-text
//! columns a tenant admin writes. Postgres answers an unknown zone with
//! `invalid_parameter_value`, so the two paths need opposite treatment:
//!
//! * the **write** path rejects it up front, as a 400 naming the bad value;
//! * the **read** path degrades to the default, because a row corrupted before
//!   the guard existed must not 500 every check-in for that tenant forever.
//!
//! Parsing here rather than in SQL also keeps the failure domain per tenant:
//! a loop over every company can skip the one bad zone instead of having the
//! whole query aborted by it.

use crate::core::error::{AppError, AppResult};

pub type Tz = jiff::tz::TimeZone;

/// Platform fallback zone. The product is Malaysian; a company that never
/// configured a work schedule is on MYT.
pub const DEFAULT_TIMEZONE: &str = "Asia/Kuala_Lumpur";

/// Canonical platform fallback as a parsed [`Tz`].
pub fn default_zone() -> Tz {
    parse(DEFAULT_TIMEZONE).unwrap_or(jiff::tz::TimeZone::UTC)
}

/// Parse a stored or incoming zone into its canonical IANA [`Tz`].
///
/// Requires an exact canonical IANA name match (`zone.iana_name() == Some(tz)`)
/// so typos, case variants, fixed offsets like `"+08:00"`, and non-IANA strings
/// are rejected consistently.
pub fn parse(tz: &str) -> Option<Tz> {
    let zone = jiff::tz::TimeZone::get(tz).ok()?;
    (zone.iana_name() == Some(tz)).then_some(zone)
}

/// Resolve a UTC instant into its local `(NaiveDate, NaiveTime)` in `zone`.
pub fn local_naive_date_time(
    dt: chrono::DateTime<chrono::Utc>,
    zone: &Tz,
) -> (chrono::NaiveDate, chrono::NaiveTime) {
    let nanos = i32::try_from(dt.timestamp_subsec_nanos().min(999_999_999)).unwrap_or(0);
    if let Ok(ts) = jiff::Timestamp::new(dt.timestamp(), nanos) {
        let local_dt = zone.to_datetime(ts);
        let d = local_dt.date();
        let t = local_dt.time();
        if let (Some(nd), Some(nt)) = (
            chrono::NaiveDate::from_ymd_opt(
                i32::from(d.year()),
                u32::try_from(d.month()).unwrap_or(1),
                u32::try_from(d.day()).unwrap_or(1),
            ),
            chrono::NaiveTime::from_hms_nano_opt(
                u32::try_from(t.hour()).unwrap_or(0),
                u32::try_from(t.minute()).unwrap_or(0),
                u32::try_from(t.second()).unwrap_or(0),
                u32::try_from(t.subsec_nanosecond()).unwrap_or(0),
            ),
        ) {
            return (nd, nt);
        }
    }
    (dt.date_naive(), dt.time())
}

/// Resolve a UTC instant into its local calendar date in `zone`.
pub fn local_date(dt: chrono::DateTime<chrono::Utc>, zone: &Tz) -> chrono::NaiveDate {
    local_naive_date_time(dt, zone).0
}

/// Format a UTC instant in `zone` as `(YYYY-MM-DD, HH:MM:SS)`.
pub fn local_date_and_time(dt: chrono::DateTime<chrono::Utc>, zone: &Tz) -> (String, String) {
    let (d, t) = local_naive_date_time(dt, zone);
    (
        d.format("%Y-%m-%d").to_string(),
        t.format("%H:%M:%S").to_string(),
    )
}

/// Write path: reject an unknown zone before it reaches the column.
pub fn validate(tz: &str) -> AppResult<&str> {
    if parse(tz).is_some() {
        Ok(tz)
    } else {
        Err(AppError::BadRequest(format!(
            "'{tz}' is not a recognised IANA timezone (for example {DEFAULT_TIMEZONE})"
        )))
    }
}

/// Read path: a stored value that no longer parses degrades to the default,
/// with a warning naming it. `None` (no schedule row at all) is the ordinary
/// case, not an anomaly, and is not logged.
pub fn sanitize(stored: Option<String>) -> String {
    match stored {
        Some(tz) if parse(&tz).is_some() => tz,
        Some(bad) => {
            tracing::warn!(
                timezone = %bad,
                "unrecognised company timezone stored; falling back to {DEFAULT_TIMEZONE}"
            );
            DEFAULT_TIMEZONE.to_string()
        }
        None => DEFAULT_TIMEZONE.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_real_iana_zones() {
        for tz in [DEFAULT_TIMEZONE, "Asia/Jakarta", "Pacific/Honolulu", "UTC"] {
            assert!(parse(tz).is_some(), "should parse: {tz}");
        }
    }

    #[test]
    fn parse_rejects_typos_offsets_and_injection() {
        // "Asia/Kuala_Lumpr" is the realistic case: a hand-typed settings value
        // that Postgres would reject at `AT TIME ZONE`, mid-transaction.
        for tz in [
            "Asia/Kuala_Lumpr",
            "",
            "UTC+8",
            "+08:00",
            "'; DROP TABLE companies; --",
        ] {
            assert!(parse(tz).is_none(), "should not parse: {tz}");
        }
    }

    #[test]
    fn validate_is_a_bad_request_naming_the_offending_value() {
        assert!(validate("Asia/Jakarta").is_ok());

        let err = validate("Asia/Kuala_Lumpr").expect_err("a typo must be rejected");
        match err {
            AppError::BadRequest(msg) => assert!(
                msg.contains("Asia/Kuala_Lumpr"),
                "the message must name the value the admin typed: {msg}"
            ),
            other => panic!("expected BadRequest, got: {other:?}"),
        }
    }

    #[test]
    fn sanitize_passes_through_valid_zones_and_degrades_the_rest() {
        assert_eq!(sanitize(Some("Asia/Jakarta".into())), "Asia/Jakarta");
        assert_eq!(sanitize(Some("Asia/Kuala_Lumpr".into())), DEFAULT_TIMEZONE);
        assert_eq!(sanitize(None), DEFAULT_TIMEZONE);
    }

    #[test]
    fn local_date_and_time_resolves_dst_and_zone_boundaries() {
        let jakarta = parse("Asia/Jakarta").expect("valid zone");
        let kl = default_zone();
        let ts: chrono::DateTime<chrono::Utc> =
            "2026-07-31T16:30:00Z".parse().expect("valid instant");
        assert_eq!(
            local_date_and_time(ts, &jakarta),
            ("2026-07-31".into(), "23:30:00".into())
        );
        assert_eq!(
            local_date_and_time(ts, &kl),
            ("2026-08-01".into(), "00:30:00".into())
        );

        let london = parse("Europe/London").expect("valid zone");
        let gmt: chrono::DateTime<chrono::Utc> =
            "2026-03-29T00:30:00Z".parse().expect("valid instant");
        let bst: chrono::DateTime<chrono::Utc> =
            "2026-03-29T01:30:00Z".parse().expect("valid instant");
        assert_eq!(
            local_date_and_time(gmt, &london),
            ("2026-03-29".into(), "00:30:00".into())
        );
        assert_eq!(
            local_date_and_time(bst, &london),
            ("2026-03-29".into(), "02:30:00".into())
        );

        let la = parse("America/Los_Angeles").expect("valid zone");
        let la_ts: chrono::DateTime<chrono::Utc> =
            "2026-07-15T15:15:00Z".parse().expect("valid instant");
        assert_eq!(
            local_date(la_ts, &la),
            chrono::NaiveDate::from_ymd_opt(2026, 7, 15).expect("valid date")
        );
    }
}
