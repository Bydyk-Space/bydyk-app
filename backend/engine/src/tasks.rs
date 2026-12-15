//! Tasks.
//!
//! Reads return [`Task`], which carries both what was entered and what the
//! user should see right now (the due date in their zone, whether it is
//! overdue). Writes go through [`Writer`] one changed field at a time.

use jiff::civil::{Date, Time};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::{self, Due, LocalDue, Now};
use crate::error::{Error, Result};
use crate::ids::{INBOX_SCOPE_ID, new_id};
use crate::order::{self, Placed};
use crate::scopes;

const TABLE: &str = "tasks";
const MAX_TITLE_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 100_000;
/// The upcoming list covers today and this many days after it.
const DAYS_AHEAD: i32 = 7;

const COLUMNS: &str = "t.id, t.scope_id, t.title, t.notes, t.due_date, t.due_time, t.due_zone,
     t.start_date, t.completed_at, t.position,
     CASE WHEN t.scope_id = '00000000-0000-7000-8000-000000000001' THEN -1
          ELSE coalesce(s.position, 0) END";
const FROM: &str = "FROM tasks t LEFT JOIN scopes s ON s.id = t.scope_id";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub scope_id: String,
    pub title: String,
    /// Plain text.
    pub notes: String,
    /// When the task is due, as it was entered.
    pub due: Option<Due>,
    /// The due date in the user's current time zone.
    pub local_due: Option<LocalDue>,
    /// `YYYY-MM-DD`. The task stays out of the upcoming list before this day.
    pub start_date: Option<String>,
    pub completed: bool,
    /// Open and past its due date or time.
    pub overdue: bool,
    /// Open and not yet at its start date.
    pub deferred: bool,
}

/// What is needed to add a task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    /// Defaults to the Inbox.
    pub scope_id: Option<String>,
    pub due: Option<Due>,
    /// `YYYY-MM-DD`. The task stays out of the upcoming list before this day.
    pub start_date: Option<String>,
    /// Plain text.
    pub notes: Option<String>,
}

/// Everything the task editor can change. The whole form is sent; only the
/// fields that differ from what is stored are written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TaskEdit {
    pub title: String,
    pub notes: String,
    pub scope_id: String,
    pub due: Option<Due>,
    pub start_date: Option<String>,
}

/// The rolling list: what is overdue, then today and the days after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    /// `YYYY-MM-DD` in the user's time zone.
    pub today: String,
    pub overdue: Vec<Task>,
    /// Today first. Days with nothing due are included, empty.
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub tasks: Vec<Task>,
}

/// A task as stored, plus what is needed to sort it.
struct Stored {
    id: String,
    scope_id: String,
    title: String,
    notes: String,
    due: Option<Due>,
    start_date: Option<String>,
    completed: bool,
    position: i64,
    /// The Inbox sorts first, then scopes in their manual order.
    scope_rank: i64,
}

/// A stored task resolved against the current moment.
struct Seen {
    task: Task,
    local: Option<(Date, Option<Time>)>,
    scope_rank: i64,
    position: i64,
}

// ---------------------------------------------------------------- reading

pub fn get(conn: &Connection, id: &str, now: &Now) -> Result<Task> {
    Ok(see(load(conn, id)?, now).task)
}

/// The tasks of one scope in manual order, open ones before completed ones.
pub fn in_scope(
    conn: &Connection,
    scope_id: &str,
    include_completed: bool,
    now: &Now,
) -> Result<Vec<Task>> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.scope_id = ?1 AND t.deleted_at IS NULL
            AND (?2 OR t.completed_at IS NULL)
          ORDER BY t.completed_at IS NOT NULL, t.position, t.id"
    );
    let mut statement = conn.prepare(&sql)?;
    let tasks = statement
        .query_map(params![scope_id, include_completed], stored)?
        .map(|row| row.map(|task| see(task, now).task))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tasks)
}

/// Open, dated tasks from the scopes that are switched on, grouped into
/// overdue and the coming days. Tasks before their start date are left out.
pub fn upcoming(conn: &Connection, hidden_scopes: &[String], now: &Now) -> Result<Upcoming> {
    let sql = format!(
        "SELECT {COLUMNS} {FROM}
          WHERE t.deleted_at IS NULL AND t.completed_at IS NULL AND t.due_date IS NOT NULL"
    );
    let mut statement = conn.prepare(&sql)?;
    let mut seen: Vec<Seen> = statement
        .query_map([], stored)?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|task| !hidden_scopes.contains(&task.scope_id))
        .map(|task| see(task, now))
        .filter(|seen| !seen.task.deferred)
        .collect();
    seen.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));

    let today = now.today();
    let mut overdue = Vec::new();
    let mut days: Vec<(Date, Vec<Task>)> = (0..=DAYS_AHEAD)
        .map(|offset| (dates::add_days(today, offset), Vec::new()))
        .collect();
    for item in seen {
        let Some((date, _)) = item.local else {
            continue;
        };
        if date < today {
            overdue.push(item.task);
        } else if let Some((_, tasks)) = days.iter_mut().find(|(day, _)| *day == date) {
            tasks.push(item.task);
        }
    }

    Ok(Upcoming {
        today: today.to_string(),
        overdue,
        days: days
            .into_iter()
            .map(|(date, tasks)| Day {
                date: date.to_string(),
                tasks,
            })
            .collect(),
    })
}

