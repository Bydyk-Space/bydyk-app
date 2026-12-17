//! Tasks.
//!
//! Reads return [`Task`], which carries both what was entered and what the
//! user should see right now (the due date in their zone, whether it is
//! overdue). Writes go through [`Writer`] one changed field at a time.
//!
//! A task can be linked to one event. It stays an ordinary task; the link
//! only means it is listed with the event and deleted along with it.

use jiff::Timestamp;
use jiff::civil::{Date, Time};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::{self, Due, LocalDue, Now};
use crate::error::{Error, Result};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::order::{self, Placed};
use crate::{events, spaces, text, trash};

const TABLE: &str = "tasks";
const MAX_TITLE_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 100_000;
const COLUMNS: &str = "t.id, t.space_id, t.title, t.notes, t.due_date, t.due_time, t.due_zone,
     t.start_date, t.completed_at, t.position,
     CASE WHEN t.space_id = '00000000-0000-7000-8000-000000000001' THEN -1
          ELSE coalesce(s.position, 0) END,
     t.event_id, e.title";
// A link to an event that has been deleted reads as no link.
const FROM: &str = "FROM tasks t
     LEFT JOIN spaces s ON s.id = t.space_id
     LEFT JOIN events e ON e.id = t.event_id AND e.deleted_at IS NULL";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub space_id: String,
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
    pub completed: bool,
    /// Open and past its due date or time.
    pub overdue: bool,
    /// Open and not yet at its start date.
    pub deferred: bool,
    /// The event this task belongs to, if any.
    pub event_id: Option<String>,
    pub event_title: Option<String>,
}

/// What is needed to add a task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    /// Defaults to the Inbox.
    pub space_id: Option<String>,
    pub due: Option<Due>,
    /// `YYYY-MM-DD`: the day work on the task starts. From then until it is
    /// done it shows on today in the calendar. Without one, work starts a
    /// set number of days before the deadline (see `Settings::lead_days`).
    pub start_date: Option<String>,
    /// Plain text.
    pub notes: Option<String>,
    /// The event this task belongs to.
    pub event_id: Option<String>,
}

/// Everything the task editor can change. The whole form is sent; only the
/// fields that differ from what is stored are written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TaskEdit {
    pub title: String,
    pub notes: String,
    pub space_id: String,
    pub due: Option<Due>,
    pub start_date: Option<String>,
    pub event_id: Option<String>,
}

/// A task as stored, plus what is needed to sort it.
struct Stored {
    id: String,
    space_id: String,
    title: String,
    notes: String,
    due: Option<Due>,
    start_date: Option<String>,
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
}

/// A stored task resolved against the current moment.
pub(crate) struct Seen {
    pub(crate) task: Task,
    /// The due date and time in the user's zone.
    pub(crate) local: Option<(Date, Option<Time>)>,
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
    let mut statement = conn.prepare(&sql)?;
    let tasks = statement
        .query_map(params![space_id, include_completed], stored)?
        .map(|row| row.map(|task| see(task, now).task))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tasks)
}

/// The tasks linked to an event: open ones first, each group by due date
/// (undated last) and then in the order they were added.
pub fn for_event(conn: &Connection, event_id: &str, now: &Now) -> Result<Vec<Task>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.event_id = ?1 AND t.deleted_at IS NULL
          ORDER BY t.completed_at IS NOT NULL, t.due_date IS NULL, t.due_date, t.due_time, t.id"
    );
    let mut statement = conn.prepare(&sql)?;
    let tasks = statement
        .query_map(params![event_id], stored)?
        .map(|row| row.map(|task| see(task, now).task))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tasks)
}

/// Every live task with a due date, resolved for the user's zone, in no
/// particular order. Completed tasks are left out unless asked for.
pub(crate) fn dated(conn: &Connection, include_completed: bool, now: &Now) -> Result<Vec<Seen>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.deleted_at IS NULL AND t.due_date IS NOT NULL
            AND (?1 OR t.completed_at IS NULL)"
    );
    let mut statement = conn.prepare(&sql)?;
    let seen = statement
        .query_map(params![include_completed], stored)?
        .map(|row| row.map(|task| see(task, now)))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(seen)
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
    // A due date that cannot be resolved (say, a zone this system does not
    // know) falls back to the date and time as entered, so the task still shows.
    let local = stored.due.as_ref().and_then(|due| {
        due.resolve(now.zone()).ok().or_else(|| {
            let date = dates::parse_date(&due.date).ok()?;
            let time = due.time.as_deref().and_then(|t| dates::parse_time(t).ok());
            Some((date, time))
        })
    });
    let open = !stored.completed;
    let overdue = open
        && local.is_some_and(|(date, time)| match time {
            Some(time) => date.to_datetime(time) < now.civil(),
            None => date < now.today(),
        });
    let deferred = open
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
            title: stored.title,
            notes: stored.notes,
            local_due: local.map(|(date, time)| LocalDue {
                date: date.to_string(),
                time: time.map(dates::format_time),
            }),
            due: stored.due,
            start_date: stored.start_date,
            completed: stored.completed,
            overdue,
            deferred,
            event_id: stored.event_id.filter(|_| stored.event_title.is_some()),
            event_title: stored.event_title,
        },
        local,
        completed_on,
        space_rank: stored.space_rank,
        position: stored.position,
    }
}

