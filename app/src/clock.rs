//! The vault's clock (`development.md#command-line`): the system's, or a day
//! the command line or the sample sets, with this PC's time of day. What dates an entry,
//! and what the page and the assistant take for today, asks it; the
//! auto-syncs, the spend limits, the accounts and the log go by the
//! system's.

use av_utils::datetime::{Date, DateTime};

use crate::app::App;
use crate::sys;

const DAY_SECONDS: i64 = 86_400;

// ----------------------------------------------------------------------------
impl App {
    // ------------------------------------------------------------------------
    /// Now by the vault's clock, in UTC. A set day stays past midnight.
    pub fn now(&self) -> DateTime {
        let now = DateTime::now();
        match self.clock_day() {
            Some(day) => on_day(day, now, sys::utc_offset),
            None => now,
        }
    }

    // ------------------------------------------------------------------------
    /// Today by the vault's clock, as this PC's clock has it: a plain date.
    pub fn today(&self) -> DateTime {
        let now = self.now().as_unix();
        DateTime {
            time: None,
            ..DateTime::from_unix_millis((now + sys::utc_offset(now)) * 1000)
        }
    }

    // ------------------------------------------------------------------------
    /// The day the vault's clock is set to, by the command line, else the
    /// sample's own; `None`: it is the system's.
    pub fn clock_day(&self) -> Option<Date> {
        self.config.session_day().or_else(|| self.sample_day())
    }
}

// ----------------------------------------------------------------------------
/// `now`'s time of day on `day`, in UTC. `offset` is how far the local time is
/// ahead of UTC at a unix time (`sys::utc_offset`): asked for `day`, as summer
/// time may hold on one of the two alone.
fn on_day(day: Date, now: DateTime, offset: impl Fn(i64) -> i64) -> DateTime {
    let now = now.as_unix();
    let time = (now + offset(now)).rem_euclid(DAY_SECONDS);
    utc_of(
        DateTime::from_unix_millis((i64::from(day.days()) * DAY_SECONDS + time) * 1000),
        offset,
    )
}

// ----------------------------------------------------------------------------
/// The local date-time `local` in UTC.
pub fn utc_of(local: DateTime, offset: impl Fn(i64) -> i64) -> DateTime {
    let local = local.as_unix();
    let unix = local - offset(local - offset(local));
    DateTime::from_unix_millis(unix * 1000)
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    fn at(text: &str) -> DateTime {
        DateTime::from_iso8601(text).unwrap()
    }

    // ------------------------------------------------------------------------
    /// Chicago's in 2027: UTC-5 from March 14 to November 7, else UTC-6.
    fn chicago(unix: i64) -> i64 {
        let summer = at("2027-03-14T08:00:00Z")..at("2027-11-07T07:00:00Z");
        let now = DateTime::from_unix_millis(unix * 1000);
        if summer.contains(&now) {
            -5 * 3600
        } else {
            -6 * 3600
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_set_day_has_this_pcs_time_of_day() {
        let winter = at("2027-01-02").date;
        let summer = at("2027-07-04").date;
        let on = |day, now| on_day(day, at(now), chicago).as_iso8601();
        // 7:00 in Chicago, in winter and in summer.
        assert_eq!(on(winter, "2027-02-10T13:00:00Z"), "2027-01-02T13:00:00Z");
        assert_eq!(on(winter, "2027-06-10T12:00:00Z"), "2027-01-02T13:00:00Z");
        assert_eq!(on(summer, "2027-02-10T13:00:00Z"), "2027-07-04T12:00:00Z");
        assert_eq!(on(summer, "2027-06-10T12:00:00Z"), "2027-07-04T12:00:00Z");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_set_day_stays_past_midnight() {
        let day = at("2027-01-02").date;
        let on = |now| on_day(day, at(now), chicago).as_iso8601();
        // 23:59 on one day, 0:01 on the next.
        assert_eq!(on("2027-02-11T05:59:00Z"), "2027-01-03T05:59:00Z");
        assert_eq!(on("2027-02-11T06:01:00Z"), "2027-01-02T06:01:00Z");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_app_goes_by_the_set_day() {
        let mut h = Harness::new("clock-set-day");
        assert_eq!(h.app.clock_day(), None);
        let day = at("2024-02-29").date;
        h.app.config.set_session_day(Some(day));
        assert_eq!(h.app.today(), at("2024-02-29"));
        let now = h.app.now().as_unix();
        let local = (now + sys::utc_offset(now)).div_euclid(DAY_SECONDS);
        assert_eq!(local, i64::from(day.days()));
    }
}
