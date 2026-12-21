//! The one bridge between an instant and a wall-clock time (ADR-0096 D6). An
//! instant has no zone; a zone enters only here, where a text is read or a
//! time is shown.

use jiff::civil::{DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ZonedDateTime};

/// The zone of the machine, for a text that names none and for a local text.
#[expect(
    clippy::disallowed_methods,
    reason = "this function is the one reader of the zone of the machine"
)]
pub fn machine_zone() -> TimeZone {
    TimeZone::system()
}

/// Now, in the zone of the machine: only to write a local text.
pub fn local_now() -> ZonedDateTime {
    Timestamp::now().to_zoned_datetime(machine_zone())
}

/// The instant of a wall-clock time in `zone`. A time that occurs twice is the
/// later one, and a skipped time is moved past the gap, so a wait for a reset
/// never ends before it.
#[expect(
    clippy::disallowed_methods,
    reason = "this function is the one place that places a wall-clock time in a zone"
)]
pub fn instant_in(zone: &TimeZone, wall: DateTime) -> Option<Timestamp> {
    zone.to_ambiguous_timestamp(wall).later().ok()
}

/// The first instant after `now` when a clock in `zone` shows `time`, on
/// `weekday` when one is given.
pub fn next_time(
    now: Timestamp,
    zone: &TimeZone,
    weekday: Option<Weekday>,
    time: Time,
) -> Option<Timestamp> {
    let today = now.to_zoned_datetime(zone.clone()).date();
    let (wait, period) = match weekday {
        None => (0, 1),
        Some(day) => (days_until(today.weekday(), day), 7),
    };
    let on = |days: i64| {
        let date = today.checked_add(Span::new().days(days)).ok()?;
        instant_in(zone, date.to_datetime(time))
    };
    on(wait)
        .filter(|at| *at > now)
        .or_else(|| on(wait + period))
}

fn days_until(from: Weekday, to: Weekday) -> i64 {
    let day = |w: Weekday| i64::from(w.to_monday_zero_offset());
    (day(to) - day(from)).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn zone(name: &str) -> TimeZone {
        TimeZone::get(name).expect("a known zone")
    }

    #[test]
    fn a_time_of_day_is_the_next_one_in_its_zone() {
        // 20:00 on Sunday 2026-12-20 in Bahia, already Monday in Tokyo.
        let now = at("2026-12-20T23:00:00Z");
        let next =
            |name, day, hour| next_time(now, &zone(name), day, Time::constant(hour, 0, 0, 0));
        for (name, day, hour, want) in [
            ("America/Bahia", None, 21, "2026-12-21T00:00:00Z"),
            ("America/Bahia", None, 20, "2026-12-21T23:00:00Z"),
            ("America/Bahia", None, 12, "2026-12-21T15:00:00Z"),
            ("Asia/Tokyo", None, 12, "2026-12-21T03:00:00Z"),
            (
                "America/Bahia",
                Some(Weekday::Sunday),
                21,
                "2026-12-21T00:00:00Z",
            ),
            (
                "America/Bahia",
                Some(Weekday::Sunday),
                12,
                "2026-12-27T15:00:00Z",
            ),
            (
                "America/Bahia",
                Some(Weekday::Tuesday),
                12,
                "2026-12-22T15:00:00Z",
            ),
        ] {
            assert_eq!(
                next(name, day, hour),
                Some(at(want)),
                "{name} {day:?} {hour}h"
            );
        }
    }

    /// New York 2026: 02:30 does not exist on March 8, and 01:30 occurs twice
    /// on November 1.
    #[test]
    fn a_clock_change_never_gives_an_instant_before_the_time() {
        let new_york = zone("America/New_York");
        let wall = |text: &str| instant_in(&new_york, text.parse().unwrap());
        assert_eq!(
            wall("2026-03-08T02:30:00"),
            Some(at("2026-03-08T07:30:00Z"))
        );
        assert_eq!(
            wall("2026-11-01T01:30:00"),
            Some(at("2026-11-01T06:30:00Z"))
        );
        // Between the two 01:30, the next one is still today.
        let between = at("2026-11-01T05:45:00Z");
        let next = next_time(between, &new_york, None, Time::constant(1, 30, 0, 0));
        assert_eq!(next, Some(at("2026-11-01T06:30:00Z")));
    }
}
