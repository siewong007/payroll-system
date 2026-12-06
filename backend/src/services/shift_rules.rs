//! Pure shift arithmetic: which shift an arrival belongs to and whether it is
//! late. No I/O, so overnight shifts, day offs and back-to-back shifts can be
//! pinned down by unit tests without a database or a fake clock.
//!
//! A shift is a start time, an end time and a grace period. `end <= start`
//! means the shift ends on the next calendar day (e.g. 22:00–07:00), and the
//! shift belongs to the date it *starts* on.

use time::{Date, Duration, PrimitiveDateTime, Time};

/// Arrivals up to this long before a shift starts count as on time for it.
pub const EARLY_WINDOW_MINUTES: i64 = 6 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShiftTiming {
    pub start: Time,
    pub end: Time,
    pub grace_minutes: i32,
}

impl ShiftTiming {
    pub fn new(start: Time, end: Time, grace_minutes: i32) -> Self {
        Self {
            start,
            end,
            grace_minutes,
        }
    }

    /// Length in minutes, crossing midnight when `end <= start`.
    pub fn length_minutes(&self) -> i64 {
        shift_length_minutes(self.start, self.end)
    }

    pub fn is_overnight(&self) -> bool {
        self.end <= self.start
    }
}

/// What one calendar day looks like for one employee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayPlan {
    /// A working shift starting that day.
    Work(ShiftTiming),
    /// Scheduled rest day.
    Off,
    /// Explicit flexible attendance without a shift target.
    Open,
    /// No schedule at all (no employee shift and no company default).
    Unscheduled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrivalStatus {
    Present,
    Late,
}

impl ArrivalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ArrivalStatus::Present => "present",
            ArrivalStatus::Late => "late",
        }
    }
}

/// Minutes from `start` to `end`, wrapping past midnight. Equal times are
/// treated as a full 24h shift (validation rejects them on write).
pub fn shift_length_minutes(start: Time, end: Time) -> i64 {
    let s = minutes_of(start);
    let e = minutes_of(end);
    let len = (e - s).rem_euclid(1440);
    if len == 0 { 1440 } else { len }
}

fn minutes_of(t: Time) -> i64 {
    i64::from(t.hour()) * 60 + i64::from(t.minute())
}

struct Instance {
    early_from: PrimitiveDateTime,
    late_after: PrimitiveDateTime,
    end: PrimitiveDateTime,
}

fn instance(date: Date, timing: &ShiftTiming) -> Instance {
    let start = date.with_time(timing.start);
    Instance {
        early_from: start - Duration::minutes(EARLY_WINDOW_MINUTES),
        late_after: start + Duration::minutes(timing.grace_minutes.max(0) as i64),
        end: start + Duration::minutes(timing.length_minutes()),
    }
}

