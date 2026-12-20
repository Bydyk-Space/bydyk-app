//! Tasks.
//!
//! Reads return [`Task`], which carries both what was entered and what the
//! user should see right now (the due date in their zone, whether it is
//! overdue). Writes go through [`Writer`] one changed field at a time.
//!
//! A task can repeat: it is then worked on anew on each day from the day set
//! to work on it, every day, on weekdays or once a week, up to its due date
//! if it has one. Such a task is never completed for good: each of its days is ticked
//! off on its own, in a row of `task_days`.
//!
//! A task can be linked to one event. It stays an ordinary task; the link
//! only means it is listed with the event and deleted along with it.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::{Date, Time, Weekday};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::{self, Due, LocalDue, Now};
use crate::error::{Error, Result};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::order::{self, Placed};
use crate::{events, reminders, spaces, tags, text, trash};

const TABLE: &str = "tasks";
const DAYS_TABLE: &str = "task_days";
const MAX_TITLE_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 100_000;
const COLUMNS: &str = concat!(
    "t.id, t.space_id, t.title, t.notes, t.due_date, t.due_time, t.due_zone,
     t.start_date, t.completed_at, t.position,
     CASE WHEN t.space_id = '00000000-0000-7000-8000-000000000001' THEN -1
          ELSE coalesce(s.position, 0) END,
     t.event_id, e.title, t.reminders, t.due_at_cfp,
     t.work_date, t.work_time, t.work_zone, t.repeat, ",
    tags::column!("t.id")
);
// A link to an event that has been deleted reads as no link.
const FROM: &str = "FROM tasks t
     LEFT JOIN spaces s ON s.id = t.space_id
     LEFT JOIN events e ON e.id = t.event_id AND e.deleted_at IS NULL";

/// On which days a repeating task is worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    /// Every day.
    Daily,
    /// Monday to Friday.
    Weekdays,
    /// Once a week, on the weekday of the first day.
    Weekly,
}

impl Repeat {
    fn as_str(self) -> &'static str {
        match self {
            Repeat::Daily => "daily",
            Repeat::Weekdays => "weekdays",
            Repeat::Weekly => "weekly",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "daily" => Some(Repeat::Daily),
            "weekdays" => Some(Repeat::Weekdays),
            "weekly" => Some(Repeat::Weekly),
            _ => None,
        }
    }

    /// Whether a task that first repeats on `first` is worked on on `day`.
    fn covers(self, first: Date, day: Date) -> bool {
        match self {
            Repeat::Daily => true,
            Repeat::Weekdays => !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday),
            Repeat::Weekly => day.weekday() == first.weekday(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "separate facts about a task that the screens show one by one, not states of one thing"
)]
pub struct Task {
    pub id: String,
    /// The space it was added to. A task stays in its space.
    pub space_id: String,
    /// The ids of its tags, in the order of the space's tags. At least one,
    /// except on a task that has only half arrived from another device.
    pub tags: Vec<String>,
    pub title: String,
    /// Plain text.
    pub notes: String,
    /// When the task is due, as it was entered.
    pub due: Option<Due>,
    /// The due date in the user's current time zone.
    pub local_due: Option<LocalDue>,
    /// `YYYY-MM-DD`: the day work on the task starts. From then until it is
    /// done it shows on today in the calendar. Without one, work starts a
    /// set number of days before the deadline (see `Settings::lead_days`).
    pub start_date: Option<String>,
    /// When the user means to work on it, as it was entered: a day, with or
    /// without a time. Apart from the due date and the start date.
    pub work: Option<Due>,
    /// That day and time in the user's current time zone.
    pub local_work: Option<LocalDue>,
    /// Set for a task that repeats from the day in `work`, at that time;
    /// `due`, if set, is then its last day.
    pub repeat: Option<Repeat>,
    /// Done. For a repeating task: done on the latest of its days so far;
    /// in the calendar, done on the day it is shown on.
    pub completed: bool,
    /// Open and past its due date or time. For a repeating task in the
    /// calendar: not done on a day that has passed.
    pub overdue: bool,
    /// Open and not yet at its start date.
    pub deferred: bool,
    /// The event this task belongs to, if any.
    pub event_id: Option<String>,
    pub event_title: Option<String>,
    /// Minutes before the time to work on it, or without one before it is
    /// due, that a reminder is given; longest first.
    pub reminders: Vec<u32>,
    /// It is due at the CFP deadline of the conference it belongs to; `due`
    /// is that deadline and moves with it.
    pub due_at_cfp: bool,
}

