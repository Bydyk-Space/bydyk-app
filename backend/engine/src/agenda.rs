//! Days with what is on them: tasks on their due date and on the day set to
//! work on them, and Bydyk's own events and those from calendar feeds on
//! every day they cover. The calendar's week and month views are both a run
//! of these days, so they agree on which day something belongs to and in
//! what order it shows.
//!
//! A task shows on its due date whether it is open, completed or overdue;
//! an overdue task stays on the day it was due. One with a time to work on
//! it shows on that day too, at that time. A repeating task shows on each of
//! its days instead, done or not day by day, and one not done on a day that
//! has passed counts as overdue there. Everything from a space that is
//! switched off is left out.
//!
//! Order within a day, first for everything still ahead and then, below it,
//! in the same order for what is settled (tasks that are done and one-day
//! events that are over, which the calendar shows crossed out):
//!
//! 1. events that cover more than one day, each in its lane (see below);
//! 2. one-day events with no start time, by title, own and feed events alike;
//! 3. whatever has a time, in time order, an event before a task at the same time;
//! 4. tasks without a time, grouped by space (Inbox first, then spaces in
//!    their order), each group in manual order;
//! 5. on today, the tasks being worked on.
//!
//! An event that covers several days is given a lane, a place counted from
//! the top, that it keeps on each of its days within a week, so the days of
//! one event line up across the columns. A week here is seven days counted
//! from the first day asked for, which is how both calendar views ask.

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
    /// A task on the day it is due, on the day set to work on it, or on
    /// today while it is being worked on.
    Task {
        task: Task,
        /// The task is here because this is the day set to work on it, at
        /// that time if it has one. When it is due the same day, this is its
        /// only entry there.
        planned: bool,
        /// For a repeating task: the day (`YYYY-MM-DD`) this entry is, to
        /// tick it off by. The task's `completed` and `overdue` are then
        /// about this day.
        occurrence: Option<String>,
        /// The task is here because today is in its working window (from
        /// its start date up to its deadline) or because it is overdue; the
        /// day it is due is another one.
        working: bool,
    },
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
        /// For an event of several days: its place from the top, from 0,
        /// the same on each of its days in a week. A day that has an entry
        /// in a lane but none in the lanes before it leaves those empty.
        lane: Option<u32>,
    },
    /// The day a conference's call for proposals closes: a marker that
    /// lasts the whole day, drawn like an event. It is the conference's own
    /// CFP deadline, not something stored apart from it.
    Deadline {
        /// The conference.
        event: Event,
        /// `HH:MM` when the deadline has a time, in the user's zone.
        time: Option<String>,
        /// The deadline has gone by.
        past: bool,
    },
    /// An event from a calendar feed on one of the days it covers. The other
    /// fields mean what they do for [`Entry::Event`].
    External {
        event: ExternalEvent,
        day: u32,
        days: u32,
        starts: Option<String>,
        ends: Option<String>,
        lane: Option<u32>,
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

/// Events of several days, in their lanes.
const LANES: u8 = 0;
const UNTIMED_EVENTS: u8 = 1;
const TIMED: u8 = 2;
const UNTIMED_TASKS: u8 = 3;
/// Tasks being worked on, after everything that belongs to the day itself.
const WORKING_TASKS: u8 = 4;
/// The days that share lanes: a row of the calendar.
const WEEK: usize = 7;

/// What decides which tasks and events a calendar shows.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    /// The spaces whose tasks and events are left out.
    pub hidden_spaces: &'a [String],
    /// How many days before its deadline work on a task starts when the
    /// task has no start date of its own.
    pub lead_days: u32,
}

/// The days `from..=to` (`YYYY-MM-DD`) with the tasks due on them or set to
/// be worked on then, open or completed, and the events that cover them,
/// from the spaces that are switched on. Today also carries the open tasks
/// being worked on: those whose start date has come (`lead_days` before the
/// deadline when they have none of their own), those that are overdue and
/// those whose day to work on them has passed; and the tasks of another day
/// that were completed today.
pub fn calendar(
    conn: &Connection,
    shown: &Shown<'_>,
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
    tasks.retain(|seen| !shown.hidden_spaces.contains(&seen.task.space_id));
    Ok(Calendar {
        today: now.today().to_string(),
        days: days(conn, shown, &tasks, from, to, now)?,
    })
}

