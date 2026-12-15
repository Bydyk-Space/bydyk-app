//! Days with what is on them: tasks on their due date and events on every
//! day they cover. Both the upcoming list and the calendar are built here, so
//! they agree on which day something belongs to and in what order it shows.
//!
//! Order within a day:
//!
//! 1. events with no start time that day (all-day events, and later days of
//!    an event that started earlier), by title;
//! 2. whatever has a time, in time order, an event before a task at the same time;
//! 3. tasks without a time, grouped by scope (Inbox first, then scopes in
//!    their order), each group in manual order.

use jiff::civil::{Date, Time};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::dates::{self, Now};
use crate::error::{Error, Result};
use crate::events::{self, Event};
use crate::tasks::{self, Task};

/// The upcoming list covers today and this many days after it.
const DAYS_AHEAD: i32 = 7;
/// The most days the calendar can be asked for at once: a month grid of six
/// weeks, with room to spare.
const MAX_CALENDAR_DAYS: i32 = 62;

/// The rolling list: what is overdue, then today and the days after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    /// `YYYY-MM-DD` in the user's time zone.
    pub today: String,
    /// Open tasks due before today.
    pub overdue: Vec<Task>,
    /// Today first. Days with nothing on them are included, empty.
    pub days: Vec<Day>,
}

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
}

/// Which tasks a view wants.
#[derive(Debug, Clone, Copy)]
struct Wanted {
    completed: bool,
    deferred: bool,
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

/// Overdue tasks, then today and the next seven days with open tasks and
/// events from the scopes that are switched on. Tasks before their start
/// date are left out.
pub fn upcoming(conn: &Connection, hidden_scopes: &[String], now: &Now) -> Result<Upcoming> {
    let today = now.today();
    let wanted = Wanted {
        completed: false,
        deferred: false,
    };
    let tasks = visible_tasks(conn, hidden_scopes, wanted, now)?;

    let mut overdue: Vec<&tasks::Seen> = tasks
        .iter()
        .filter(|seen| seen.local.is_some_and(|(date, _)| date < today))
        .collect();
    overdue.sort_by_cached_key(|seen| (seen.local.map(|(date, _)| date), task_place(seen)));
    let overdue = overdue.into_iter().map(|seen| seen.task.clone()).collect();

    let to = dates::add_days(today, DAYS_AHEAD);
    let days = days(conn, hidden_scopes, &tasks, today, to, now)?;
    Ok(Upcoming {
        today: today.to_string(),
        overdue,
        days,
    })
}

/// The days `from..=to` (`YYYY-MM-DD`) with every task due on them, open or
/// completed, and every event, from the scopes that are switched on.
pub fn calendar(
    conn: &Connection,
    hidden_scopes: &[String],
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
    let wanted = Wanted {
        completed: true,
        deferred: true,
    };
    let tasks = visible_tasks(conn, hidden_scopes, wanted, now)?;
    Ok(Calendar {
        today: now.today().to_string(),
        days: days(conn, hidden_scopes, &tasks, from, to, now)?,
    })
}

fn visible_tasks(
    conn: &Connection,
    hidden_scopes: &[String],
    wanted: Wanted,
    now: &Now,
) -> Result<Vec<tasks::Seen>> {
    let mut tasks = tasks::dated(conn, wanted.completed, now)?;
    tasks.retain(|seen| {
        !hidden_scopes.contains(&seen.task.scope_id) && (wanted.deferred || !seen.task.deferred)
    });
    Ok(tasks)
}

/// Builds the days `from..=to` out of `tasks` and the events that cover them.
fn days(
    conn: &Connection,
    hidden_scopes: &[String],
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

    let events = events::between(conn, from, to, now)?;
    for seen in events
        .iter()
        .filter(|seen| !hidden_scopes.contains(&seen.event.scope_id))
    {
        let total = dates::days_between(seen.first, seen.last).saturating_add(1);
        for (date, entries) in &mut days {
            if *date < seen.first || *date > seen.last {
                continue;
            }
            let starts = seen.start_time.filter(|_| *date == seen.first);
            let ends = seen.end_time.filter(|_| *date == seen.end);
            let nth = dates::days_between(seen.first, *date).saturating_add(1);
            entries.push((
                event_place(&seen.event, starts),
                Entry::Event {
                    event: seen.event.clone(),
                    day: u32::try_from(nth).unwrap_or(1),
                    days: u32::try_from(total).unwrap_or(1),
                    starts: starts.map(dates::format_time),
                    ends: ends.map(dates::format_time),
                },
            ));
        }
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
            rank: seen.scope_rank,
            position: seen.position,
            tie: seen.task.id.clone(),
        },
    }
}

/// `starts` is the event's start time if it starts on the day being placed.
fn event_place(event: &Event, starts: Option<Time>) -> Place {
    match starts {
        Some(time) => Place {
            group: TIMED,
            time: Some(time),
            rank: 0,
            position: 0,
            tie: event.id.clone(),
        },
        None => Place {
            group: UNTIMED_EVENTS,
            time: None,
            rank: 0,
            position: 0,
            tie: format!("{}\u{0}{}", event.title.to_lowercase(), event.id),
        },
    }
}
