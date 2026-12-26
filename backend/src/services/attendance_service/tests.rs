use super::auto_absent::{AUTO_ABSENT_MAX_BACKFILL_DAYS, auto_absent_due_range};
use super::photo::strip_image_metadata;
use super::records::{
    MAX_CORRECTION_SPAN_HOURS, actor_can_override_own_attendance, render_local, render_zone,
    validate_correction_span, write_attendance_csv_rows,
};
use crate::core::error::AppError;
use crate::core::timezone::{self, DEFAULT_TIMEZONE};
use crate::models::attendance::AttendanceRecordWithEmployee;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

fn date(y: i32, m: u32, d: u32) -> Date {
    crate::core::datetime::ymd(y, m, d).expect("valid date")
}
fn time(h: u32, m: u32) -> Time {
    crate::core::datetime::hms(h, m, 0).expect("valid time")
}
fn instant(s: &str) -> OffsetDateTime {
    crate::core::datetime::parse_rfc3339(s).expect("valid RFC 3339 instant")
}

#[test]
fn today_is_not_due_before_the_daily_cutoff() {
    // 09:00: employees may still be arriving — marking now would flag them all.
    let due = auto_absent_due_range(date(2026, 6, 10), time(9, 0), Some(date(2026, 6, 9)));
    assert_eq!(due, None, "nothing is owed yet at 09:00");
}

#[test]
fn today_becomes_due_at_the_cutoff() {
    let due = auto_absent_due_range(date(2026, 6, 10), time(12, 30), Some(date(2026, 6, 9)));
    assert_eq!(due, Some((date(2026, 6, 10), date(2026, 6, 10))));
}

#[test]
fn a_missed_window_is_backfilled_rather_than_skipped_forever() {
    // Last completed run was the 5th; it is now the 10th, past cutoff.
    let due = auto_absent_due_range(date(2026, 6, 10), time(13, 0), Some(date(2026, 6, 5)));
    assert_eq!(
        due,
        Some((date(2026, 6, 6), date(2026, 6, 10))),
        "every date the job owes must be replayed"
    );
}

#[test]
fn backfill_is_capped_so_a_long_outage_cannot_run_away() {
    let due = auto_absent_due_range(date(2026, 6, 10), time(13, 0), Some(date(2020, 1, 1)));
    let (start, end) = due.expect("a range is due");
    assert_eq!(end, date(2026, 6, 10));
    assert_eq!(
        (end - start).whole_days(),
        AUTO_ABSENT_MAX_BACKFILL_DAYS,
        "the window must stay bounded by the backfill cap"
    );
}

#[test]
fn first_run_only_considers_the_current_due_day() {
    // No bookmark: there is no history to reconstruct, so do not invent one.
    let due = auto_absent_due_range(date(2026, 6, 10), time(13, 0), None);
    assert_eq!(due, Some((date(2026, 6, 10), date(2026, 6, 10))));
}

#[test]
fn nothing_is_due_when_the_bookmark_is_already_current_or_ahead() {
    assert_eq!(
        auto_absent_due_range(date(2026, 6, 10), time(13, 0), Some(date(2026, 6, 10))),
        None,
        "today already done"
    );
    // A clock skew or hand-edited bookmark must be a no-op, not a panic or
    // a backwards loop.
    assert_eq!(
        auto_absent_due_range(date(2026, 6, 10), time(13, 0), Some(date(2026, 7, 1))),
        None,
        "a future bookmark owes nothing"
    );
}

#[test]
fn before_cutoff_yesterday_is_still_owed() {
    let due = auto_absent_due_range(date(2026, 6, 10), time(8, 0), Some(date(2026, 6, 8)));
    assert_eq!(
        due,
        Some((date(2026, 6, 9), date(2026, 6, 9))),
        "yesterday is due even though today is not yet"
    );
}

fn dummy_export_row(
    full_name: &str,
    department: Option<&str>,
    notes: Option<&str>,
) -> AttendanceRecordWithEmployee {
    AttendanceRecordWithEmployee {
        id: Uuid::nil(),
        company_id: Uuid::nil(),
        employee_id: Uuid::nil(),
        employee_number: "E001".to_string(),
        full_name: full_name.to_string(),
        department: department.map(str::to_string),
        check_in_at: instant("2026-06-10T01:00:00Z"),
        check_out_at: None,
        method: "qr_code".to_string(),
        status: "present".to_string(),
        latitude: None,
        longitude: None,
        checkout_latitude: None,
        checkout_longitude: None,
        notes: notes.map(str::to_string),
        hours_worked: None,
        overtime_hours: None,
        is_outside_geofence: Some(false),
        is_offsite_network: Some(false),
        check_in_device_id: None,
        check_out_device_id: None,
        check_in_device_label: None,
        check_out_device_label: None,
        check_in_passkey_id: None,
        check_in_user_agent: None,
        check_out_user_agent: None,
        is_untrusted_device: None,
        anomaly_flags: Vec::new(),
        check_in_photo_url: None,
        check_out_photo_url: None,
        check_in_photo_purged_at: None,
        check_out_photo_purged_at: None,
        auto_closed_at: None,
        early_leave_minutes: None,
        created_at: instant("2026-06-10T01:00:00Z"),
    }
}