/// Builds the days `from..=to` out of `tasks` and the events that cover them.
fn days(
    conn: &Connection,
    shown: &Shown<'_>,
    tasks: &[tasks::Seen],
    from: Date,
    to: Date,
    now: &Now,
) -> Result<Vec<Day>> {
    let length = dates::days_between(from, to);
    let mut days: Vec<(Date, Vec<(Place, Entry)>)> = (0..=length)
        .map(|offset| (dates::add_days(from, offset), Vec::new()))
        .collect();

    put_tasks(&mut days, tasks, shown, from, to, now);

    for seen in events::between(conn, from, to, now)?
        .into_iter()
        .filter(|seen| !shown.hidden_spaces.contains(&seen.event.space_id))
    {
        let event = seen.event;
        spread(&mut days, &seen.place, &event.title, &event.id, |on| {
            Entry::Event {
                event: event.clone(),
                day: on.day,
                days: on.days,
                starts: on.starts,
                ends: on.ends,
                lane: None,
            }
        });
    }

    for deadline in events::deadlines(conn, from, to, now)?
        .into_iter()
        .filter(|deadline| !shown.hidden_spaces.contains(&deadline.event.space_id))
    {
        if let Some((_, entries)) = days.iter_mut().find(|(day, _)| *day == deadline.date) {
            // Among the day's all-day events, whatever time it closes at.
            let place = event_place(&deadline.event.title, &deadline.event.id, None);
            entries.push((
                place,
                Entry::Deadline {
                    event: deadline.event,
                    time: deadline.time.map(dates::format_time),
                    past: deadline.past,
                },
            ));
        }
    }

    for seen in feeds::between(conn, from, to, now)?
        .into_iter()
        .filter(|seen| !shown.hidden_spaces.contains(&seen.event.space_id))
    {
        let event = seen.event;
        spread(&mut days, &seen.place, &event.title, &event.id, |on| {
            Entry::External {
                event: event.clone(),
                day: on.day,
                days: on.days,
                starts: on.starts,
                ends: on.ends,
                lane: None,
            }
        });
    }

    Ok(in_order(days))
}

/// Puts each task on the days it belongs to: its due day, the day set to
/// work on it, today while it is carried, or each of its days if it repeats.
fn put_tasks(
    days: &mut [(Date, Vec<(Place, Entry)>)],
    tasks: &[tasks::Seen],
    shown: &Shown<'_>,
    from: Date,
    to: Date,
    now: &Now,
) {
    let today = now.today();
    for seen in tasks {
        if seen.task.repeat.is_some() {
            for each in seen.occurrences(from, to, now) {
                let (date, time) = each.local;
                let mut task = seen.task.clone();
                task.completed = each.done;
                task.overdue = !each.done && date < today;
                if let Some((_, entries)) = days.iter_mut().find(|(day, _)| *day == date) {
                    entries.push((
                        task_place(seen, time),
                        Entry::Task {
                            task,
                            planned: true,
                            occurrence: Some(each.day.to_string()),
                            working: false,
                        },
                    ));
                }
            }
            continue;
        }
        // Due at a CFP deadline, the deadline has a marker of its own on
        // its day and the task is not put there.
        let at_cfp = seen.task.due_at_cfp;
        let due = seen.local.map(|(date, _)| date);
        let work = seen.work.map(|(date, _)| date);
        let mut put = |date: Date, place: Place, planned: bool, working: bool| {
            if let Some((_, entries)) = days.iter_mut().find(|(day, _)| *day == date) {
                let task = seen.task.clone();
                entries.push((
                    place,
                    Entry::Task {
                        task,
                        planned,
                        occurrence: None,
                        working,
                    },
                ));
            }
        };
        if seen.task.completed {
            // Done, a task sits on the day it was done and nowhere else,
            // whenever it was due or meant to be worked on.
            if let Some(done) = seen.completed_on {
                put(done, task_place(seen, None), false, false);
            }
            continue;
        }
        if let Some((date, time)) = seen.work {
            put(date, task_place(seen, time), true, false);
        }
        if let Some((date, time)) = seen.local
            && Some(date) != work
            && !at_cfp
        {
            put(date, task_place(seen, time), false, false);
        }
        // The nearer of its days decides where it sorts among those carried.
        let Some(nearest) = due.into_iter().chain(work).min() else {
            continue;
        };
        let due_today = due == Some(today) && !at_cfp;
        if !due_today && work != Some(today) && carried(seen, today, shown.lead_days) {
            let place = Place {
                group: WORKING_TASKS,
                time: None,
                // Nearest deadline first; overdue ones before those.
                rank: i64::from(dates::days_between(today, due.unwrap_or(nearest))),
                position: seen.position,
                tie: seen.task.id.clone(),
            };
            put(today, place, false, true);
        }
    }
}

