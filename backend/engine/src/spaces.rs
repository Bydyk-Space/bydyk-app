//! Spaces: the top-level areas tasks, events and calendar feeds belong to.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::order::{self, Placed};
use crate::{events, settings, trash};

const TABLE: &str = "spaces";
const MAX_NAME_CHARS: usize = 80;

/// The colors a space can have: a fixed set of muted tones, so the app
/// decides how each looks in light and dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Color {
    Slate,
    Steel,
    Sage,
    Clay,
    Plum,
    Ochre,
    Teal,
    Rose,
    Olive,
    Indigo,
    Terracotta,
    Mocha,
}

impl Color {
    /// Every color, in the order they are handed out.
    pub const ALL: [Self; 12] = [
        Self::Slate,
        Self::Steel,
        Self::Sage,
        Self::Clay,
        Self::Plum,
        Self::Ochre,
        Self::Teal,
        Self::Rose,
        Self::Olive,
        Self::Indigo,
        Self::Terracotta,
        Self::Mocha,
    ];

    const fn as_str(self) -> &'static str {
        match self {
            Self::Slate => "slate",
            Self::Steel => "steel",
            Self::Sage => "sage",
            Self::Clay => "clay",
            Self::Plum => "plum",
            Self::Ochre => "ochre",
            Self::Teal => "teal",
            Self::Rose => "rose",
            Self::Olive => "olive",
            Self::Indigo => "indigo",
            Self::Terracotta => "terracotta",
            Self::Mocha => "mocha",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.as_str() == text)
    }

    /// The first color not in `taken`; once all are, they go round again.
    fn free(taken: &[Self]) -> Self {
        Self::ALL
            .into_iter()
            .find(|color| !taken.contains(color))
            .or_else(|| Self::ALL.get(taken.len() % Self::ALL.len()).copied())
            .unwrap_or(Self::Slate)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: String,
    pub name: String,
    /// The color its tasks and events are marked with.
    pub color: Color,
    /// The built-in space that receives tasks created without one. It cannot be deleted.
    pub is_inbox: bool,
    /// Whether the space is switched on in the calendar.
    pub visible: bool,
    /// Tasks in the space that are neither completed nor deleted.
    pub open_tasks: u32,
    /// Events in the space that are not deleted.
    pub events: u32,
    /// Calendar feeds assigned to the space.
    pub feeds: u32,
}

/// What a deleted space took with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub tasks: u32,
    pub events: u32,
    pub feeds: u32,
}