/// What is needed to add a task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    /// Defaults to the Inbox.
    pub space_id: Option<String>,
    /// Tags of that space. Left empty, the task gets the space's first tag.
    pub tags: Vec<String>,
    pub due: Option<Due>,
    /// `YYYY-MM-DD`: the day work on the task starts. From then until it is
    /// done it shows on today in the calendar. Without one, work starts a
    /// set number of days before the deadline (see `Settings::lead_days`).
    pub start_date: Option<String>,
    /// When the user means to work on it.
    pub work: Option<Due>,
    /// Repeat from the day in `work`; needs one.
    pub repeat: Option<Repeat>,
    /// Plain text.
    pub notes: Option<String>,
    /// The event this task belongs to.
    pub event_id: Option<String>,
    /// Minutes before the time to work on it, or without one before it is
    /// due, that a reminder is given.
    pub reminders: Vec<u32>,
    /// Make it due at the CFP deadline of the conference it belongs to;
    /// `due` is then not used.
    pub due_at_cfp: bool,
}

/// Everything the task editor can change. The whole form is sent; only the
/// fields that differ from what is stored are written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TaskEdit {
    pub title: String,
    pub notes: String,
    /// Tags of the task's space; at least one.
    pub tags: Vec<String>,
    pub due: Option<Due>,
    pub start_date: Option<String>,
    /// When the user means to work on it.
    pub work: Option<Due>,
    /// Repeat from the day in `work`; needs one.
    pub repeat: Option<Repeat>,
    pub event_id: Option<String>,
    pub reminders: Vec<u32>,
    /// Make it due at the CFP deadline of the conference it belongs to;
    /// `due` is then not used.
    pub due_at_cfp: bool,
}

/// A task as stored, plus what is needed to sort it.
struct Stored {
    id: String,
    space_id: String,
    tags: Vec<String>,
    title: String,
    notes: String,
    due: Option<Due>,
    start_date: Option<String>,
    work: Option<Due>,
    repeat: Option<Repeat>,
    /// The days a repeating task was done on.
    done_on: BTreeSet<Date>,
    completed: bool,
    /// When it was completed, in milliseconds since the Unix epoch.
    completed_at: Option<i64>,
    position: i64,
    /// The Inbox sorts first, then spaces in their manual order.
    space_rank: i64,
    /// As stored, whether or not that event still exists.
    event_id: Option<String>,
    /// Set only while the linked event exists.
    event_title: Option<String>,
    reminders: Vec<u32>,
    /// As stored, whether or not the event still exists.
    due_at_cfp: bool,
}

/// A stored task resolved against the current moment.
pub(crate) struct Seen {
    pub(crate) task: Task,
    /// The due date and time in the user's zone.
    pub(crate) local: Option<(Date, Option<Time>)>,
    /// The day and time to work on it in the user's zone.
    pub(crate) work: Option<(Date, Option<Time>)>,
    /// The days a repeating task was done on.
    done_on: BTreeSet<Date>,
    /// The day it was completed, in the user's zone.
    pub(crate) completed_on: Option<Date>,
    /// The Inbox sorts first, then spaces in their manual order.
    pub(crate) space_rank: i64,
    pub(crate) position: i64,
}

// ---------------------------------------------------------------- reading

pub fn get(conn: &Connection, id: &str, now: &Now) -> Result<Task> {
    Ok(see(load(conn, id)?, now).task)
}

/// The tasks of one space in manual order, open ones before completed ones.
pub fn in_space(
    conn: &Connection,
    space_id: &str,
    include_completed: bool,
    now: &Now,
) -> Result<Vec<Task>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.space_id = ?1 AND t.deleted_at IS NULL
            AND (?2 OR t.completed_at IS NULL)
          ORDER BY t.completed_at IS NOT NULL, t.position, t.id"
    );
    Ok(select(conn, &sql, params![space_id, include_completed])?
        .into_iter()
        .map(|task| see(task, now).task)
        // A repeating task done for today is stored like an open one.
        .filter(|task| include_completed || !task.completed)
        .collect())
}

