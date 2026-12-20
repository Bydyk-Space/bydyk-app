//! Spaces: the top-level areas tasks, events and calendar feeds belong to.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::order::{self, Placed};
use crate::tags::{self, Tag};
use crate::{events, settings, trash};

const TABLE: &str = "spaces";
const MAX_NAME_CHARS: usize = 80;

/// The icons a space can have: a fixed set of names, so the app decides
/// what each looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Icon {
    Inbox,
    Folder,
    Briefcase,
    House,
    User,
    Users,
    Heart,
    Star,
    Book,
    School,
    Mic,
    Plane,
    Cart,
    Dumbbell,
    Gift,
    Camera,
    Code,
    Wallet,
    Calendar,
    Coffee,
    Leaf,
    Palette,
    Wrench,
    Globe,
    Gamepad,
    Baby,
    Paw,
    Car,
    Lightbulb,
    Flag,
}

impl Icon {
    pub const ALL: [Self; 30] = [
        Self::Inbox,
        Self::Folder,
        Self::Briefcase,
        Self::House,
        Self::User,
        Self::Users,
        Self::Heart,
        Self::Star,
        Self::Book,
        Self::School,
        Self::Mic,
        Self::Plane,
        Self::Cart,
        Self::Dumbbell,
        Self::Gift,
        Self::Camera,
        Self::Code,
        Self::Wallet,
        Self::Calendar,
        Self::Coffee,
        Self::Leaf,
        Self::Palette,
        Self::Wrench,
        Self::Globe,
        Self::Gamepad,
        Self::Baby,
        Self::Paw,
        Self::Car,
        Self::Lightbulb,
        Self::Flag,
    ];

    const fn as_str(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Folder => "folder",
            Self::Briefcase => "briefcase",
            Self::House => "house",
            Self::User => "user",
            Self::Users => "users",
            Self::Heart => "heart",
            Self::Star => "star",
            Self::Book => "book",
            Self::School => "school",
            Self::Mic => "mic",
            Self::Plane => "plane",
            Self::Cart => "cart",
            Self::Dumbbell => "dumbbell",
            Self::Gift => "gift",
            Self::Camera => "camera",
            Self::Code => "code",
            Self::Wallet => "wallet",
            Self::Calendar => "calendar",
            Self::Coffee => "coffee",
            Self::Leaf => "leaf",
            Self::Palette => "palette",
            Self::Wrench => "wrench",
            Self::Globe => "globe",
            Self::Gamepad => "gamepad",
            Self::Baby => "baby",
            Self::Paw => "paw",
            Self::Car => "car",
            Self::Lightbulb => "lightbulb",
            Self::Flag => "flag",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.as_str() == text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: String,
    pub name: String,
    /// Shown beside its name, and as its switch in the calendar's filter.
    /// A space that never chose one has the inbox (the Inbox) or a folder.
    pub icon: Icon,
    /// Its tags in manual order. The first is what a new task or event
    /// gets when none is picked.
    pub tags: Vec<Tag>,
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
    let mut tags = tags::list(conn)?;
    let mut statement = conn.prepare(
        "SELECT s.id, s.name,
                (SELECT count(*) FROM tasks t
                  WHERE t.space_id = s.id AND t.deleted_at IS NULL AND t.completed_at IS NULL),
                (SELECT count(*) FROM events e
                  WHERE e.space_id = s.id AND e.deleted_at IS NULL),
                (SELECT count(*) FROM feeds f
                  WHERE f.space_id = s.id AND f.deleted_at IS NULL),
                s.icon
           FROM spaces s
          WHERE s.deleted_at IS NULL
          ORDER BY s.id = ?1 DESC, s.position, s.created_at, s.id",
    )?;
    let mut spaces = statement
        .query_map([INBOX_SPACE_ID], |row| {
            let id: String = row.get(0)?;
            let open_tasks: i64 = row.get(2)?;
            let events: i64 = row.get(3)?;
            let feeds: i64 = row.get(4)?;
            let icon: String = row.get(5)?;
            let is_inbox = id == INBOX_SPACE_ID;
            Ok(Space {
                icon: Icon::parse(&icon).unwrap_or(if is_inbox {
                    Icon::Inbox
                } else {
                    Icon::Folder
                }),
                tags: Vec::new(),
                is_inbox,
                visible: !hidden.contains(&id),
                open_tasks: u32::try_from(open_tasks).unwrap_or(u32::MAX),
                events: u32::try_from(events).unwrap_or(u32::MAX),
                feeds: u32::try_from(feeds).unwrap_or(u32::MAX),
                name: row.get(1)?,
                id,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for space in &mut spaces {
        let (own, rest) = tags.into_iter().partition(|tag| tag.space_id == space.id);
        space.tags = own;
        tags = rest;
    }
    Ok(spaces)
}

/// Adds a space at the end of the list, with a first tag named after it.
/// Returns its id. Without an icon it shows a folder.
pub(crate) fn create(
    writer: &mut Writer<'_>,
    name: &str,
    icon: Option<Icon>,
    now: &Now,
) -> Result<String> {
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
    if let Some(icon) = icon {
        writer.set(TABLE, &id, &[("icon", json!(icon.as_str()))])?;
    }
    tags::create_first(writer, &id, &name, now)?;
    Ok(id)
}

pub(crate) fn rename(writer: &mut Writer<'_>, id: &str, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    require_live(writer.tx(), id)?;
    writer.set(TABLE, id, &[("name", json!(name))])
}

pub(crate) fn set_icon(writer: &mut Writer<'_>, id: &str, icon: Icon) -> Result<()> {
    require_live(writer.tx(), id)?;
    writer.set(TABLE, id, &[("icon", json!(icon.as_str()))])
}

/// Moves a space to sit just before `before`, or to the end. The Inbox stays first.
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