#[test]
fn csv_writer_quotes_delimiters_doubles_quotes_and_neutralizes_formulas() {
    let rows = vec![
        dummy_export_row("plain text", Some("Doe, Jane"), Some("said \"hello\"")),
        dummy_export_row(
            "line one\nline two",
            Some("=1+1"),
            Some("+cmd|' /C calc'!A0"),
        ),
        dummy_export_row("-2+3", Some("@SUM(1,2)"), Some("\t=1+1")),
        dummy_export_row("Normal", None, Some("\r=1+1")),
    ];
    let csv = write_attendance_csv_rows(&rows, timezone::default_zone()).expect("csv");
    let mut rdr = csv::Reader::from_reader(csv.as_bytes());
    let records: Vec<csv::StringRecord> = rdr.records().map(|r| r.expect("valid row")).collect();
    assert_eq!(records.len(), 4);
    assert_eq!(&records[0][2], "plain text");
    assert_eq!(&records[0][3], "Doe, Jane");
    assert_eq!(&records[0][13], "said \"hello\"");
    assert_eq!(&records[1][2], "line one\nline two");
    assert_eq!(&records[1][3], "'=1+1");
    assert_eq!(&records[1][13], "'+cmd|' /C calc'!A0");
    assert_eq!(&records[2][2], "'-2+3");
    assert_eq!(&records[2][3], "'@SUM(1,2)");
    assert_eq!(&records[2][13], "'\t=1+1");
    assert_eq!(&records[3][13], "'\r=1+1");
}

// ─── CSV rendering zone ───

#[test]
fn zone_default_matches_the_platform_fallback() {
    // `render_zone` returns the fallback `Tz` because the constant is a string;
    // if the two ever diverge, an unparseable stored zone would render on a
    // different calendar than every SQL bucket.
    let fallback = timezone::default_zone();
    assert_eq!(fallback.iana_name(), Some(DEFAULT_TIMEZONE));
    assert_eq!(
        render_zone("Asia/Jakarta").iana_name(),
        Some("Asia/Jakarta")
    );
    assert_eq!(render_zone("Asia/Kuala_Lumpr"), fallback, "a typo degrades");
}

#[test]
fn a_non_myt_tenant_renders_on_its_own_calendar() {
    // The reported case. Jakarta is UTC+7: this instant is 23:30 on the
    // 31st there, inside a `date_to=2026-07-31` export. Rendered at a fixed
    // UTC+8 it came out as 2026-08-01 00:30:00 — a row dated outside the
    // range the SQL had selected it for.
    let at = instant("2026-07-31T16:30:00Z");
    let (date, check_in, _) = render_local(at, None, &render_zone("Asia/Jakarta"));
    assert_eq!(date, "2026-07-31");
    assert_eq!(check_in, "23:30:00");
}

#[test]
fn the_default_myt_tenant_is_unchanged() {
    // Regression guard: the same instant is genuinely the 1st in Malaysia,
    // so the fix must not move the calendar for the default tenant.
    let at = instant("2026-07-31T16:30:00Z");
    let (date, check_in, _) = render_local(at, None, &render_zone(DEFAULT_TIMEZONE));
    assert_eq!(date, "2026-08-01");
    assert_eq!(check_in, "00:30:00");
}

#[test]
fn a_dst_transition_inside_the_range_is_resolved_per_instant() {
    // London moves to BST at 01:00 UTC on 2026-03-29. No single offset
    // resolved once per export can render both of these correctly, which is
    // why the renderer takes a `Tz` and not a `FixedOffset`.
    let zone = render_zone("Europe/London");
    let gmt = render_local(instant("2026-03-29T00:30:00Z"), None, &zone);
    let bst = render_local(instant("2026-03-29T01:30:00Z"), None, &zone);
    assert_eq!(gmt.0, "2026-03-29");
    assert_eq!(gmt.1, "00:30:00", "still GMT");
    assert_eq!(bst.0, "2026-03-29");
    assert_eq!(bst.1, "02:30:00", "the clocks have gone forward");
}

#[test]
fn a_western_tenant_lands_on_the_correct_local_date() {
    // Los Angeles is 15-16 h from UTC+8, so a fixed offset was wrong on
    // nearly every row: this 08:15 local check-in was printed as the next
    // calendar day.
    let zone = render_zone("America/Los_Angeles");
    let out = Some(instant("2026-07-16T01:00:00Z"));
    let (date, check_in, check_out) = render_local(instant("2026-07-15T15:15:00Z"), out, &zone);
    assert_eq!(date, "2026-07-15");
    assert_eq!(check_in, "08:15:00");
    assert_eq!(check_out, "18:00:00");
}