/// Puts each day's entries in the order they are shown, with the events of
/// several days in their lanes.
fn in_order(mut days: Vec<(Date, Vec<(Place, Entry)>)>) -> Vec<Day> {
    for week in days.chunks_mut(WEEK) {
        assign_lanes(week);
    }
    days.into_iter()
        .map(|(date, mut entries)| {
            // What is still ahead comes before what is settled.
            entries.sort_by(|(a, one), (b, other)| (settled(one), a).cmp(&(settled(other), b)));
            Day {
                date: date.to_string(),
                entries: entries.into_iter().map(|(_, entry)| entry).collect(),
            }
        })
        .collect()
}

/// Whether an entry is behind the user: a task done, or an event that is
/// over. These are shown crossed out, below everything still ahead. An event
/// of several days stays in its lane, so its days keep lining up.
fn settled(entry: &Entry) -> bool {
    match entry {
        Entry::Task { task, .. } => task.completed,
        Entry::Event { event, lane, .. } => event.past && lane.is_none(),
        Entry::Deadline { past, .. } => *past,
        Entry::External { event, lane, .. } => event.past && lane.is_none(),
    }
}

/// Whether an open task of another day also sits on today: from the day
/// work on it starts until it is done, however far past its deadline that
/// gets, and one whose day to work on it has passed.
fn carried(seen: &tasks::Seen, today: Date, lead_days: u32) -> bool {
    let started = seen
        .local
        .is_some_and(|(due, _)| due < today || work_starts(seen, due, lead_days) <= today);
    started || seen.work.is_some_and(|(day, _)| day < today)
}

/// Gives each event of several days a lane for the days of one week: the
/// lowest that is free on all of its days there. Those that start earlier
/// choose first, then the longer, then by title.
fn assign_lanes(week: &mut [(Date, Vec<(Place, Entry)>)]) {
    /// An event of several days and the days of the week it is on.
    struct Run {
        id: String,
        title: String,
        on: Vec<usize>,
    }

    let mut runs: Vec<Run> = Vec::new();
    for (index, (_, entries)) in week.iter().enumerate() {
        for (_, entry) in entries {
            let Some((id, title)) = several_days(entry) else {
                continue;
            };
            match runs.iter_mut().find(|run| run.id == id) {
                Some(run) => run.on.push(index),
                None => runs.push(Run {
                    id: id.to_string(),
                    title: title.to_lowercase(),
                    on: vec![index],
                }),
            }
        }
    }
    runs.sort_by(|a, b| {
        (a.on.first(), b.on.len(), &a.title, &a.id).cmp(&(
            b.on.first(),
            a.on.len(),
            &b.title,
            &b.id,
        ))
    });

    // For each lane, the days of the week on which it is taken.
    let mut taken: Vec<[bool; WEEK]> = Vec::new();
    for run in &runs {
        let free = |lane: &[bool; WEEK]| {
            run.on
                .iter()
                .all(|day| !lane.get(*day).copied().unwrap_or(true))
        };
        let lane = taken.iter().position(free).unwrap_or_else(|| {
            taken.push([false; WEEK]);
            taken.len() - 1
        });
        if let Some(days) = taken.get_mut(lane) {
            for day in &run.on {
                if let Some(slot) = days.get_mut(*day) {
                    *slot = true;
                }
            }
        }
        let lane = u32::try_from(lane).unwrap_or(u32::MAX);
        for (_, entries) in week.iter_mut() {
            for (place, entry) in entries {
                if several_days(entry).is_some_and(|(id, _)| id == run.id) {
                    set_lane(entry, lane);
                    *place = Place {
                        group: LANES,
                        time: None,
                        rank: i64::from(lane),
                        position: 0,
                        tie: run.id.clone(),
                    };
                }
            }
        }
    }
}

/// The id and title of an entry that is one day of a longer event.
fn several_days(entry: &Entry) -> Option<(&str, &str)> {
    match entry {
        Entry::Event { event, days, .. } if *days > 1 => Some((&event.id, &event.title)),
        Entry::External { event, days, .. } if *days > 1 => Some((&event.id, &event.title)),
        _ => None,
    }
}

fn set_lane(entry: &mut Entry, to: u32) {
    if let Entry::Event { lane, .. } | Entry::External { lane, .. } = entry {
        *lane = Some(to);
    }
}

/// The day work on a task starts: its own start date, or `lead_days` before
/// the day it is due.
fn work_starts(seen: &tasks::Seen, due: Date, lead_days: u32) -> Date {
    seen.task
        .start_date
        .as_deref()
        .and_then(|date| dates::parse_date(date).ok())
        .unwrap_or_else(|| dates::add_days(due, -i32::try_from(lead_days).unwrap_or(0)))
}

/// Where a task sorts on a day it is on at `time`, or with no time.
fn task_place(seen: &tasks::Seen, time: Option<Time>) -> Place {
    match time {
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