/// The tasks linked to an event: open ones first, each group by due date
/// (undated last) and then in the order they were added.
pub fn for_event(conn: &Connection, event_id: &str, now: &Now) -> Result<Vec<Task>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.event_id = ?1 AND t.deleted_at IS NULL
          ORDER BY t.completed_at IS NOT NULL, t.due_date IS NULL, t.due_date, t.due_time, t.id"
    );
    Ok(select(conn, &sql, params![event_id])?
        .into_iter()
        .map(|task| see(task, now).task)
        .collect())
}

/// Every live task with a due date or a time to work on it, resolved for
/// the user's zone, in no particular order. Completed tasks are left out unless asked for.
pub(crate) fn dated(conn: &Connection, include_completed: bool, now: &Now) -> Result<Vec<Seen>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.deleted_at IS NULL
            AND (t.due_date IS NOT NULL OR t.work_date IS NOT NULL)
            AND (?1 OR t.completed_at IS NULL)"
    );
    Ok(select(conn, &sql, params![include_completed])?
        .into_iter()
        .map(|task| see(task, now))
        .collect())
}

/// The ids of the live tasks linked to an event.
pub(crate) fn linked_ids(conn: &Connection, event_id: &str) -> Result<Vec<String>> {
    ids(
        conn,
        "SELECT id FROM tasks WHERE event_id = ?1 AND deleted_at IS NULL",
        event_id,
    )
}

/// The ids of the tasks that were deleted in the action `deletion_id`.
pub(crate) fn deleted_together(conn: &Connection, deletion_id: &str) -> Result<Vec<String>> {
    ids(
        conn,
        "SELECT id FROM tasks
          WHERE deletion_id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
        deletion_id,
    )
}

