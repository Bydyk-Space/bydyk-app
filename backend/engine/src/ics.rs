//! Reading an iCalendar (`.ics`) feed into plain dated events.
//!
//! A feed describes a repeating event once, with a rule ("every Tuesday,
//! except 3 March, and the one on the 10th moved to 15:00"). Daybook's own
//! events do not repeat, so a feed is unfolded here into one [`Occurrence`]
//! per date, and everything after this module deals in ordinary events.
//!
//! The parsing, the repeat rules and the time zones (including the Windows
//! zone names Outlook writes) are the `calcard` library's work. This is the
//! only module that touches it or `chrono`.

use std::collections::{HashMap, HashSet};

use calcard::common::PartialDateTime;
use calcard::common::timezone::Tz;
use calcard::icalendar::dates::{CalendarEvent, TimeOrDelta};
use calcard::icalendar::{
    ICalendar, ICalendarComponent, ICalendarComponentType, ICalendarEntry, ICalendarParameterValue,
    ICalendarParticipationStatus, ICalendarProperty, ICalendarStatus, ICalendarValue, Uri,
};
use calcard::{Entry, Parser};
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta};
use jiff::civil::Date;

use crate::error::{Error, Result};
use crate::events::When;
use crate::feeds::Response;

/// The most occurrences one feed is unfolded into. Rules are cut off at the
/// end of the window first, so only a broken or absurd feed gets near this.
const MAX_OCCURRENCES: usize = 100_000;

/// An address counts as the calendar's owner when it is invited to at least
/// this many tenths of the events that have guests.
const OWNER_SHARE_TENTHS: usize = 9;

const MAX_TITLE_CHARS: usize = 500;
const MAX_LOCATION_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 20_000;

/// One event on one date, as read from a feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Occurrence {
    /// The feed's identifier for the event; shared by every occurrence of a
    /// repeating event.
    pub(crate) uid: String,
    pub(crate) title: String,
    pub(crate) location: String,
    pub(crate) notes: String,
    /// Times with a known zone are given in UTC; times without one are
    /// "floating" and mean that time wherever the user is.
    pub(crate) when: When,
    /// The user's answer to the invitation; `None` when they are not among
    /// the attendees or their address is not known.
    pub(crate) response: Option<Response>,
}

/// Everything a feed has between two days.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Feed {
    /// The calendar's own name, if it gives one.
    pub(crate) name: Option<String>,
    pub(crate) occurrences: Vec<Occurrence>,
    /// Events that could not be read (no start, an invalid rule) and were left out.
    pub(crate) unreadable: usize,
}

/// Reads feed text and unfolds it into the occurrences that touch the days
/// `from..=to`. Cancelled events are left out. `me` is the user's email
/// address, used to find their answer among each event's attendees; without
/// it the calendar's owner is worked out from the feed ([`owner`]).
pub(crate) fn read(text: &str, me: Option<&str>, from: Date, to: Date) -> Result<Feed> {
    let mut calendars = Vec::new();
    let mut parser = Parser::new(text);
    loop {
        match parser.entry() {
            Entry::ICalendar(calendar) => calendars.push(calendar),
            Entry::Eof => break,
            // Stray lines and other kinds of entry are skipped; one bad line
            // should not hide a whole calendar.
            _ => {}
        }
    }
    if calendars.is_empty() {
        return Err(Error::Invalid(
            "that address did not return a calendar".into(),
        ));
    }

    let me = me.map(str::to_lowercase).or_else(|| owner(&calendars));
    let me = me.as_deref();
    let window = (from.to_string(), to.to_string());
    let mut feed = Feed::default();
    for mut calendar in calendars {
        if feed.name.is_none() {
            feed.name = calendar_name(&calendar);
        }
        end_open_rules_at(&mut calendar, to);

        let expanded = calendar.expand_dates(Tz::Floating, MAX_OCCURRENCES);
        feed.unreadable = feed.unreadable.saturating_add(expanded.errors.len());
        for event in &expanded.events {
            let component = usize::try_from(event.comp_id)
                .ok()
                .and_then(|index| calendar.components.get(index));
            let Some(component) = component else {
                continue;
            };
            if let Some(occurrence) = occurrence(component, event, me)
                && occurrence.when.end_date >= window.0
                && occurrence.when.start_date <= window.1
            {
                feed.occurrences.push(occurrence);
            }
        }
    }
    feed.occurrences.sort_by(|a, b| {
        (&a.when.start_date, &a.when.start_time, &a.uid).cmp(&(
            &b.when.start_date,
            &b.when.start_time,
            &b.uid,
        ))
    });
    Ok(feed)
}

