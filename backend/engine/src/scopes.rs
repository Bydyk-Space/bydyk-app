//! Scopes: the top-level areas tasks, events and calendar feeds belong to.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::ids::{INBOX_SCOPE_ID, new_id};
use crate::order::{self, Placed};
use crate::{events, settings, trash};

const TABLE: &str = "scopes";
const MAX_NAME_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub id: String,
    pub name: String,
    /// The built-in scope that receives tasks created without one. It cannot be deleted.
    pub is_inbox: bool,
    /// Whether the scope is switched on in the upcoming list.
    pub visible: bool,
    /// Tasks in the scope that are neither completed nor deleted.
    pub open_tasks: u32,
    /// Events in the scope that are not deleted.
    pub events: u32,
}

/// What a deleted scope took with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub tasks: u32,
    pub events: u32,
}

/// Live scopes: the Inbox first, then in manual order.
pub fn list(conn: &Connection) -> Result<Vec<Scope>> {
    let hidden = settings::hidden_scopes(conn)?;
    let mut statement = conn.prepare(
        "SELECT s.id, s.name,
                (SELECT count(*) FROM tasks t
                  WHERE t.scope_id = s.id AND t.deleted_at IS NULL AND t.completed_at IS NULL),
                (SELECT count(*) FROM events e
                  WHERE e.scope_id = s.id AND e.deleted_at IS NULL)
           FROM scopes s
          WHERE s.deleted_at IS NULL
          ORDER BY s.id = ?1 DESC, s.position, s.created_at, s.id",
    )?;
    let scopes = statement
        .query_map([INBOX_SCOPE_ID], |row| {
            let id: String = row.get(0)?;
            let open_tasks: i64 = row.get(2)?;
            let events: i64 = row.get(3)?;
            Ok(Scope {
                is_inbox: id == INBOX_SCOPE_ID,
                visible: !hidden.contains(&id),
                open_tasks: u32::try_from(open_tasks).unwrap_or(u32::MAX),
                events: u32::try_from(events).unwrap_or(u32::MAX),
                name: row.get(1)?,
                id,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(scopes)
}

/// Adds a scope at the end of the list. Returns its id.
pub(crate) fn create(writer: &mut Writer<'_>, name: &str, now: &Now) -> Result<String> {
    let name = clean_name(name)?;
    let position = movable(writer.tx())?.len();
    let id = new_id();
    writer.set(
        TABLE,
        &id,
        &[
            ("name", json!(name)),
            ("position", json!(position)),
            ("created_at", json!(now.millis())),
        ],
    )?;
    Ok(id)
}

pub(crate) fn rename(writer: &mut Writer<'_>, id: &str, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    require_live(writer.tx(), id)?;
    writer.set(TABLE, id, &[("name", json!(name))])
}

/// Moves a scope to sit just before `before`, or to the end. The Inbox stays first.
pub(crate) fn move_before(writer: &mut Writer<'_>, id: &str, before: Option<&str>) -> Result<()> {
    require_live(writer.tx(), id)?;
    if id == INBOX_SCOPE_ID {
        return Err(Error::Invalid("the Inbox always comes first".into()));
    }
    let rows = movable(writer.tx())?;
    order::move_before(writer, TABLE, rows, id, before)
}

/// Deletes a scope together with every task and event in it, and the tasks
/// linked to those events wherever they are. Returns how many went with it.
pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<Removed> {
    require_live(writer.tx(), id)?;
    if id == INBOX_SCOPE_ID {
        return Err(Error::Invalid("the Inbox can't be deleted".into()));
    }
    let deleted = trash::deleted(now, &new_id());

    let event_ids = ids(
        writer.tx(),
        "SELECT id FROM events WHERE scope_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    let mut tasks = 0_u32;
    for event_id in &event_ids {
        let linked = events::delete_with_tasks(writer, event_id, &deleted)?;
        tasks = tasks.saturating_add(linked);
    }
    let task_ids = ids(
        writer.tx(),
        "SELECT id FROM tasks WHERE scope_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    for task_id in &task_ids {
        writer.set("tasks", task_id, &deleted)?;
    }
    writer.set(TABLE, id, &deleted)?;

    let count = |rows: usize| u32::try_from(rows).unwrap_or(u32::MAX);
    Ok(Removed {
        tasks: tasks.saturating_add(count(task_ids.len())),
        events: count(event_ids.len()),
    })
}

/// Undoes [`delete`]: brings back the scope and what was deleted with it.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let deletion_id: Option<String> = writer
        .tx()
        .query_row(
            "SELECT deletion_id FROM scopes
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound("scope"))?;
    let restored = trash::restored();

    let position = movable(writer.tx())?.len();
    writer.set(TABLE, id, &restored)?;
    writer.set(TABLE, id, &[("position", json!(position))])?;

    if let Some(deletion_id) = deletion_id {
        for table in ["events", "tasks"] {
            let row_ids = ids(
                writer.tx(),
                &format!(
                    "SELECT id FROM {table} WHERE deletion_id = ?1 AND deleted_at IS NOT NULL"
                ),
                &deletion_id,
            )?;
            for row_id in &row_ids {
                writer.set(table, row_id, &restored)?;
            }
        }
    }
    Ok(())
}

/// Fails unless `id` is a scope that has not been deleted.
pub(crate) fn require_live(conn: &Connection, id: &str) -> Result<()> {
    if is_live(conn, id)? {
        Ok(())
    } else {
        Err(Error::NotFound("scope"))
    }
}

pub(crate) fn is_live(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM scopes WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Live scopes other than the Inbox, in order, with their current positions.
fn movable(conn: &Connection) -> Result<Vec<Placed>> {
    let mut statement = conn.prepare(
        "SELECT id, position FROM scopes
          WHERE deleted_at IS NULL AND id != ?1
          ORDER BY position, created_at, id",
    )?;
    let rows = statement
        .query_map([INBOX_SCOPE_ID], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn ids(conn: &Connection, sql: &str, parameter: &str) -> Result<Vec<String>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement
        .query_map([parameter], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("a scope needs a name".into()));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "a scope name can be at most {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name.to_string())
}
