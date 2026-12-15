//! Calendar dates, times and time zones.
//!
//! A due date is stored the way it was entered: a calendar date, optionally a
//! time, optionally the zone that time is pinned to ("23:59 anywhere on
//! Earth"). Everything shown to the user is converted to where they are now.

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// When a task is due, as entered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Due {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM`, 24-hour.
    pub time: Option<String>,
    /// IANA zone name the time is pinned to. Without one, the time means
    /// that time wherever the user happens to be.
    pub zone: Option<String>,
}

/// A due date converted to the user's current time zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LocalDue {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM`, 24-hour.
    pub time: Option<String>,
}

/// The current moment and the user's time zone. Passed in rather than read
/// from the system so that everything depending on "today" can be tested.
#[derive(Debug, Clone)]
pub struct Now(ZonedDateTime);

impl Now {
    pub fn system() -> Self {
        Self(ZonedDateTime::now())
    }

    pub fn at(moment: ZonedDateTime) -> Self {
        Self(moment)
    }

    pub fn today(&self) -> Date {
        self.0.date()
    }

    pub(crate) fn civil(&self) -> DateTime {
        self.0.datetime()
    }

    pub(crate) fn zone(&self) -> &TimeZone {
        self.0.time_zone()
    }

    pub(crate) fn millis(&self) -> i64 {
        self.0.timestamp().as_millisecond()
    }
}

impl Due {
    /// Checks the parts are well formed and fit together.
    pub(crate) fn validate(&self) -> Result<()> {
        self.resolve(&TimeZone::UTC).map(|_| ())
    }

    /// The date and time this is due for someone in `viewer`'s zone.
    pub(crate) fn resolve(&self, viewer: &TimeZone) -> Result<(Date, Option<Time>)> {
        let date = parse_date(&self.date)?;
        match (&self.time, &self.zone) {
            (None, None) => Ok((date, None)),
            (None, Some(_)) => Err(Error::Invalid(
                "a time zone can only be set together with a time".into(),
            )),
            (Some(time), None) => Ok((date, Some(parse_time(time)?))),
            (Some(time), Some(zone)) => {
                let pinned = date
                    .to_datetime(parse_time(time)?)
                    .to_zoned_datetime(parse_zone(zone)?)
                    .map_err(|e| Error::Invalid(format!("that date and time don't exist: {e}")))?;
                let local = pinned.with_time_zone(viewer.clone());
                Ok((local.date(), Some(local.time())))
            }
        }
    }
}

pub(crate) fn parse_date(text: &str) -> Result<Date> {
    let invalid = || Error::Invalid(format!("{text:?} is not a date (expected YYYY-MM-DD)"));
    if text.len() != 10 {
        return Err(invalid());
    }
    text.parse().map_err(|_| invalid())
}

pub(crate) fn parse_time(text: &str) -> Result<Time> {
    let invalid = || Error::Invalid(format!("{text:?} is not a time (expected HH:MM)"));
    let well_formed = matches!(
        text.as_bytes(),
        [h1, h2, b':', m1, m2]
            if [h1, h2, m1, m2].iter().all(|digit| digit.is_ascii_digit())
    );
    if !well_formed {
        return Err(invalid());
    }
    text.parse().map_err(|_| invalid())
}

pub(crate) fn parse_zone(name: &str) -> Result<TimeZone> {
    TimeZone::get(name).map_err(|_| Error::Invalid(format!("{name:?} is not a known time zone")))
}

pub(crate) fn format_time(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

/// The day `days` after `date`, or `date` itself at the far end of the calendar.
pub(crate) fn add_days(date: Date, days: i32) -> Date {
    date.checked_add(days.days()).unwrap_or(date)
}

/// Whole days from `from` to `to`; negative when `to` is the earlier one.
pub(crate) fn days_between(from: Date, to: Date) -> i32 {
    from.until(to).map_or(0, |span| span.get_days())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due(date: &str, time: Option<&str>, zone: Option<&str>) -> Due {
        Due {
            date: date.into(),
            time: time.map(Into::into),
            zone: zone.map(Into::into),
        }
    }

    impl Due {
        /// As [`Due::resolve`], formatted the way the UI receives it.
        fn local(&self, viewer: &TimeZone) -> Result<LocalDue> {
            let (date, time) = self.resolve(viewer)?;
            Ok(LocalDue {
                date: date.to_string(),
                time: time.map(format_time),
            })
        }
    }

    fn kyiv() -> TimeZone {
        TimeZone::get("Europe/Kyiv").expect("zone")
    }

    #[test]
    fn a_date_alone_is_the_same_day_everywhere() {
        let local = due("2026-12-20", None, None).local(&kyiv()).expect("valid");
        assert_eq!(local.date, "2026-12-20");
        assert_eq!(local.time, None);
    }

    #[test]
    fn a_time_without_a_zone_is_that_time_wherever_you_are() {
        let local = due("2026-12-20", Some("09:30"), None)
            .local(&kyiv())
            .expect("valid");
        assert_eq!(local.date, "2026-12-20");
        assert_eq!(local.time.as_deref(), Some("09:30"));
    }

    #[test]
    fn a_pinned_time_is_converted_and_can_land_on_another_day() {
        // 23:59 "anywhere on Earth" (UTC-12) is 13:59 the next day in Kyiv (UTC+2).
        let aoe = due("2026-12-20", Some("23:59"), Some("Etc/GMT+12"));
        let local = aoe.local(&kyiv()).expect("valid");
        assert_eq!(local.date, "2026-12-21");
        assert_eq!(local.time.as_deref(), Some("13:59"));

        // The same deadline seen from Los Angeles (UTC-8) is 03:59 on the 21st.
        let la = TimeZone::get("America/Los_Angeles").expect("zone");
        let local = aoe.local(&la).expect("valid");
        assert_eq!(local.date, "2026-12-21");
        assert_eq!(local.time.as_deref(), Some("03:59"));
    }

    #[test]
    fn malformed_parts_are_rejected() {
        assert!(due("2026-2-3", None, None).validate().is_err());
        assert!(due("2026-02-30", None, None).validate().is_err());
        assert!(due("tomorrow", None, None).validate().is_err());
        assert!(due("2026-12-20", Some("9:30"), None).validate().is_err());
        assert!(due("2026-12-20", Some("25:00"), None).validate().is_err());
        assert!(
            due("2026-12-20", Some("09:30:15"), None)
                .validate()
                .is_err()
        );
        assert!(
            due("2026-12-20", Some("09:30"), Some("Mars/Olympus"))
                .validate()
                .is_err()
        );
        assert!(
            due("2026-12-20", None, Some("Europe/Kyiv"))
                .validate()
                .is_err(),
            "a zone needs a time"
        );
        assert!(
            due("2026-12-20", Some("09:30"), Some("Europe/Kyiv"))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn adding_days_crosses_month_and_year_ends() {
        let date = parse_date("2026-12-30").expect("date");
        assert_eq!(add_days(date, 3).to_string(), "2027-01-02");
    }

    #[test]
    fn days_between_counts_across_months_in_both_directions() {
        let from = parse_date("2026-12-30").expect("date");
        let to = parse_date("2027-02-02").expect("date");
        assert_eq!(days_between(from, to), 34);
        assert_eq!(days_between(to, from), -34);
        assert_eq!(days_between(from, from), 0);
    }
}