/// A rule with neither a count nor an end date goes on for ever. Unfolding
/// stops at the end of the window, so every rule that runs past it is given
/// that end.
fn end_open_rules_at(calendar: &mut ICalendar, last: Date) {
    let Ok(year) = u16::try_from(last.year()) else {
        return;
    };
    let end = PartialDateTime {
        year: Some(year),
        month: u8::try_from(last.month()).ok(),
        day: u8::try_from(last.day()).ok(),
        hour: Some(23),
        minute: Some(59),
        second: Some(59),
        ..PartialDateTime::default()
    };
    let rules = calendar
        .components
        .iter_mut()
        .flat_map(|component| &mut component.entries)
        .filter(|entry| entry.name == ICalendarProperty::Rrule)
        .flat_map(|entry| &mut entry.values);
    for value in rules {
        let ICalendarValue::RecurrenceRule(rule) = value else {
            continue;
        };
        let runs_past = match &rule.until {
            Some(until) => (until.year, until.month, until.day) > (end.year, end.month, end.day),
            None => rule.count.is_none(),
        };
        if runs_past {
            rule.until = Some(end.clone());
        }
    }
}

/// Turns one unfolded date of a component into an [`Occurrence`]. `None` for
/// anything that is not a live event.
fn occurrence(
    component: &ICalendarComponent,
    event: &CalendarEvent<DateTime<Tz>, TimeOrDelta<DateTime<Tz>, TimeDelta>>,
    me: Option<&str>,
) -> Option<Occurrence> {
    if component.component_type != ICalendarComponentType::VEvent
        || component.status() == Some(&ICalendarStatus::Cancelled)
    {
        return None;
    }

    let start = event.start;
    // An event with a start time but neither an end nor a length is a moment.
    let has_length = component.has_property(&ICalendarProperty::Dtend)
        || component.has_property(&ICalendarProperty::Duration);
    let end = match &event.end {
        TimeOrDelta::Time(end) => *end,
        TimeOrDelta::Delta(length) if has_length || !has_time(component) => {
            start.checked_add_signed(*length)?
        }
        TimeOrDelta::Delta(_) => start,
    };

    let when = if !has_time(component) {
        // Whole days. The feed's end is the day after the last one.
        let first = start.naive_local().date();
        let last = end.naive_local().date().pred_opt()?.max(first);
        When {
            start_date: day(first),
            end_date: day(last),
            start_time: None,
            end_time: None,
            zone: None,
        }
    } else if start.timezone().is_floating() {
        // The library unfolds a rule in local time and hands back dates
        // without a zone when the start was written with an offset ("Z" for
        // UTC) and not a zone name. Put the offset back.
        match written_offset(component) {
            Some(offset) => timed(
                start.naive_local().checked_sub_signed(offset)?,
                end.naive_local().checked_sub_signed(offset)?,
                Some("UTC"),
            ),
            None => timed(start.naive_local(), end.naive_local(), None),
        }
    } else {
        timed(start.naive_utc(), end.naive_utc(), Some("UTC"))
    };

    let text = |property: ICalendarProperty, max_chars: usize| {
        component
            .property(&property)
            .and_then(|entry| entry.values.first())
            .and_then(ICalendarValue::as_text)
            .map_or_else(String::new, |text| {
                text.trim().chars().take(max_chars).collect()
            })
    };
    let title = text(ICalendarProperty::Summary, MAX_TITLE_CHARS);

    Some(Occurrence {
        uid: component.uid().unwrap_or_default().to_string(),
        title: if title.is_empty() {
            "(No title)".to_string()
        } else {
            title
        },
        location: text(ICalendarProperty::Location, MAX_LOCATION_CHARS),
        notes: text(ICalendarProperty::Description, MAX_NOTES_CHARS),
        when,
        response: me.and_then(|me| response_of(component, me)),
    })
}