#[test]
fn an_open_session_renders_an_empty_check_out() {
    let at = instant("2026-07-15T02:00:00Z");
    let (_, _, check_out) = render_local(at, None, &render_zone(DEFAULT_TIMEZONE));
    assert_eq!(check_out, "");
}

// ─── Correction span ───

#[test]
fn a_correction_may_span_exactly_the_cap() {
    // The bound is inclusive: a full MAX_CORRECTION_SPAN_HOURS session is a
    // legitimate correction, not an error.
    let start = instant("2026-07-15T00:00:00Z");
    let end = instant("2026-07-16T00:00:00Z");
    assert_eq!(MAX_CORRECTION_SPAN_HOURS, 24);
    assert!(validate_correction_span(start, Some(end)).is_ok());
}

#[test]
fn a_correction_one_second_past_the_cap_is_rejected() {
    let start = instant("2026-07-15T00:00:00Z");
    let end = instant("2026-07-16T00:00:01Z");
    let err = validate_correction_span(start, Some(end))
        .expect_err("a session one second past the cap must be a 400");
    match err {
        AppError::BadRequest(msg) => assert!(
            msg.contains("clear the check-out"),
            "the message must name the remedy: {msg}"
        ),
        other => panic!("expected BadRequest, got: {other:?}"),
    }
}

#[test]
fn a_night_shift_is_well_inside_the_cap() {
    // 16 h overnight — the cap must not be set so tight that real work
    // becomes uncorrectable.
    let start = instant("2026-07-15T14:00:00Z");
    let end = instant("2026-07-16T06:00:00Z");
    assert!(validate_correction_span(start, Some(end)).is_ok());
}

#[test]
fn the_absent_placeholder_shape_passes() {
    // `normalize_absent_check_out` closes an absent row at its own check-in.
    let at = instant("2026-07-15T00:00:00Z");
    assert!(validate_correction_span(at, Some(at)).is_ok());
    assert!(validate_correction_span(at, None).is_ok(), "open session");
}

#[test]
fn strip_image_metadata_removes_jpeg_exif_and_com_segments() {
    // SOI + APP1 (EXIF GPS) + COM + DQT + SOS + data + EOI
    let mut jpeg = vec![0xFF, 0xD8];
    jpeg.extend_from_slice(&[0xFF, 0xE1, 0x00, 0x08, b'E', b'x', b'i', b'f', 0, 0]);
    jpeg.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x06, b'G', b'P', b'S', b'!']);
    jpeg.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x04, 0x01, 0x02]);
    jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x00, 0x00, 0xAA, 0xFF, 0xD9]);

    let cleaned = strip_image_metadata(&jpeg, "jpg").expect("strip jpeg");
    assert!(!cleaned.windows(4).any(|w| w == b"Exif"));
    assert!(!cleaned.windows(4).any(|w| w == b"GPS!"));
    assert!(cleaned.windows(4).any(|w| w == [0xFF, 0xDB, 0x00, 0x04]));
    assert!(cleaned.ends_with(&[0xFF, 0xD9]));
}

#[test]
fn strip_image_metadata_removes_png_text_and_exif_chunks() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    // IHDR (13 bytes)
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&[0u8; 13]);
    png.extend_from_slice(&[0u8; 4]);
    // tEXt ("secret")
    png.extend_from_slice(&6u32.to_be_bytes());
    png.extend_from_slice(b"tEXt");
    png.extend_from_slice(b"secret");
    png.extend_from_slice(&[0u8; 4]);
    // IDAT (1 byte)
    png.extend_from_slice(&1u32.to_be_bytes());
    png.extend_from_slice(b"IDAT");
    png.push(0x42);
    png.extend_from_slice(&[0u8; 4]);
    // IEND
    png.extend_from_slice(&0u32.to_be_bytes());
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&[0u8; 4]);

    let cleaned = strip_image_metadata(&png, "png").expect("strip png");
    assert!(!cleaned.windows(4).any(|w| w == b"tEXt"));
    assert!(cleaned.windows(4).any(|w| w == b"IHDR"));
    assert!(cleaned.windows(4).any(|w| w == b"IDAT"));
    assert!(cleaned.windows(4).any(|w| w == b"IEND"));
}

#[test]
fn manager_admin_and_super_admin_may_override_own_attendance() {
    assert!(actor_can_override_own_attendance(&["admin".into()]));
    assert!(actor_can_override_own_attendance(&["super_admin".into()]));
    assert!(actor_can_override_own_attendance(&["manager".into()]));
    assert!(actor_can_override_own_attendance(&[
        "hr_manager".into(),
        "admin".into()
    ]));
    for role in ["hr_manager", "payroll_admin", "finance", "exec", "employee"] {
        assert!(
            !actor_can_override_own_attendance(&[role.into()]),
            "{role} must not override own attendance"
        );
    }
}