/// Live spaces: the Inbox first, then in manual order.
pub fn list(conn: &Connection) -> Result<Vec<Space>> {
    let hidden = settings::hidden_spaces(conn)?;
    let mut statement = conn.prepare(
        "SELECT s.id, s.name,
                (SELECT count(*) FROM tasks t
                  WHERE t.space_id = s.id AND t.deleted_at IS NULL AND t.completed_at IS NULL),
                (SELECT count(*) FROM events e
                  WHERE e.space_id = s.id AND e.deleted_at IS NULL),
                (SELECT count(*) FROM feeds f
                  WHERE f.space_id = s.id AND f.deleted_at IS NULL),
                s.color, s.created_at
           FROM spaces s
          WHERE s.deleted_at IS NULL
          ORDER BY s.id = ?1 DESC, s.position, s.created_at, s.id",
    )?;
    let mut rows = statement
        .query_map([INBOX_SPACE_ID], |row| {
            let id: String = row.get(0)?;
            let color: String = row.get(5)?;
            let created_at: Option<i64> = row.get(6)?;
            let open_tasks: i64 = row.get(2)?;
            let events: i64 = row.get(3)?;
            let feeds: i64 = row.get(4)?;
            let space = Space {
                // Filled in below for a space that has none of its own.
                color: Color::parse(&color).unwrap_or(Color::Slate),
                is_inbox: id == INBOX_SPACE_ID,
                visible: !hidden.contains(&id),
                open_tasks: u32::try_from(open_tasks).unwrap_or(u32::MAX),
                events: u32::try_from(events).unwrap_or(u32::MAX),
                feeds: u32::try_from(feeds).unwrap_or(u32::MAX),
                name: row.get(1)?,
                id,
            };
            Ok((space, Color::parse(&color).is_some(), created_at))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    // Spaces without a color of their own take the free ones, oldest space
    // first, so the same space keeps the same color however the list is ordered.
    let mut taken: Vec<Color> = rows
        .iter()
        .filter(|(_, chosen, _)| *chosen)
        .map(|(space, _, _)| space.color)
        .collect();
    let mut unset: Vec<_> = rows.iter_mut().filter(|(_, chosen, _)| !*chosen).collect();
    unset.sort_by_key(|(space, _, created_at)| {
        (!space.is_inbox, created_at.unwrap_or(0), space.id.clone())
    });
    for (space, _, _) in unset {
        space.color = Color::free(&taken);
        taken.push(space.color);
    }
    Ok(rows.into_iter().map(|(space, _, _)| space).collect())
}

/// Adds a space at the end of the list. Returns its id. Without a color it
/// takes the first one no other space has.
pub(crate) fn create(
    writer: &mut Writer<'_>,
    name: &str,
    color: Option<Color>,
    now: &Now,
) -> Result<String> {
    let name = clean_name(name)?;
    let color = if let Some(color) = color {
        color
    } else {
        let taken: Vec<Color> = list(writer.tx())?.iter().map(|space| space.color).collect();
        Color::free(&taken)
    };
    let position = movable(writer.tx())?.len();
    let id = new_id();
    writer.set(
        TABLE,
        &id,
        &[
            ("name", json!(name)),
            ("color", json!(color.as_str())),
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

/// Moves a space to sit just before `before`, or to the end. The Inbox stays first.
pub(crate) fn set_color(writer: &mut Writer<'_>, id: &str, color: Color) -> Result<()> {
    require_live(writer.tx(), id)?;
    writer.set(TABLE, id, &[("color", json!(color.as_str()))])
}

pub(crate) fn move_before(writer: &mut Writer<'_>, id: &str, before: Option<&str>) -> Result<()> {
    require_live(writer.tx(), id)?;
    if id == INBOX_SPACE_ID {
        return Err(Error::Invalid("the Inbox always comes first".into()));
    }
    let rows = movable(writer.tx())?;
    order::move_before(writer, TABLE, rows, id, before)
}

/// Deletes a space together with every task, event and calendar feed in it,
/// and the tasks linked to those events wherever they are. Returns how many
/// went with it.
pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<Removed> {
    require_live(writer.tx(), id)?;
    if id == INBOX_SPACE_ID {
        return Err(Error::Invalid("the Inbox can't be deleted".into()));
    }
    let deleted = trash::deleted(now, &new_id());

    let event_ids = ids(
        writer.tx(),
        "SELECT id FROM events WHERE space_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    let mut tasks = 0_u32;
    for event_id in &event_ids {
        let linked = events::delete_with_tasks(writer, event_id, &deleted)?;
        tasks = tasks.saturating_add(linked);
    }
    let task_ids = ids(
        writer.tx(),
        "SELECT id FROM tasks WHERE space_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    for task_id in &task_ids {
        writer.set("tasks", task_id, &deleted)?;
    }
    let feed_ids = ids(
        writer.tx(),
        "SELECT id FROM feeds WHERE space_id = ?1 AND deleted_at IS NULL",
        id,
    )?;
    for feed_id in &feed_ids {
        writer.set("feeds", feed_id, &deleted)?;
    }
    writer.set(TABLE, id, &deleted)?;

    let count = |rows: usize| u32::try_from(rows).unwrap_or(u32::MAX);
    Ok(Removed {
        tasks: tasks.saturating_add(count(task_ids.len())),
        events: count(event_ids.len()),
        feeds: count(feed_ids.len()),
    })
}

/// Undoes [`delete`]: brings back the space and what was deleted with it.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let deletion_id: Option<String> = writer
        .tx()
        .query_row(
            "SELECT deletion_id FROM spaces
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound("space"))?;
    let restored = trash::restored();

    let position = movable(writer.tx())?.len();
    writer.set(TABLE, id, &restored)?;
    writer.set(TABLE, id, &[("position", json!(position))])?;

    if let Some(deletion_id) = deletion_id {
        for table in ["events", "tasks", "feeds"] {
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

/// Fails unless `id` is a space that has not been deleted.
pub(crate) fn require_live(conn: &Connection, id: &str) -> Result<()> {
    if is_live(conn, id)? {
        Ok(())
    } else {
        Err(Error::NotFound("space"))
    }
}

pub(crate) fn is_live(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM spaces WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Live spaces other than the Inbox, in order, with their current positions.
fn movable(conn: &Connection) -> Result<Vec<Placed>> {
    let mut statement = conn.prepare(
        "SELECT id, position FROM spaces
          WHERE deleted_at IS NULL AND id != ?1
          ORDER BY position, created_at, id",
    )?;
    let rows = statement
        .query_map([INBOX_SPACE_ID], |row| Ok((row.get(0)?, row.get(1)?)))?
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
        return Err(Error::Invalid("a space needs a name".into()));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "a space name can be at most {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name.to_string())
}