/// Order inside the list: by day, then tasks with a time in time order, then
/// tasks without one grouped by scope in their manual order.
fn sort_key(seen: &Seen) -> (Option<Date>, bool, Option<Time>, i64, i64, &str) {
    let (date, time) = match seen.local {
        Some((date, time)) => (Some(date), time),
        None => (None, None),
    };
    let scope_rank = if time.is_some() { 0 } else { seen.scope_rank };
    (
        date,
        time.is_none(),
        time,
        scope_rank,
        seen.position,
        &seen.task.id,
    )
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

    Seen {
        task: Task {
            id: stored.id,
            scope_id: stored.scope_id,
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
        },
        local,
        scope_rank: stored.scope_rank,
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
        scope_id: row.get(1)?,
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
        position: row.get(9)?,
        scope_rank: row.get(10)?,
    })
}

// ---------------------------------------------------------------- writing

/// Adds a task at the end of its scope. Returns its id.
pub(crate) fn create(writer: &mut Writer<'_>, new: &NewTask, now: &Now) -> Result<String> {
    let title = clean_title(&new.title)?;
    let scope_id = new.scope_id.as_deref().unwrap_or(INBOX_SCOPE_ID);
    scopes::require_live(writer.tx(), scope_id)?;
    if let Some(due) = &new.due {
        due.validate()?;
    }
    if let Some(start) = &new.start_date {
        dates::parse_date(start)?;
    }
    let notes = new.notes.as_deref().unwrap_or_default();
    check_notes(notes)?;

    let id = new_id();
    let mut fields = vec![
        ("scope_id", json!(scope_id)),
        ("title", json!(title)),
        ("position", json!(next_position(writer.tx(), scope_id)?)),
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
    if edit.scope_id != current.scope_id {
        scopes::require_live(writer.tx(), &edit.scope_id)?;
        fields.push(("scope_id", json!(edit.scope_id)));
        // A task that changes scope joins the end of the new one.
        let position = next_position(writer.tx(), &edit.scope_id)?;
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

/// Moves a task to sit just before `before` in its scope, or to the end.
pub(crate) fn move_before(writer: &mut Writer<'_>, id: &str, before: Option<&str>) -> Result<()> {
    let current = load(writer.tx(), id)?;
    let rows = placed(writer.tx(), &current.scope_id)?;
    order::move_before(writer, TABLE, rows, id, before)
}

pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<()> {
    load(writer.tx(), id)?;
    writer.set(
        TABLE,
        id,
        &[
            ("deleted_at", json!(now.millis())),
            ("deletion_id", json!(new_id())),
        ],
    )
}

/// Undoes [`delete`]. A task whose scope has since been deleted returns to the Inbox.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let scope_id: String = writer
        .tx()
        .query_row(
            "SELECT scope_id FROM tasks
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound("task"))?;
    let scope_id = if scopes::is_live(writer.tx(), &scope_id)? {
        scope_id
    } else {
        INBOX_SCOPE_ID.to_string()
    };
    let position = next_position(writer.tx(), &scope_id)?;
    writer.set(
        TABLE,
        id,
        &[
            ("deleted_at", Json::Null),
            ("deletion_id", Json::Null),
            ("scope_id", json!(scope_id)),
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

fn next_position(conn: &Connection, scope_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT coalesce(max(position), -1) + 1 FROM tasks
          WHERE scope_id = ?1 AND deleted_at IS NULL",
        params![scope_id],
        |row| row.get(0),
    )?)
}

/// The live tasks of a scope in order, with their current positions.
fn placed(conn: &Connection, scope_id: &str) -> Result<Vec<Placed>> {
    let mut statement = conn.prepare(
        "SELECT id, position FROM tasks
          WHERE scope_id = ?1 AND deleted_at IS NULL
          ORDER BY position, id",
    )?;
    let rows = statement
        .query_map([scope_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn check_notes(notes: &str) -> Result<()> {
    if notes.chars().count() > MAX_NOTES_CHARS {
        return Err(Error::Invalid("the notes are too long".into()));
    }
    Ok(())
}

fn clean_title(title: &str) -> Result<String> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Error::Invalid("a task needs a title".into()));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(Error::Invalid(format!(
            "a task title can be at most {MAX_TITLE_CHARS} characters"
        )));
    }
    Ok(title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestDb, now};

    const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

    #[test]
    fn the_inbox_id_in_the_query_matches_the_constant() {
        assert!(COLUMNS.contains(INBOX_SCOPE_ID));
    }

    /// Sync merges per field, so an edit must not rewrite fields it did not change.
    #[test]
    fn an_edit_writes_only_the_fields_that_changed() {
        let mut db = TestDb::new();
        let now = now(NOW);
        let new = NewTask {
            title: "Draft".into(),
            scope_id: None,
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
            scope_id: current.scope_id.clone(),
            due: current.due.clone(),
            start_date: current.start_date.clone(),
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
