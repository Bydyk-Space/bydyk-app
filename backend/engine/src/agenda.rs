//! Days with what is on them: tasks on their due date, and Daybook's own
//! events and those from calendar feeds on every day they cover. The calendar's week and month views are both a run of
//! these days, so they agree on which day something belongs to and in what
//! order it shows.
//!
//! A task shows on its due date whether it is open, completed or overdue;
//! an overdue task stays on the day it was due. A task before its start date
//! is left out, and so is everything from a space that is switched off.
//!
//! Order within a day:
//!
//! 1. events with no start time that day (all-day events, and later days of
//!    an event that started earlier), by title, own and feed events alike;
//! 2. whatever has a time, in time order, an event before a task at the same time;
//! 3. tasks without a time, grouped by space (Inbox first, then spaces in
//!    their order), each group in manual order.

use jiff::civil::{Date, Time};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::dates::{self, Now};
use crate::error::{Error, Result};
use crate::events::{self, Event, Placement};
use crate::feeds::{self, ExternalEvent};
use crate::tasks::{self, Task};

/// The most days that can be asked for at once: a month grid of six weeks,
/// with room to spare.
const MAX_CALENDAR_DAYS: i32 = 62;

/// A run of days for the calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    /// `YYYY-MM-DD` in the user's time zone.
    pub today: String,
    /// Every day asked for, in order.
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// In display order.
    pub entries: Vec<Entry>,
}

/// One line of a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Entry {
    /// A task due that day.
    Task { task: Task },
    /// An event on one of the days it covers.
    Event {
        event: Event,
        /// Which of the event's days this is, from 1.
        day: u32,
        /// How many days the event covers.
        days: u32,
        /// `HH:MM` if the event starts on this day at a set time.
        starts: Option<String>,
        /// `HH:MM` if the event ends on this day at a set time.
        ends: Option<String>,
    },
    /// An event from a calendar feed on one of the days it covers. The other
    /// fields mean what they do for [`Entry::Event`].
    External {
        event: ExternalEvent,
        day: u32,
        days: u32,
        starts: Option<String>,
        ends: Option<String>,
    },
}

/// Which of an event's days a day is, and its times on that day.
struct OnDay {
    day: u32,
    days: u32,
    starts: Option<String>,
    ends: Option<String>,
}

/// Where an entry sorts within its day. See the module documentation.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    group: u8,
    time: Option<Time>,
    rank: i64,
    position: i64,
    tie: String,
}

const UNTIMED_EVENTS: u8 = 0;
const TIMED: u8 = 1;
const UNTIMED_TASKS: u8 = 2;

/// The days `from..=to` (`YYYY-MM-DD`) with the tasks due on them, open or
/// completed, and the events that cover them, from the spaces that are
/// switched on. Tasks before their start date are left out.
pub fn calendar(
    conn: &Connection,
    hidden_spaces: &[String],
    from: &str,
    to: &str,
    now: &Now,
) -> Result<Calendar> {
    let from = dates::parse_date(from)?;
    let to = dates::parse_date(to)?;
    if to < from {
        return Err(Error::Invalid(
            "the calendar's last day is before its first".into(),
        ));
    }
    if dates::days_between(from, to) >= MAX_CALENDAR_DAYS {
        return Err(Error::Invalid(format!(
            "the calendar shows at most {MAX_CALENDAR_DAYS} days at once"
        )));
    }
    let mut tasks = tasks::dated(conn, true, now)?;
    tasks.retain(|seen| !hidden_spaces.contains(&seen.task.space_id) && !seen.task.deferred);
    Ok(Calendar {
        today: now.today().to_string(),
        days: days(conn, hidden_spaces, &tasks, from, to, now)?,
    })
}

/// Builds the days `from..=to` out of `tasks` and the events that cover them.
fn days(
    conn: &Connection,
    hidden_spaces: &[String],
    tasks: &[tasks::Seen],
    from: Date,
    to: Date,
    now: &Now,
) -> Result<Vec<Day>> {
    let length = dates::days_between(from, to);
    let mut days: Vec<(Date, Vec<(Place, Entry)>)> = (0..=length)
        .map(|offset| (dates::add_days(from, offset), Vec::new()))
        .collect();

    for seen in tasks {
        let Some((date, _)) = seen.local else {
            continue;
        };
        if let Some((_, entries)) = days.iter_mut().find(|(day, _)| *day == date) {
            entries.push((
                task_place(seen),
                Entry::Task {
                    task: seen.task.clone(),
                },
            ));
        }
    }

    for seen in events::between(conn, from, to, now)?
        .into_iter()
        .filter(|seen| !hidden_spaces.contains(&seen.event.space_id))
    {
        let event = seen.event;
        spread(&mut days, &seen.place, &event.title, &event.id, |on| {
            Entry::Event {
                event: event.clone(),
                day: on.day,
                days: on.days,
                starts: on.starts,
                ends: on.ends,
            }
        });
    }

    for seen in feeds::between(conn, from, to, now)?
        .into_iter()
        .filter(|seen| !hidden_spaces.contains(&seen.event.space_id))
    {
        let event = seen.event;
        spread(&mut days, &seen.place, &event.title, &event.id, |on| {
            Entry::External {
                event: event.clone(),
                day: on.day,
                days: on.days,
                starts: on.starts,
                ends: on.ends,
            }
        });
    }

    Ok(days
        .into_iter()
        .map(|(date, mut entries)| {
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Day {
                date: date.to_string(),
                entries: entries.into_iter().map(|(_, entry)| entry).collect(),
            }
        })
        .collect())
}

fn task_place(seen: &tasks::Seen) -> Place {
    match seen.local.and_then(|(_, time)| time) {
        Some(time) => Place {
            group: TIMED,
            time: Some(time),
            rank: 1,
            position: seen.position,
            tie: seen.task.id.clone(),
        },
        None => Place {
            group: UNTIMED_TASKS,
            time: None,
            rank: seen.space_rank,
            position: seen.position,
            tie: seen.task.id.clone(),
        },
    }
}

/// Puts an event on each of `days` that it covers. `entry` builds the line
/// for one day.
fn spread(
    days: &mut [(Date, Vec<(Place, Entry)>)],
    place: &Placement,
    title: &str,
    id: &str,
    entry: impl Fn(OnDay) -> Entry,
) {
    let total = dates::days_between(place.first, place.last).saturating_add(1);
    for (date, entries) in days {
        if *date < place.first || *date > place.last {
            continue;
        }
        let starts = place.start_time.filter(|_| *date == place.first);
        let ends = place.end_time.filter(|_| *date == place.end);
        let nth = dates::days_between(place.first, *date).saturating_add(1);
        entries.push((
            event_place(title, id, starts),
            entry(OnDay {
                day: u32::try_from(nth).unwrap_or(1),
                days: u32::try_from(total).unwrap_or(1),
                starts: starts.map(dates::format_time),
                ends: ends.map(dates::format_time),
            }),
        ));
    }
}

/// `starts` is the event's start time if it starts on the day being placed.
fn event_place(title: &str, id: &str, starts: Option<Time>) -> Place {
    match starts {
        Some(time) => Place {
            group: TIMED,
            time: Some(time),
            rank: 0,
            position: 0,
            tie: id.to_string(),
        },
        None => Place {
            group: UNTIMED_EVENTS,
            time: None,
            rank: 0,
            position: 0,
            tie: format!("{}\u{0}{id}", title.to_lowercase()),
        },
    }
}