/// Whose calendar this is, when the feed gives it away: the one address
/// invited to every event that has guests. A calendar lists its owner among
/// the guests of each event they were invited to or invited others to, so
/// over a whole calendar nobody else comes close. `None` when two addresses
/// are equally common (a calendar with a single meeting, say).
fn owner(calendars: &[ICalendar]) -> Option<String> {
    let mut invited = 0_usize;
    let mut counts: HashMap<String, usize> = HashMap::new();
    let events = calendars
        .iter()
        .flat_map(|calendar| &calendar.components)
        .filter(|component| component.component_type == ICalendarComponentType::VEvent);
    for event in events {
        let guests: HashSet<String> = attendees(event)
            .map(|(address, _)| address.to_lowercase())
            .collect();
        if guests.is_empty() {
            continue;
        }
        invited += 1;
        for guest in guests {
            *counts.entry(guest).or_default() += 1;
        }
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let mut ranked = ranked.into_iter();
    let (address, count) = ranked.next()?;
    let runner_up = ranked.next().map_or(0, |(_, count)| count);
    // Nearly every event, to allow for the odd one the owner was left off.
    let nearly_all = count.saturating_mul(10) >= invited.saturating_mul(OWNER_SHARE_TENTHS);
    (nearly_all && count > runner_up).then_some(address)
}

/// The guests of an event: each one's email address, without the `mailto:`
/// it is written with, and the line it comes from.
fn attendees(component: &ICalendarComponent) -> impl Iterator<Item = (&str, &ICalendarEntry)> {
    component
        .entries
        .iter()
        .filter(|entry| entry.name == ICalendarProperty::Attendee)
        .filter_map(|entry| {
            let address = entry.values.iter().find_map(|value| match value {
                ICalendarValue::Uri(Uri::Location(address)) | ICalendarValue::Text(address) => {
                    Some(address.trim())
                }
                _ => None,
            })?;
            let address = match address.get(..7) {
                Some(scheme) if scheme.eq_ignore_ascii_case("mailto:") => {
                    address.get(7..).unwrap_or_default()
                }
                _ => address,
            };
            (!address.is_empty()).then_some((address, entry))
        })
}

/// What the attendee with the address `me` answered. An occurrence that was
/// moved or answered on its own is its own component with its own attendees.
fn response_of(component: &ICalendarComponent, me: &str) -> Option<Response> {
    let (_, attendee) =
        attendees(component).find(|(address, _)| address.eq_ignore_ascii_case(me))?;
    let status = attendee.params.iter().find_map(|param| match &param.value {
        ICalendarParameterValue::Partstat(status) => Some(status),
        _ => None,
    });
    Some(match status {
        Some(ICalendarParticipationStatus::Accepted) => Response::Accepted,
        Some(ICalendarParticipationStatus::Declined) => Response::Declined,
        Some(ICalendarParticipationStatus::Tentative) => Response::Tentative,
        // No status means no answer yet; the rarer ones (delegated and the
        // task-only statuses) are not answers Daybook shows.
        _ => Response::Pending,
    })
}

/// Whether the component's start is a date and time, not a whole day. An
/// occurrence that was moved carries its own start; the others use the
/// start of the event they repeat.
fn has_time(component: &ICalendarComponent) -> bool {
    component
        .property(&ICalendarProperty::Dtstart)
        .and_then(|entry| entry.values.first())
        .and_then(ICalendarValue::as_partial_date_time)
        .is_some_and(PartialDateTime::has_time)
}

/// The offset from UTC a component's start is written with, if it has one:
/// zero for `...Z`, two hours for `...+0200`.
fn written_offset(component: &ICalendarComponent) -> Option<TimeDelta> {
    let start = component
        .property(&ICalendarProperty::Dtstart)
        .and_then(|entry| entry.values.first())
        .and_then(ICalendarValue::as_partial_date_time)?;
    let minutes = i64::from(start.tz_hour?) * 60 + i64::from(start.tz_minute.unwrap_or(0));
    Some(TimeDelta::minutes(if start.tz_minus {
        -minutes
    } else {
        minutes
    }))
}

fn timed(start: NaiveDateTime, end: NaiveDateTime, zone: Option<&str>) -> When {
    // An end before the start is a broken entry; show it as a moment.
    let end = end.max(start);
    When {
        start_date: day(start.date()),
        end_date: day(end.date()),
        start_time: Some(minute(start)),
        end_time: Some(minute(end)),
        zone: zone.map(str::to_string),
    }
}

/// `YYYY-MM-DD`.
fn day(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// `HH:MM`; seconds are dropped.
fn minute(moment: NaiveDateTime) -> String {
    moment.format("%H:%M").to_string()
}

/// The name a calendar gives itself (`X-WR-CALNAME`, which every large
/// provider writes).
fn calendar_name(calendar: &ICalendar) -> Option<String> {
    calendar
        .components
        .iter()
        .filter(|component| component.component_type == ICalendarComponentType::VCalendar)
        .flat_map(|component| &component.entries)
        .find(|entry| {
            matches!(&entry.name, ICalendarProperty::Other(name) if name.eq_ignore_ascii_case("X-WR-CALNAME"))
        })
        .and_then(|entry| entry.values.first())
        .and_then(ICalendarValue::as_text)
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;

    fn wrap(body: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Daybook//Test//EN\r\nX-WR-CALNAME:Work calendar\r\n{}END:VCALENDAR\r\n",
            body.trim_start().replace('\n', "\r\n")
        )
    }

    /// Reads a feed for the first half of 2027 and prints each occurrence on
    /// one line: `2027-03-02 09:00-10:00 UTC Title`.
    fn lines(body: &str) -> Vec<String> {
        lines_between(body, "2027-01-01", "2027-06-30")
    }

    fn lines_between(body: &str, from: &str, to: &str) -> Vec<String> {
        let feed = read(
            &wrap(body),
            None,
            parse_date(from).expect("date"),
            parse_date(to).expect("date"),
        )
        .expect("a calendar");
        feed.occurrences
            .iter()
            .map(|occurrence| {
                let when = &occurrence.when;
                let days = if when.start_date == when.end_date {
                    when.start_date.clone()
                } else {
                    format!("{}..{}", when.start_date, when.end_date)
                };
                let times = match (&when.start_time, &when.end_time) {
                    (Some(start), Some(end)) => {
                        format!(
                            " {start}-{end} {}",
                            when.zone.as_deref().unwrap_or("floating")
                        )
                    }
                    _ => String::new(),
                };
                format!("{days}{times} {}", occurrence.title)
            })
            .collect()
    }

    #[test]
    fn text_that_is_not_a_calendar_is_refused() {
        let today = parse_date("2027-01-01").expect("date");
        assert!(matches!(
            read("<html>Sign in</html>", None, today, today),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            read("", None, today, today),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn a_single_event_keeps_its_details_and_is_given_in_utc() {
        let feed = read(
            &wrap(
                "
BEGIN:VEVENT
UID:one@example
DTSTART:20270302T140000Z
DTEND:20270302T153000Z
SUMMARY: Planning
LOCATION:Room 4
DESCRIPTION:Bring the roadmap.\\nAnd coffee.
END:VEVENT
",
            ),
            None,
            parse_date("2027-01-01").expect("date"),
            parse_date("2027-12-31").expect("date"),
        )
        .expect("a calendar");

        assert_eq!(feed.name.as_deref(), Some("Work calendar"));
        assert_eq!(feed.unreadable, 0);
        assert_eq!(
            feed.occurrences,
            [Occurrence {
                uid: "one@example".into(),
                title: "Planning".into(),
                location: "Room 4".into(),
                notes: "Bring the roadmap.\nAnd coffee.".into(),
                when: When {
                    start_date: "2027-03-02".into(),
                    end_date: "2027-03-02".into(),
                    start_time: Some("14:00".into()),
                    end_time: Some("15:30".into()),
                    zone: Some("UTC".into()),
                },
                response: None,
            }]
        );
    }

    #[test]
    fn whole_day_events_end_on_their_last_day() {
        assert_eq!(
            lines(
                "
BEGIN:VEVENT
UID:conf@example
DTSTART;VALUE=DATE:20270310
DTEND;VALUE=DATE:20270313
SUMMARY:Conference
END:VEVENT
BEGIN:VEVENT
UID:birthday@example
DTSTART;VALUE=DATE:20270315
SUMMARY:Birthday
END:VEVENT
"
            ),
            ["2027-03-10..2027-03-12 Conference", "2027-03-15 Birthday"]
        );
    }

    #[test]
    fn a_time_in_a_named_zone_is_converted_and_one_without_a_zone_floats() {
        assert_eq!(
            lines(
                "
BEGIN:VEVENT
UID:kyiv@example
DTSTART;TZID=Europe/Kyiv:20270302T100000
DTEND;TZID=Europe/Kyiv:20270302T110000
SUMMARY:In Kyiv
END:VEVENT
BEGIN:VEVENT
UID:floating@example
DTSTART:20270303T080000
DTEND:20270303T083000
SUMMARY:Wherever I am
END:VEVENT
BEGIN:VEVENT
UID:moment@example
DTSTART:20270304T170000Z
SUMMARY:Deadline
END:VEVENT
"
            ),
            [
                "2027-03-02 08:00-09:00 UTC In Kyiv",
                "2027-03-03 08:00-08:30 floating Wherever I am",
                "2027-03-04 17:00-17:00 UTC Deadline",
            ]
        );
    }

    /// Outlook names zones the Windows way and describes them in the feed.
    #[test]
    fn a_windows_zone_name_is_understood() {
        assert_eq!(
            lines(
                "
BEGIN:VTIMEZONE
TZID:Pacific Standard Time
BEGIN:STANDARD
DTSTART:16010101T020000
TZOFFSETFROM:-0700
TZOFFSETTO:-0800
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:-0800
TZOFFSETTO:-0700
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
UID:outlook@example
DTSTART;TZID=Pacific Standard Time:20270112T090000
DTEND;TZID=Pacific Standard Time:20270112T093000
SUMMARY:Sync
END:VEVENT
"
            ),
            ["2027-01-12 17:00-17:30 UTC Sync"]
        );
    }

    #[test]
    fn a_weekly_rule_is_unfolded_with_its_skipped_and_moved_dates() {
        assert_eq!(
            lines(
                "
BEGIN:VEVENT
UID:standup@example
DTSTART:20270105T090000Z
DTEND:20270105T091500Z
RRULE:FREQ=WEEKLY;BYDAY=TU;UNTIL=20270209T235959Z
EXDATE:20270119T090000Z
SUMMARY:Standup
END:VEVENT
BEGIN:VEVENT
UID:standup@example
RECURRENCE-ID:20270126T090000Z
DTSTART:20270126T150000Z
DTEND:20270126T160000Z
SUMMARY:Standup (moved)
END:VEVENT
"
            ),
            [
                "2027-01-05 09:00-09:15 UTC Standup",
                "2027-01-12 09:00-09:15 UTC Standup",
                "2027-01-26 15:00-16:00 UTC Standup (moved)",
                "2027-02-02 09:00-09:15 UTC Standup",
                "2027-02-09 09:00-09:15 UTC Standup",
            ]
        );
    }

    /// 09:00 in Kyiv is 07:00 UTC in winter and 06:00 UTC in summer; the
    /// meeting stays at 09:00 local across the change on 28 March 2027.
    #[test]
    fn a_rule_keeps_its_local_time_across_a_clock_change() {
        assert_eq!(
            lines_between(
                "
BEGIN:VEVENT
UID:weekly@example
DTSTART;TZID=Europe/Kyiv:20270322T090000
DTEND;TZID=Europe/Kyiv:20270322T100000
RRULE:FREQ=WEEKLY;COUNT=3
SUMMARY:Weekly
END:VEVENT
",
                "2027-03-01",
                "2027-04-30"
            ),
            [
                "2027-03-22 07:00-08:00 UTC Weekly",
                "2027-03-29 06:00-07:00 UTC Weekly",
                "2027-04-05 06:00-07:00 UTC Weekly",
            ]
        );
    }

    /// A rule with no end is unfolded up to the end of the days asked for,
    /// however long ago it started, and nothing outside those days is kept.
    #[test]
    fn an_endless_rule_stops_at_the_end_of_the_window() {
        let body = "
BEGIN:VEVENT
UID:daily@example
DTSTART:20150105T080000Z
DTEND:20150105T081500Z
RRULE:FREQ=DAILY
SUMMARY:Daily
END:VEVENT
BEGIN:VEVENT
UID:monthly@example
DTSTART;VALUE=DATE:20200115
RRULE:FREQ=MONTHLY;BYMONTHDAY=15
SUMMARY:Rent
END:VEVENT
";
        let week = lines_between(body, "2027-03-10", "2027-03-16");
        assert_eq!(week.len(), 8, "{week:?}");
        assert_eq!(
            week.first().map(String::as_str),
            Some("2027-03-10 08:00-08:15 UTC Daily")
        );
        assert!(week.contains(&"2027-03-15 Rent".to_string()));
        assert_eq!(
            week.last().map(String::as_str),
            Some("2027-03-16 08:00-08:15 UTC Daily")
        );
    }

    #[test]
    fn cancelled_events_and_things_that_are_not_events_are_left_out() {
        assert_eq!(
            lines(
                "
BEGIN:VEVENT
UID:gone@example
DTSTART:20270302T140000Z
DTEND:20270302T150000Z
STATUS:CANCELLED
SUMMARY:Cancelled
END:VEVENT
BEGIN:VTODO
UID:todo@example
DTSTART:20270302T140000Z
DUE:20270303T140000Z
SUMMARY:A to-do
END:VTODO
BEGIN:VEVENT
UID:kept@example
DTSTART:20270302T160000Z
DTEND:20270302T170000Z
END:VEVENT
"
            ),
            ["2027-03-02 16:00-17:00 UTC (No title)"]
        );
    }

    #[test]
    fn an_event_that_cannot_be_read_is_counted_and_the_rest_is_kept() {
        let feed = read(
            &wrap(
                "
BEGIN:VEVENT
UID:broken@example
SUMMARY:No start
END:VEVENT
BEGIN:VEVENT
UID:fine@example
DTSTART:20270302T160000Z
SUMMARY:Fine
END:VEVENT
",
            ),
            None,
            parse_date("2027-01-01").expect("date"),
            parse_date("2027-12-31").expect("date"),
        )
        .expect("a calendar");
        assert_eq!(feed.unreadable, 1);
        assert_eq!(feed.occurrences.len(), 1);
    }

    /// The user's answers in the first half of 2027, one line per
    /// occurrence: `2027-03-02 Title: Some(Declined)`.
    fn answers(me: Option<&str>, body: &str) -> Vec<String> {
        read(
            &wrap(body),
            me,
            parse_date("2027-01-01").expect("date"),
            parse_date("2027-06-30").expect("date"),
        )
        .expect("a calendar")
        .occurrences
        .iter()
        .map(|occurrence| {
            format!(
                "{} {}: {:?}",
                occurrence.when.start_date, occurrence.title, occurrence.response
            )
        })
        .collect()
    }

    const INVITATIONS: &str = "
BEGIN:VEVENT
UID:review@example
DTSTART:20270302T140000Z
DTEND:20270302T150000Z
ORGANIZER;CN=Boss:mailto:boss@example.com
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED;CN=Boss:mailto:boss@example.com
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=DECLINED;CN=Me;X-NUM-GUESTS=0:mailto:Me@Example.com
SUMMARY:Review
END:VEVENT
BEGIN:VEVENT
UID:maybe@example
DTSTART:20270303T140000Z
ATTENDEE;PARTSTAT=TENTATIVE:MAILTO:me@example.com
SUMMARY:Maybe
END:VEVENT
BEGIN:VEVENT
UID:new@example
DTSTART:20270304T140000Z
ATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:me@example.com
SUMMARY:New
END:VEVENT
BEGIN:VEVENT
UID:bare@example
DTSTART:20270305T140000Z
ATTENDEE:mailto:me@example.com
SUMMARY:Bare
END:VEVENT
BEGIN:VEVENT
UID:others@example
DTSTART:20270306T140000Z
ATTENDEE;PARTSTAT=DECLINED:mailto:someone@example.com
SUMMARY:Others
END:VEVENT
BEGIN:VEVENT
UID:mine@example
DTSTART:20270307T140000Z
SUMMARY:Mine
END:VEVENT
";

    #[test]
    fn the_users_answer_is_found_among_the_attendees() {
        assert_eq!(
            answers(Some("me@example.com"), INVITATIONS),
            [
                "2027-03-02 Review: Some(Declined)",
                "2027-03-03 Maybe: Some(Tentative)",
                "2027-03-04 New: Some(Pending)",
                "2027-03-05 Bare: Some(Pending)",
                "2027-03-06 Others: None",
                "2027-03-07 Mine: None",
            ]
        );
    }

    #[test]
    fn without_an_address_the_one_invited_to_everything_is_taken_for_the_user() {
        // me@example.com is a guest of four of the five events with guests.
        // That is short of nearly all, so nobody is singled out...
        let unsure = answers(None, INVITATIONS);
        assert_eq!(unsure.len(), 6);
        assert!(
            unsure.iter().all(|line| line.ends_with(": None")),
            "{unsure:?}"
        );

        // ...until the feed looks like one person's calendar.
        let mine = INVITATIONS.replace("someone@example.com", "ME@example.com");
        assert_eq!(
            answers(None, &mine),
            [
                "2027-03-02 Review: Some(Declined)",
                "2027-03-03 Maybe: Some(Tentative)",
                "2027-03-04 New: Some(Pending)",
                "2027-03-05 Bare: Some(Pending)",
                "2027-03-06 Others: Some(Declined)",
                "2027-03-07 Mine: None",
            ]
        );
    }

    #[test]
    fn two_equally_common_guests_leave_the_user_unknown() {
        assert_eq!(
            answers(
                None,
                "
BEGIN:VEVENT
UID:pair@example
DTSTART:20270302T140000Z
ATTENDEE;PARTSTAT=ACCEPTED:mailto:one@example.com
ATTENDEE;PARTSTAT=DECLINED:mailto:two@example.com
SUMMARY:Pair
END:VEVENT
"
            ),
            ["2027-03-02 Pair: None"]
        );
    }

    #[test]
    fn a_given_address_wins_over_the_guess() {
        let mine = INVITATIONS.replace("someone@example.com", "me@example.com");
        let boss: Vec<String> = answers(Some("Boss@Example.com"), &mine);
        assert_eq!(
            boss.first().map(String::as_str),
            Some("2027-03-02 Review: Some(Accepted)")
        );
        assert!(
            boss.iter().skip(1).all(|line| line.ends_with(": None")),
            "{boss:?}"
        );
    }

    #[test]
    fn one_date_of_a_repeating_event_can_be_answered_on_its_own() {
        assert_eq!(
            answers(
                Some("me@example.com"),
                "
BEGIN:VEVENT
UID:weekly@example
DTSTART:20270301T100000Z
DTEND:20270301T103000Z
RRULE:FREQ=WEEKLY;COUNT=3
ATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.com
SUMMARY:Weekly
END:VEVENT
BEGIN:VEVENT
UID:weekly@example
RECURRENCE-ID:20270308T100000Z
DTSTART:20270308T100000Z
DTEND:20270308T103000Z
ATTENDEE;PARTSTAT=DECLINED:mailto:me@example.com
SUMMARY:Weekly
END:VEVENT
"
            ),
            [
                "2027-03-01 Weekly: Some(Accepted)",
                "2027-03-08 Weekly: Some(Declined)",
                "2027-03-15 Weekly: Some(Accepted)",
            ]
        );
    }
}