fn ids(conn: &Connection, sql: &str, parameter: &str) -> Result<Vec<String>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement
        .query_map([parameter], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn see(stored: Stored, now: &Now) -> Seen {
    let local = stored.due.as_ref().and_then(|due| in_zone(due, now));
    let work = stored.work.as_ref().and_then(|work| in_zone(work, now));
    let today = now.today();
    let repeating = stored.repeat.is_some() && stored.work.is_some();
    let completed = match (stored.repeat, &stored.work) {
        // A repeating task is done when the latest of its days so far is.
        (Some(repeat), Some(work)) => {
            let last = local.map_or(today, |(last, _)| last.min(today));
            latest_day(repeat, work, last).is_some_and(|day| stored.done_on.contains(&day))
        }
        _ => stored.completed,
    };
    let open = !completed;
    let overdue = !repeating
        && open
        && local.is_some_and(|(date, time)| match time {
            Some(time) => date.to_datetime(time) < now.civil(),
            None => date < now.today(),
        });
    let deferred = !repeating
        && open
        && stored
            .start_date
            .as_deref()
            .and_then(|date| dates::parse_date(date).ok())
            .is_some_and(|start| start > now.today());

    let completed_on = stored
        .completed_at
        .and_then(|millis| Timestamp::from_millisecond(millis).ok())
        .map(|moment| moment.to_zoned_datetime(now.zone().clone()).date());

    Seen {
        task: Task {
            id: stored.id,
            space_id: stored.space_id,
            tags: stored.tags,
            title: stored.title,
            notes: stored.notes,
            local_due: local.map(local_due),
            due: stored.due,
            start_date: stored.start_date,
            local_work: work.map(local_due),
            work: stored.work,
            repeat: stored.repeat.filter(|_| repeating),
            completed,
            overdue,
            deferred,
            event_id: stored.event_id.filter(|_| stored.event_title.is_some()),
            reminders: stored.reminders,
            due_at_cfp: stored.due_at_cfp && stored.event_title.is_some(),
            event_title: stored.event_title,
        },
        local,
        work,
        done_on: stored.done_on,
        completed_on,
        space_rank: stored.space_rank,
        position: stored.position,
    }
}

/// One day of a repeating task.
pub(crate) struct Occurrence {
    /// The day as the task counts them: the one to tick off.
    pub(crate) day: Date,
    /// That day and the time to work in the user's zone.
    pub(crate) local: (Date, Option<Time>),
    pub(crate) done: bool,
}

impl Seen {
    /// The days of a repeating task that fall on `from..=to` in the user's
    /// zone, in order: from the day set to work on it up to its due date,
    /// if it has one. Empty for a task that does not repeat.
    pub(crate) fn occurrences(&self, from: Date, to: Date, now: &Now) -> Vec<Occurrence> {
        let (Some(repeat), Some(work)) = (self.task.repeat, &self.task.work) else {
            return Vec::new();
        };
        let Ok(first) = dates::parse_date(&work.date) else {
            return Vec::new();
        };
        let last = self.local.map(|(last, _)| last);
        // A time pinned to another zone can fall on the day before or after
        // here, so look a day beyond both ends.
        let mut day = first.max(dates::add_days(from, -1));
        let end = last.map_or(dates::add_days(to, 1), |last| {
            last.min(dates::add_days(to, 1))
        });
        let mut found = Vec::new();
        while day <= end {
            let when = Due {
                date: day.to_string(),
                ..work.clone()
            };
            if repeat.covers(first, day)
                && let Some(local) = in_zone(&when, now)
                && local.0 >= from
                && local.0 <= to
            {
                found.push(Occurrence {
                    day,
                    local,
                    done: self.done_on.contains(&day),
                });
            }
            let next = dates::add_days(day, 1);
            if next == day {
                break;
            }
            day = next;
        }
        found
    }
}

/// A date and time as entered, for someone in the user's zone. One that
/// cannot be resolved (say, a zone this system does not know) falls back to
/// the date and time as entered, so the task still shows.
fn in_zone(when: &Due, now: &Now) -> Option<(Date, Option<Time>)> {
    when.resolve(now.zone()).ok().or_else(|| {
        let date = dates::parse_date(&when.date).ok()?;
        let time = when.time.as_deref().and_then(|t| dates::parse_time(t).ok());
        Some((date, time))
    })
}

fn local_due((date, time): (Date, Option<Time>)) -> LocalDue {
    LocalDue {
        date: date.to_string(),
        time: time.map(dates::format_time),
    }
}

fn load(conn: &Connection, id: &str) -> Result<Stored> {
    let sql = format!("SELECT {COLUMNS} {FROM} WHERE t.id = ?1 AND t.deleted_at IS NULL");
    select(conn, &sql, params![id])?
        .pop()
        .ok_or(Error::NotFound("task"))
}

/// Runs a query for [`COLUMNS`] and gives each repeating task its days done.
fn select(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Stored>> {
    let mut statement = conn.prepare(sql)?;
    let mut tasks = statement
        .query_map(params, stored)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut days = conn.prepare("SELECT day FROM task_days WHERE task_id = ?1 AND done = 1")?;
    for task in tasks.iter_mut().filter(|task| task.repeat.is_some()) {
        task.done_on = days
            .query_map([&task.id], |row| row.get::<_, Option<String>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .filter_map(|day| dates::parse_date(&day).ok())
            .collect();
    }
    Ok(tasks)
}

/// The latest day a repeating task is worked on that is not after `until`.
fn latest_day(repeat: Repeat, work: &Due, until: Date) -> Option<Date> {
    let first = dates::parse_date(&work.date).ok()?;
    // No rule leaves more than six days between two of its days.
    (0..7)
        .map(|back| dates::add_days(until, -back))
        .find(|day| repeat.covers(first, *day))
        .filter(|day| *day >= first)
}

fn stored(row: &Row<'_>) -> rusqlite::Result<Stored> {
    let due_date: Option<String> = row.get(4)?;
    let completed_at: Option<i64> = row.get(8)?;
    let work_date: Option<String> = row.get(15)?;
    Ok(Stored {
        id: row.get(0)?,
        space_id: row.get(1)?,
        tags: tags::decode(row.get(19)?),
        title: row.get(2)?,
        notes: row.get(3)?,
        due: match due_date {
            Some(date) => Some(Due {
                date,
                time: row.get(5)?,
                zone: row.get(6)?,
            }),
            None => None,
        },
        start_date: row.get(7)?,
        work: match work_date {
            Some(date) => Some(Due {
                date,
                time: row.get(16)?,
                zone: row.get(17)?,
            }),
            None => None,
        },
        repeat: row
            .get::<_, Option<String>>(18)?
            .and_then(|text| Repeat::parse(&text)),
        done_on: BTreeSet::new(),
        completed: completed_at.is_some(),
        completed_at,
        position: row.get(9)?,
        space_rank: row.get(10)?,
        event_id: row.get(11)?,
        event_title: row.get(12)?,
        reminders: reminders::decode(&row.get::<_, String>(13)?),
        due_at_cfp: row.get(14)?,
    })
}

// ---------------------------------------------------------------- writing

/// Adds a task at the end of its space. Returns its id.
pub(crate) fn create(writer: &mut Writer<'_>, new: &NewTask, now: &Now) -> Result<String> {
    let title = clean_title(&new.title)?;
    let space_id = new.space_id.as_deref().unwrap_or(INBOX_SPACE_ID);
    spaces::require_live(writer.tx(), space_id)?;
    if let Some(due) = &new.due {
        due.validate()?;
    }
    if let Some(start) = &new.start_date {
        dates::parse_date(start)?;
    }
    if let Some(work) = &new.work {
        work.validate()?;
    }
    check_repeat(new.repeat, new.work.as_ref())?;
    let notes = new.notes.as_deref().unwrap_or_default();
    check_notes(notes)?;
    if let Some(event_id) = &new.event_id {
        events::require_live(writer.tx(), event_id)?;
    }
    let reminders = reminders::clean(&new.reminders)?;
    let cfp = if new.due_at_cfp {
        Some(cfp_of(writer.tx(), new.event_id.as_deref())?)
    } else {
        None
    };
    let due = cfp.as_ref().or(new.due.as_ref());

    let id = new_id();
    let mut fields = vec![
        ("space_id", json!(space_id)),
        ("title", json!(title)),
        ("position", json!(next_position(writer.tx(), space_id)?)),
        ("created_at", json!(now.millis())),
    ];
    fields.extend(due_fields(due));
    if new.due_at_cfp {
        fields.push(("due_at_cfp", json!(1)));
    }
    // Empty values are the column defaults; writing them would only add noise to the log.
    if let Some(start) = &new.start_date {
        fields.push(("start_date", json!(start)));
    }
    if new.work.is_some() {
        fields.extend(work_fields(new.work.as_ref()));
    }
    if let Some(repeat) = new.repeat {
        fields.push(("repeat", json!(repeat.as_str())));
    }
    if !notes.is_empty() {
        fields.push(("notes", json!(notes)));
    }
    if let Some(event_id) = &new.event_id {
        fields.push(("event_id", json!(event_id)));
    }
    if !reminders.is_empty() {
        fields.push(("reminders", json!(reminders::encode(&reminders))));
    }
    writer.set(TABLE, &id, &fields)?;
    tags::start(writer, &id, space_id, &new.tags)?;
    Ok(id)
}

/// Applies the editor's form, writing only the fields that changed.
pub(crate) fn update(writer: &mut Writer<'_>, id: &str, edit: &TaskEdit) -> Result<()> {
    let current = load(writer.tx(), id)?;
    let title = clean_title(&edit.title)?;
    check_notes(&edit.notes)?;
    if let Some(due) = &edit.due {
        due.validate()?;
    }
    if let Some(start) = &edit.start_date {
        dates::parse_date(start)?;
    }
    if let Some(work) = &edit.work {
        work.validate()?;
    }
    check_repeat(edit.repeat, edit.work.as_ref())?;

    let mut fields: Vec<(&str, Json)> = Vec::new();
    if title != current.title {
        fields.push(("title", json!(title)));
    }
    if edit.notes != current.notes {
        fields.push(("notes", json!(edit.notes)));
    }
    if edit.tags != current.tags {
        tags::set(writer, id, &current.space_id, &edit.tags)?;
    }
    // Due at the CFP deadline, the task takes the conference's, whatever the
    // form says.
    let cfp = if edit.due_at_cfp {
        Some(cfp_of(writer.tx(), edit.event_id.as_deref())?)
    } else {
        None
    };
    let due = cfp.as_ref().or(edit.due.as_ref());
    if edit.due_at_cfp != current.due_at_cfp {
        fields.push(("due_at_cfp", json!(i32::from(edit.due_at_cfp))));
    }
    if due != current.due.as_ref() {
        let before = due_fields(current.due.as_ref());
        fields.extend(
            due_fields(due)
                .into_iter()
                .zip(before)
                .filter(|(after, before)| after != before)
                .map(|(after, _)| after),
        );
    }
    if edit.start_date != current.start_date {
        fields.push(("start_date", json!(edit.start_date)));
    }
    if edit.work != current.work {
        let before = work_fields(current.work.as_ref());
        fields.extend(
            work_fields(edit.work.as_ref())
                .into_iter()
                .zip(before)
                .filter(|(after, before)| after != before)
                .map(|(after, _)| after),
        );
    }
    if edit.repeat != current.repeat {
        fields.push(("repeat", json!(edit.repeat.map(Repeat::as_str))));
        // A task that starts to repeat is open again.
        if edit.repeat.is_some() && current.completed {
            fields.push(("completed_at", Json::Null));
        }
    }
    // Compared with what is stored, so saving also clears a link to an event
    // that no longer exists.
    if edit.event_id != current.event_id {
        if let Some(event_id) = &edit.event_id {
            events::require_live(writer.tx(), event_id)?;
        }
        fields.push(("event_id", json!(edit.event_id)));
    }
    let reminders = reminders::clean(&edit.reminders)?;
    if reminders != current.reminders {
        fields.push(("reminders", json!(reminders::encode(&reminders))));
    }
    writer.set(TABLE, id, &fields)
}

/// Marks a task done or not done. For a repeating task that is for one of
/// its days alone, `day` (`YYYY-MM-DD`) or today.
pub(crate) fn set_completed(
    writer: &mut Writer<'_>,
    id: &str,
    completed: bool,
    day: Option<&str>,
    now: &Now,
) -> Result<()> {
    let current = load(writer.tx(), id)?;
    if current.repeat.is_some() {
        let day = day.map_or(Ok(now.today()), dates::parse_date)?;
        if current.done_on.contains(&day) == completed {
            return Ok(());
        }
        // One row per task and day, with an id every device arrives at.
        let row = format!("{id}:{day}");
        let known: bool = writer.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM task_days WHERE id = ?1)",
            params![row],
            |row| row.get(0),
        )?;
        let mut fields = Vec::new();
        if !known {
            fields.push(("task_id", json!(id)));
            fields.push(("day", json!(day.to_string())));
        }
        fields.push(("done", json!(i32::from(completed))));
        return writer.set(DAYS_TABLE, &row, &fields);
    }
    if current.completed == completed {
        return Ok(());
    }
    let value = if completed {
        json!(now.millis())
    } else {
        Json::Null
    };
    writer.set(TABLE, id, &[("completed_at", value)])
}

/// Moves a task to another day, keeping its time and zone. `None` clears the due date.
pub(crate) fn reschedule(writer: &mut Writer<'_>, id: &str, date: Option<&str>) -> Result<()> {
    let current = load(writer.tx(), id)?;
    // Given a day of its own, a task no longer follows the CFP deadline.
    if current.due_at_cfp && current.due.as_ref().map(|due| due.date.as_str()) != date {
        writer.set(TABLE, id, &[("due_at_cfp", json!(0))])?;
    }
    match date {
        Some(date) if current.due.as_ref().is_some_and(|due| due.date == date) => Ok(()),
        Some(date) => {
            dates::parse_date(date)?;
            writer.set(TABLE, id, &[("due_date", json!(date))])
        }
        None if current.due.is_some() => writer.set(TABLE, id, &due_fields(None)),
        None => Ok(()),
    }
}

/// Moves the time to work on a task to another day, keeping the time and
/// zone. A task without one gets that day, with no time.
pub(crate) fn replan(writer: &mut Writer<'_>, id: &str, date: &str) -> Result<()> {
    let current = load(writer.tx(), id)?;
    if current.work.as_ref().is_some_and(|work| work.date == date) {
        return Ok(());
    }
    dates::parse_date(date)?;
    writer.set(TABLE, id, &[("work_date", json!(date))])
}

/// Moves a task to sit just before `before` in its space, or to the end.
pub(crate) fn move_before(writer: &mut Writer<'_>, id: &str, before: Option<&str>) -> Result<()> {
    let current = load(writer.tx(), id)?;
    let rows = placed(writer.tx(), &current.space_id)?;
    order::move_before(writer, TABLE, rows, id, before)
}

pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<()> {
    load(writer.tx(), id)?;
    writer.set(TABLE, id, &trash::deleted(now, &new_id()))
}

/// Undoes [`delete`]. A task whose space has since been deleted returns to
/// the Inbox, and one whose event has been deleted comes back without it.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let (space_id, event_id): (String, Option<String>) = writer
        .tx()
        .query_row(
            "SELECT space_id, event_id FROM tasks
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(Error::NotFound("task"))?;
    if let Some(event_id) = event_id
        && !events::is_live(writer.tx(), &event_id)?
    {
        writer.set(TABLE, id, &[("event_id", Json::Null)])?;
    }
    let space_id = if spaces::is_live(writer.tx(), &space_id)? {
        space_id
    } else {
        INBOX_SPACE_ID.to_string()
    };
    let position = next_position(writer.tx(), &space_id)?;
    writer.set(
        TABLE,
        id,
        &[
            ("deleted_at", Json::Null),
            ("deletion_id", Json::Null),
            ("space_id", json!(space_id)),
            ("position", json!(position)),
        ],
    )?;
    tags::fit(writer, id, &space_id)
}

/// The CFP deadline a task is to be due at: that of the event it belongs to.
fn cfp_of(conn: &Connection, event_id: Option<&str>) -> Result<Due> {
    let Some(event_id) = event_id else {
        return Err(Error::Invalid(
            "only a task that belongs to a conference can be due at its CFP deadline".into(),
        ));
    };
    events::cfp(conn, event_id)?
        .ok_or_else(|| Error::Invalid("that event has no CFP deadline".into()))
}

/// After an event's CFP deadline changed: makes its tasks that are due at
/// the deadline due at the new one. With the deadline removed they keep the
/// date they had, as their own. Returns the ids of the tasks changed.
pub(crate) fn follow_cfp(
    writer: &mut Writer<'_>,
    event_id: &str,
    cfp: Option<&Due>,
) -> Result<Vec<String>> {
    let following = ids(
        writer.tx(),
        "SELECT id FROM tasks
          WHERE event_id = ?1 AND due_at_cfp = 1 AND deleted_at IS NULL
          ORDER BY id",
        event_id,
    )?;
    for id in &following {
        let Some(cfp) = cfp else {
            writer.set(TABLE, id, &[("due_at_cfp", json!(0))])?;
            continue;
        };
        let current = load(writer.tx(), id)?;
        let fields: Vec<_> = due_fields(Some(cfp))
            .into_iter()
            .zip(due_fields(current.due.as_ref()))
            .filter(|(after, before)| after != before)
            .map(|(after, _)| after)
            .collect();
        writer.set(TABLE, id, &fields)?;
    }
    Ok(following)
}

/// The three due columns for a due date, or for none.
fn due_fields(due: Option<&Due>) -> [(&'static str, Json); 3] {
    when_fields(["due_date", "due_time", "due_zone"], due)
}

/// The three columns for the time to work on a task, or for none.
fn work_fields(work: Option<&Due>) -> [(&'static str, Json); 3] {
    when_fields(["work_date", "work_time", "work_zone"], work)
}

fn when_fields(
    [date, time, zone]: [&'static str; 3],
    when: Option<&Due>,
) -> [(&'static str, Json); 3] {
    [
        (date, json!(when.map(|when| &when.date))),
        (time, json!(when.and_then(|when| when.time.as_ref()))),
        (zone, json!(when.and_then(|when| when.zone.as_ref()))),
    ]
}

fn next_position(conn: &Connection, space_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT coalesce(max(position), -1) + 1 FROM tasks
          WHERE space_id = ?1 AND deleted_at IS NULL",
        params![space_id],
        |row| row.get(0),
    )?)
}

/// The live tasks of a space in order, with their current positions.
fn placed(conn: &Connection, space_id: &str) -> Result<Vec<Placed>> {
    let mut statement = conn.prepare(
        "SELECT id, position FROM tasks
          WHERE space_id = ?1 AND deleted_at IS NULL
          ORDER BY position, id",
    )?;
    let rows = statement
        .query_map([space_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn check_repeat(repeat: Option<Repeat>, work: Option<&Due>) -> Result<()> {
    if repeat.is_some() && work.is_none() {
        return Err(Error::Invalid(
            "a task that repeats needs a day to work on it first".into(),
        ));
    }
    Ok(())
}

fn check_notes(notes: &str) -> Result<()> {
    text::limit(notes, MAX_NOTES_CHARS, "the notes are too long")
}

fn clean_title(title: &str) -> Result<String> {
    text::required(title, "a task", "title", MAX_TITLE_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestDb, now};

    const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

    #[test]
    fn the_inbox_id_in_the_query_matches_the_constant() {
        assert!(COLUMNS.contains(INBOX_SPACE_ID));
    }

    /// Sync merges per field, so an edit must not rewrite fields it did not change.
    #[test]
    fn an_edit_writes_only_the_fields_that_changed() {
        let mut db = TestDb::new();
        let now = now(NOW);
        let new = NewTask {
            title: "Draft".into(),
            space_id: None,
            due: Some(Due {
                date: "2026-12-20".into(),
                time: Some("17:00".into()),
                zone: None,
            }),
            ..NewTask::default()
        };
        let id = db.write(|w| create(w, &new, &now));
        let created = db.changed_columns(&id).len();

        let current = get(&db.conn, &id, &now).expect("task");
        let unchanged = TaskEdit {
            title: current.title.clone(),
            notes: current.notes.clone(),
            tags: current.tags.clone(),
            due: current.due.clone(),
            start_date: current.start_date.clone(),
            work: current.work.clone(),
            repeat: current.repeat,
            event_id: current.event_id.clone(),
            reminders: current.reminders.clone(),
            due_at_cfp: current.due_at_cfp,
        };
        db.write(|w| update(w, &id, &unchanged));
        assert_eq!(db.changed_columns(&id).len(), created, "nothing changed");

        // Changing only the time touches only the time column.
        let mut retimed = unchanged.clone();
        retimed.due = Some(Due {
            date: "2026-12-20".into(),
            time: Some("18:30".into()),
            zone: None,
        });
        db.write(|w| update(w, &id, &retimed));
        assert_eq!(db.changed_columns(&id)[created..], ["due_time"]);

        db.write(|w| set_completed(w, &id, true, None, &now));
        db.write(|w| set_completed(w, &id, true, None, &now));
        assert_eq!(
            db.changed_columns(&id)[created + 1..],
            ["completed_at"],
            "completing twice records one change"
        );
    }

    /// Numbered positions: a move rewrites the rows between the old and new
    /// place and leaves the rest alone.
    #[test]
    fn a_move_renumbers_only_the_rows_whose_position_changes() {
        let mut db = TestDb::new();
        let now = now(NOW);
        let ids: Vec<String> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|title| {
                let new = NewTask {
                    title: title.into(),
                    ..NewTask::default()
                };
                db.write(|w| create(w, &new, &now))
            })
            .collect();
        let before: Vec<usize> = ids.iter().map(|id| db.changed_columns(id).len()).collect();

        // d moves before c: only c and d swap numbers.
        db.write(|w| move_before(w, &ids[3], Some(&ids[2])));
        let after: Vec<usize> = ids.iter().map(|id| db.changed_columns(id).len()).collect();
        let written: Vec<usize> = after.iter().zip(&before).map(|(a, b)| a - b).collect();
        assert_eq!(written, [0, 0, 1, 1]);
    }
}