/// Decide whether a check-in at local time `now` is on time or late.
///
/// `yesterday`, `today` and `tomorrow` are the plans for the calendar days
/// around `now`'s local date. Yesterday matters for overnight shifts (a
/// 22:00–07:00 worker checking in at 00:10 is late for *yesterday's* shift),
/// tomorrow for early arrivals before a shift that starts just after midnight.
///
/// 1. Inside any shift's on-time window (up to 6h before start, through
///    start + grace) → present. This wins over (2) so someone arriving early
///    for a back-to-back shift is not flagged late for the previous one.
/// 2. After start + grace but before the end of any shift → late.
/// 3. Outside every window: late if today is a working day (the long-standing
///    behaviour for e.g. a 09:00–18:00 worker arriving at 20:00), otherwise
///    present — turning up on a rest day is never "late".
pub fn arrival_status(
    now: PrimitiveDateTime,
    yesterday: DayPlan,
    today: DayPlan,
    tomorrow: DayPlan,
) -> ArrivalStatus {
    if today == DayPlan::Open {
        return ArrivalStatus::Present;
    }
    let date = now.date();
    let instances: Vec<Instance> = [
        (date - Duration::days(1), yesterday),
        (date, today),
        (date + Duration::days(1), tomorrow),
    ]
    .into_iter()
    .filter_map(|(d, plan)| match plan {
        DayPlan::Work(t) => Some(instance(d, &t)),
        _ => None,
    })
    .collect();

    if instances
        .iter()
        .any(|i| now >= i.early_from && now <= i.late_after)
    {
        return ArrivalStatus::Present;
    }
    if instances.iter().any(|i| now > i.late_after && now < i.end) {
        return ArrivalStatus::Late;
    }
    if matches!(today, DayPlan::Work(_)) {
        ArrivalStatus::Late
    } else {
        ArrivalStatus::Present
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn t(h: u32, m: u32) -> Time {
        crate::core::datetime::hms(h, m, 0).unwrap()
    }

    fn at(d: u32, h: u32, m: u32, s: u32) -> PrimitiveDateTime {
        crate::core::datetime::ymd(2026, 12, d)
            .unwrap()
            .with_time(crate::core::datetime::hms(h, m, s).unwrap())
    }

    fn work(sh: u32, sm: u32, eh: u32, em: u32, grace: i32) -> DayPlan {
        DayPlan::Work(ShiftTiming::new(t(sh, sm), t(eh, em), grace))
    }

    fn day() -> DayPlan {
        work(9, 0, 18, 0, 15)
    }

    fn night() -> DayPlan {
        work(22, 0, 7, 0, 15)
    }

    use ArrivalStatus::{Late, Present};
    use DayPlan::{Off, Unscheduled};

    #[test]
    fn open_attendance_is_present_even_during_the_previous_overnight_shift() {
        assert_eq!(
            arrival_status(at(2, 0, 10, 0), night(), DayPlan::Open, Unscheduled),
            ArrivalStatus::Present
        );
    }

    #[test]
    fn day_shift_on_time_grace_and_late() {
        assert_eq!(
            arrival_status(at(2, 8, 30, 0), day(), day(), day()),
            Present
        );
        assert_eq!(
            arrival_status(at(2, 9, 15, 0), day(), day(), day()),
            Present
        );
        assert_eq!(arrival_status(at(2, 9, 15, 1), day(), day(), day()), Late);
        assert_eq!(arrival_status(at(2, 10, 0, 0), day(), day(), day()), Late);
    }

    #[test]
    fn day_shift_evening_arrival_is_late_like_before() {
        // The Roweslee case: 22:28 against a 09:00–18:00 day.
        assert_eq!(arrival_status(at(1, 22, 28, 0), day(), day(), day()), Late);
    }

    #[test]
    fn night_shift_evening_arrival_is_on_time() {
        assert_eq!(
            arrival_status(at(1, 21, 50, 0), night(), night(), night()),
            Present
        );
        assert_eq!(
            arrival_status(at(1, 22, 15, 0), night(), night(), night()),
            Present
        );
        assert_eq!(
            arrival_status(at(1, 22, 28, 0), night(), night(), night()),
            Late
        );
    }

    #[test]
    fn night_shift_after_midnight_is_late_for_yesterdays_shift() {
        // Shift started yesterday 22:00; today is a rest day.
        assert_eq!(arrival_status(at(2, 0, 10, 0), night(), Off, Off), Late);
        assert_eq!(arrival_status(at(2, 6, 59, 0), night(), Off, Off), Late);
    }

    #[test]
    fn rest_day_after_the_night_shift_ended_is_never_late() {
        assert_eq!(arrival_status(at(2, 8, 0, 0), night(), Off, Off), Present);
        assert_eq!(arrival_status(at(2, 14, 0, 0), Off, Off, Off), Present);
    }

    #[test]
    fn early_window_reaches_into_the_previous_day() {
        // Shift starts 02:00 tomorrow; arriving 23:00 tonight is early, not late.
        let early_morning = work(2, 0, 10, 0, 10);
        assert_eq!(
            arrival_status(at(1, 23, 0, 0), Off, Off, early_morning),
            Present
        );
        // 6h window boundary.
        assert_eq!(
            arrival_status(at(1, 20, 0, 0), Off, Off, early_morning),
            Present
        );
        assert_eq!(
            arrival_status(at(1, 19, 59, 0), Off, Off, early_morning),
            Present
        );
        // ...and after midnight it is today's shift.
        assert_eq!(
            arrival_status(at(2, 2, 5, 0), Off, early_morning, Off),
            Present
        );
        assert_eq!(
            arrival_status(at(2, 2, 11, 0), Off, early_morning, Off),
            Late
        );
    }

    #[test]
    fn six_hour_early_window_for_a_day_shift() {
        assert_eq!(arrival_status(at(2, 3, 0, 0), day(), day(), day()), Present);
        assert_eq!(arrival_status(at(2, 2, 59, 0), day(), day(), day()), Late);
    }

    #[test]
    fn early_arrival_for_next_shift_beats_late_for_previous() {
        // Night shift yesterday ending 07:00, morning shift today 07:00–15:00.
        let morning = work(7, 0, 15, 0, 10);
        assert_eq!(
            arrival_status(at(2, 6, 0, 0), night(), morning, Off),
            Present
        );
    }

    #[test]
    fn switching_from_day_to_night_shift() {
        // Day yesterday, night from today: 21:45 today is on time.
        assert_eq!(
            arrival_status(at(2, 21, 45, 0), day(), night(), night()),
            Present
        );
        // Night yesterday, day today: 09:05 is on time for the day shift.
        assert_eq!(
            arrival_status(at(2, 9, 5, 0), night(), day(), day()),
            Present
        );
    }

    #[test]
    fn nothing_scheduled_is_always_present() {
        assert_eq!(
            arrival_status(at(2, 23, 0, 0), Unscheduled, Unscheduled, Unscheduled),
            Present
        );
    }

    #[test]
    fn zero_grace_is_strict() {
        let p = work(8, 0, 17, 0, 0);
        assert_eq!(arrival_status(at(2, 8, 0, 0), p, p, p), Present);
        assert_eq!(arrival_status(at(2, 8, 0, 1), p, p, p), Late);
    }

    #[test]
    fn lengths_wrap_midnight() {
        assert_eq!(shift_length_minutes(t(22, 0), t(7, 0)), 540);
        assert_eq!(shift_length_minutes(t(9, 0), t(18, 0)), 540);
        assert!(ShiftTiming::new(t(22, 0), t(7, 0), 0).is_overnight());
        assert!(!ShiftTiming::new(t(9, 0), t(18, 0), 0).is_overnight());
    }

    /// The pre-shift-scheduling rule, kept verbatim as an oracle: one timing
    /// applied to every day.
    fn legacy_is_late(now: Time, start: Time, end: Time, grace: i32) -> bool {
        let start_mins = minutes_of(start);
        let end_mins = minutes_of(end);
        let now_mins = minutes_of(now);
        let shift_len = (end_mins - start_mins).rem_euclid(1440);
        let delta = (now_mins - start_mins).rem_euclid(1440);
        if delta > shift_len && delta >= 1080 {
            return false;
        }
        if delta > grace as i64 {
            return true;
        }
        delta == grace as i64 && now.second() > start.second()
    }

    proptest! {
        /// Staff without their own shifts get the company default every day;
        /// for them the new rule must agree with the old one (shifts under 18h).
        #[test]
        fn uniform_schedule_matches_legacy_rule(
            start in 0u32..1440,
            len in 1i64..1080,
            grace in 0i32..=120,
            now_min in 0u32..1440,
            now_sec in 0u32..60,
        ) {
            prop_assume!((grace as i64) < len);
            let start_t = t(start / 60, start % 60);
            let end_m = (start as i64 + len).rem_euclid(1440) as u32;
            let end_t = t(end_m / 60, end_m % 60);
            let now_t = crate::core::datetime::hms(now_min / 60, now_min % 60, now_sec).unwrap();
            let plan = DayPlan::Work(ShiftTiming::new(start_t, end_t, grace));
            let now = crate::core::datetime::ymd(2026, 12, 2).unwrap().with_time(now_t);
            let got = arrival_status(now, plan, plan, plan) == Late;
            prop_assert_eq!(got, legacy_is_late(now_t, start_t, end_t, grace));
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_shift_length_complementary_and_positive() {
        let sh: u8 = kani::any();
        let sm: u8 = kani::any();
        let eh: u8 = kani::any();
        let em: u8 = kani::any();
        kani::assume(sh < 24 && sm < 60 && eh < 24 && em < 60);
        let s = Time::from_hms(sh, sm, 0).unwrap();
        let e = Time::from_hms(eh, em, 0).unwrap();
        let d1 = shift_length_minutes(s, e);
        let d2 = shift_length_minutes(e, s);
        assert!(d1 >= 1 && d1 <= 1440);
        if sh != eh || sm != em {
            assert!(d1 + d2 == 1440);
        } else {
            assert!(d1 == 1440);
        }
    }
}