fn load(conn: &Connection, id: &str) -> Result<Stored> {
    let sql = format!("SELECT {COLUMNS} {FROM} WHERE t.id = ?1 AND t.deleted_at IS NULL");
    conn.query_row(&sql, params![id], stored)
        .optional()?
        .ok_or(Error::NotFound("task"))
}

fn stored(row: &Row<'_>) -> rusqlite::Result<Stored> {
    let due_date: Option<String> = row.get(4)?;
    let completed_at: Option<i64> = row.get(8)?;
    Ok(Stored {
        id: row.get(0)?,
        space_id: row.get(1)?,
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
        completed: completed_at.is_some(),
        completed_at,
        position: row.get(9)?,
        space_rank: row.get(10)?,
        event_id: row.get(11)?,
        event_title: row.get(12)?,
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
    let notes = new.notes.as_deref().unwrap_or_default();
    check_notes(notes)?;
    if let Some(event_id) = &new.event_id {
        events::require_live(writer.tx(), event_id)?;
    }

    let id = new_id();
    let mut fields = vec![
        ("space_id", json!(space_id)),
        ("title", json!(title)),
        ("position", json!(next_position(writer.tx(), space_id)?)),
        ("created_at", json!(now.millis())),
    ];
    fields.extend(due_fields(new.due.as_ref()));
    // Empty values are the column defaults; writing them would only add noise to the log.
    if let Some(start) = &new.start_date {
        fields.push(("start_date", json!(start)));
    }
    if !notes.is_empty() {
        fields.push(("notes", json!(notes)));
    }
    if let Some(event_id) = &new.event_id {
        fields.push(("event_id", json!(event_id)));
    }
    writer.set(TABLE, &id, &fields)?;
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

    let mut fields: Vec<(&str, Json)> = Vec::new();
    if title != current.title {
        fields.push(("title", json!(title)));
    }
    if edit.notes != current.notes {
        fields.push(("notes", json!(edit.notes)));
    }
    if edit.space_id != current.space_id {
        spaces::require_live(writer.tx(), &edit.space_id)?;
        fields.push(("space_id", json!(edit.space_id)));
        // A task that changes space joins the end of the new one.
        let position = next_position(writer.tx(), &edit.space_id)?;
        fields.push(("position", json!(position)));
    }
    if edit.due != current.due {
        let before = due_fields(current.due.as_ref());
        fields.extend(
            due_fields(edit.due.as_ref())
                .into_iter()
                .zip(before)
                .filter(|(after, before)| after != before)
                .map(|(after, _)| after),
        );
    }
    if edit.start_date != current.start_date {
        fields.push(("start_date", json!(edit.start_date)));
    }
    // Compared with what is stored, so saving also clears a link to an event
    // that no longer exists.
    if edit.event_id != current.event_id {
        if let Some(event_id) = &edit.event_id {
            events::require_live(writer.tx(), event_id)?;
        }
        fields.push(("event_id", json!(edit.event_id)));
    }
    writer.set(TABLE, id, &fields)
}

pub(crate) fn set_completed(
    writer: &mut Writer<'_>,
    id: &str,
    completed: bool,
    now: &Now,
) -> Result<()> {
    let current = load(writer.tx(), id)?;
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
    )
}

/// The three due columns for a due date, or for none.
fn due_fields(due: Option<&Due>) -> [(&'static str, Json); 3] {
    [
        ("due_date", json!(due.map(|due| &due.date))),
        ("due_time", json!(due.and_then(|due| due.time.as_ref()))),
        ("due_zone", json!(due.and_then(|due| due.zone.as_ref()))),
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
            space_id: current.space_id.clone(),
            due: current.due.clone(),
            start_date: current.start_date.clone(),
            event_id: current.event_id.clone(),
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

        db.write(|w| set_completed(w, &id, true, &now));
        db.write(|w| set_completed(w, &id, true, &now));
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
