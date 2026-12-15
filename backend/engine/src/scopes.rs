//! Scopes: the top-level areas tasks, events and calendar feeds belong to.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::ids::{INBOX_SCOPE_ID, new_id};
use crate::order::{self, Placed};
use crate::settings;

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
}

/// Live scopes: the Inbox first, then in manual order.
pub fn list(conn: &Connection) -> Result<Vec<Scope>> {
    let hidden = settings::hidden_scopes(conn)?;
    let mut statement = conn.prepare(
        "SELECT s.id, s.name,
                (SELECT count(*) FROM tasks t
                  WHERE t.scope_id = s.id AND t.deleted_at IS NULL AND t.completed_at IS NULL)
           FROM scopes s
          WHERE s.deleted_at IS NULL
          ORDER BY s.id = ?1 DESC, s.position, s.created_at, s.id",
    )?;
    let scopes = statement
        .query_map([INBOX_SCOPE_ID], |row| {
            let id: String = row.get(0)?;
            let open_tasks: i64 = row.get(2)?;
            Ok(Scope {
                is_inbox: id == INBOX_SCOPE_ID,
                visible: !hidden.contains(&id),
                open_tasks: u32::try_from(open_tasks).unwrap_or(u32::MAX),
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

/// Deletes a scope together with every task in it. Returns how many tasks went with it.
pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<u32> {
    require_live(writer.tx(), id)?;
    if id == INBOX_SCOPE_ID {
        return Err(Error::Invalid("the Inbox can't be deleted".into()));
    }
    let deletion_id = new_id();
    let deleted: [(&str, Json); 2] = [
        ("deleted_at", json!(now.millis())),
        ("deletion_id", json!(deletion_id)),
    ];

    let task_ids = ids(
        writer.tx(),
        "SELECT id FROM tasks WHERE scope_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    for task_id in &task_ids {
        writer.set("tasks", task_id, &deleted)?;
    }
    writer.set(TABLE, id, &deleted)?;
    Ok(u32::try_from(task_ids.len()).unwrap_or(u32::MAX))
}

/// Undoes [`delete`]: brings back the scope and the tasks that were deleted with it.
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
    let restored: [(&str, Json); 2] = [("deleted_at", Json::Null), ("deletion_id", Json::Null)];

    let position = movable(writer.tx())?.len();
    writer.set(TABLE, id, &restored)?;
    writer.set(TABLE, id, &[("position", json!(position))])?;

    if let Some(deletion_id) = deletion_id {
        let task_ids = ids(
            writer.tx(),
            "SELECT id FROM tasks WHERE deletion_id = ?1 AND deleted_at IS NOT NULL",
            &deletion_id,
        )?;
        for task_id in &task_ids {
            writer.set("tasks", task_id, &restored)?;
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
