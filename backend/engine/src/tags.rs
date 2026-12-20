//! Tags: the labels of a space, each with a color.
//!
//! A space has one or more tags, and every task, event and calendar feed in
//! it carries at least one of them; the tags are where its color comes from.
//! Which item carries which tag is one row per pair in `item_tags`, switched
//! on and off, so two devices that each add a tag to the same item both keep
//! theirs.
//!
//! "At least one" is kept here, when things are written. Reading copes with
//! an item that has none, which is how one can arrive from another device.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::ids::new_id;
use crate::order::{self, Placed};
use crate::spaces;

const TABLE: &str = "tags";
const LINKS: &str = "item_tags";
const MAX_NAME_CHARS: usize = 40;

/// The colors a tag can have: a fixed set of muted tones, so the app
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
pub struct Tag {
    pub id: String,
    pub space_id: String,
    pub name: String,
    pub color: Color,
    /// Tasks, events and calendar feeds that carry it, deleted ones left out.
    pub items: u32,
    /// How many of those carry no other tag. While there are any, the tag
    /// cannot be deleted.
    pub only_tag_of: u32,
}

/// SQL for one column of a query: the ids of the tags the item whose id is
/// `$item` carries, separated by commas, in the order of its space's tags.
/// Read it with [`decode`].
macro_rules! column {
    ($item:literal) => {
        concat!(
            "(SELECT group_concat(id) FROM (
                SELECT g.id
                  FROM item_tags l
                  JOIN tags g ON g.id = l.tag_id AND g.deleted_at IS NULL
                 WHERE l.item_id = ",
            $item,
            " AND l.tagged = 1
                 ORDER BY g.position, g.created_at, g.id))"
        )
    };
}
pub(crate) use column;

/// Reads what [`column`] selected.
pub(crate) fn decode(ids: Option<String>) -> Vec<String> {
    ids.map_or_default(|ids| ids.split(',').map(str::to_string).collect())
}

// ---------------------------------------------------------------- reading

/// Every live tag, space by space, each space's in manual order.
pub fn list(conn: &Connection) -> Result<Vec<Tag>> {
    let mut statement = conn.prepare(
        "WITH live (id) AS (
                SELECT id FROM tasks WHERE deleted_at IS NULL
                UNION ALL SELECT id FROM events WHERE deleted_at IS NULL
                UNION ALL SELECT id FROM feeds WHERE deleted_at IS NULL),
              links (item_id, tag_id) AS (
                SELECT l.item_id, l.tag_id
                  FROM item_tags l
                  JOIN tags t ON t.id = l.tag_id AND t.deleted_at IS NULL
                  JOIN live ON live.id = l.item_id
                 WHERE l.tagged = 1),
              counts (item_id, tags) AS (
                SELECT item_id, count(*) FROM links GROUP BY item_id)
         SELECT t.id, t.space_id, t.name, t.color,
                (SELECT count(*) FROM links l WHERE l.tag_id = t.id),
                (SELECT count(*) FROM links l
                   JOIN counts c ON c.item_id = l.item_id
                  WHERE l.tag_id = t.id AND c.tags = 1)
           FROM tags t
          WHERE t.deleted_at IS NULL
          ORDER BY t.space_id, t.position, t.created_at, t.id",
    )?;
    let rows = statement
        .query_map([], |row| {
            let color: String = row.get(3)?;
            let items: i64 = row.get(4)?;
            let only_tag_of: i64 = row.get(5)?;
            Ok(Tag {
                id: row.get(0)?,
                space_id: row.get(1)?,
                name: row.get(2)?,
                color: Color::parse(&color).unwrap_or(Color::Slate),
                items: u32::try_from(items).unwrap_or(u32::MAX),
                only_tag_of: u32::try_from(only_tag_of).unwrap_or(u32::MAX),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// The ids of the tags a task, event or feed carries, in the order of its
/// space's tags.
pub(crate) fn of(conn: &Connection, item_id: &str) -> Result<Vec<String>> {
    let mut statement = conn.prepare(concat!("SELECT ", column!("?1")))?;
    Ok(decode(statement.query_row([item_id], |row| row.get(0))?))
}

// ---------------------------------------------------------------- writing

/// Adds a tag at the end of its space's tags. Returns its id. Without a
/// color it takes the first one no other tag has.
pub(crate) fn create(
    writer: &mut Writer<'_>,
    space_id: &str,
    name: &str,
    color: Option<Color>,
    now: &Now,
) -> Result<String> {
    spaces::require_live(writer.tx(), space_id)?;
    let id = new_id();
    add(writer, &id, space_id, name, color, now)?;
    Ok(id)
}

/// Gives a new space its first tag, named after it.
///
/// The tag takes the space's id as its own, so the Inbox's tag is the same
/// row on every device, like the Inbox itself.
pub(crate) fn create_first(
    writer: &mut Writer<'_>,
    space_id: &str,
    space_name: &str,
    now: &Now,
) -> Result<()> {
    let name: String = space_name.chars().take(MAX_NAME_CHARS).collect();
    add(writer, space_id, space_id, &name, None, now)
}

fn add(
    writer: &mut Writer<'_>,
    id: &str,
    space_id: &str,
    name: &str,
    color: Option<Color>,
    now: &Now,
) -> Result<()> {
    let name = clean_name(name)?;
    require_unused(writer.tx(), space_id, &name, None)?;
    let color = if let Some(color) = color {
        color
    } else {
        let taken: Vec<Color> = list(writer.tx())?.iter().map(|tag| tag.color).collect();
        Color::free(&taken)
    };
    let position = placed(writer.tx(), space_id)?.len();
    writer.set(
        TABLE,
        id,
        &[
            ("space_id", json!(space_id)),
            ("name", json!(name)),
            ("color", json!(color.as_str())),
            ("position", json!(position)),
            ("created_at", json!(now.millis())),
        ],
    )
}

/// Renames and recolors a tag, writing only what changed.
pub(crate) fn update(writer: &mut Writer<'_>, id: &str, name: &str, color: Color) -> Result<()> {
    let current = live(writer.tx(), id)?;
    let name = clean_name(name)?;
    let mut fields = Vec::new();
    if name != current.name {
        require_unused(writer.tx(), &current.space_id, &name, Some(id))?;
        fields.push(("name", json!(name)));
    }
    if color.as_str() != current.color {
        fields.push(("color", json!(color.as_str())));
    }
    writer.set(TABLE, id, &fields)
}

/// Moves a tag to sit just before `before` among its space's tags, or to
/// the end. The first tag is the one new items get when none is picked.
pub(crate) fn move_before(writer: &mut Writer<'_>, id: &str, before: Option<&str>) -> Result<()> {
    let current = live(writer.tx(), id)?;
    let rows = placed(writer.tx(), &current.space_id)?;
    order::move_before(writer, TABLE, rows, id, before)
}

/// Deletes a tag. Refused while it is the only tag of its space, or the
/// only tag of any task, event or feed: those are given another tag first.
pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<()> {
    let current = live(writer.tx(), id)?;
    let tags = list(writer.tx())?;
    if !tags
        .iter()
        .any(|tag| tag.space_id == current.space_id && tag.id != id)
    {
        return Err(Error::Invalid("a space needs at least one tag".into()));
    }
    let only_tag_of = tags
        .iter()
        .find(|tag| tag.id == id)
        .map_or(0, |tag| tag.only_tag_of);
    if only_tag_of > 0 {
        return Err(Error::Invalid(format!(
            "this is the only tag of {only_tag_of} {}; give {} another tag first",
            if only_tag_of == 1 { "item" } else { "items" },
            if only_tag_of == 1 { "it" } else { "them" },
        )));
    }
    writer.set(TABLE, id, &[("deleted_at", json!(now.millis()))])
}

/// Undoes [`delete`]: the tag is back on everything that carried it. Its
/// name gains a number if another tag took the name in the meantime.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let (space_id, name): (String, String) = writer
        .tx()
        .query_row(
            "SELECT space_id, name FROM tags WHERE id = ?1 AND deleted_at IS NOT NULL",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(Error::NotFound("tag"))?;
    let position = placed(writer.tx(), &space_id)?.len();
    let mut fields = vec![
        ("deleted_at", serde_json::Value::Null),
        ("position", json!(position)),
    ];
    if require_unused(writer.tx(), &space_id, &name, None).is_err() {
        let free = (2..1000)
            .map(|number| format!("{name} {number}"))
            .find(|candidate| require_unused(writer.tx(), &space_id, candidate, None).is_ok())
            .unwrap_or_else(|| name.clone());
        fields.push(("name", json!(free)));
    }
    writer.set(TABLE, id, &fields)
}

/// Gives a new item its tags: the ones asked for or, when none are, the
/// first tag of its space.
pub(crate) fn start(
    writer: &mut Writer<'_>,
    item_id: &str,
    space_id: &str,
    wanted: &[String],
) -> Result<()> {
    if wanted.is_empty() {
        // A space always has a tag, except one that has only half arrived
        // from another device; an item added then gets its tag later.
        let first = placed(writer.tx(), space_id)?.into_iter().next();
        return match first {
            Some((tag_id, _)) => link(writer, item_id, &tag_id, true),
            None => Ok(()),
        };
    }
    set(writer, item_id, space_id, wanted)
}

/// Makes `wanted` the tags of an item, writing only what changed. There
/// must be at least one, and each must be a tag of the item's space.
pub(crate) fn set(
    writer: &mut Writer<'_>,
    item_id: &str,
    space_id: &str,
    wanted: &[String],
) -> Result<()> {
    if wanted.is_empty() {
        return Err(Error::Invalid("pick at least one tag".into()));
    }
    let available = placed(writer.tx(), space_id)?;
    if let Some(unknown) = wanted
        .iter()
        .find(|id| !available.iter().any(|(tag_id, _)| tag_id == *id))
    {
        log::debug!("{unknown} is not a tag of space {space_id}");
        return Err(Error::NotFound("tag"));
    }
    let current = of(writer.tx(), item_id)?;
    for tag_id in current.iter().filter(|id| !wanted.contains(id)) {
        link(writer, item_id, tag_id, false)?;
    }
    for tag_id in wanted.iter().filter(|id| !current.contains(id)) {
        link(writer, item_id, tag_id, true)?;
    }
    Ok(())
}

/// Makes an item's tags fit `space_id` after it came back from the Trash:
/// tags of another space are dropped, and an item left with none gets the
/// space's first tag.
pub(crate) fn fit(writer: &mut Writer<'_>, item_id: &str, space_id: &str) -> Result<()> {
    let available = placed(writer.tx(), space_id)?;
    let mut kept = 0_usize;
    for tag_id in of(writer.tx(), item_id)? {
        if available.iter().any(|(id, _)| *id == tag_id) {
            kept += 1;
        } else {
            link(writer, item_id, &tag_id, false)?;
        }
    }
    if kept == 0 {
        start(writer, item_id, space_id, &[])?;
    }
    Ok(())
}

fn link(writer: &mut Writer<'_>, item_id: &str, tag_id: &str, tagged: bool) -> Result<()> {
    // The same id on every device, so the same pair made on two of them is one row.
    writer.set(
        LINKS,
        &format!("{item_id}:{tag_id}"),
        &[
            ("item_id", json!(item_id)),
            ("tag_id", json!(tag_id)),
            ("tagged", json!(i32::from(tagged))),
        ],
    )
}

// ---------------------------------------------------------------- helpers

struct Row {
    space_id: String,
    name: String,
    color: String,
}

fn live(conn: &Connection, id: &str) -> Result<Row> {
    conn.query_row(
        "SELECT space_id, name, color FROM tags WHERE id = ?1 AND deleted_at IS NULL",
        params![id],
        |row| {
            Ok(Row {
                space_id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
            })
        },
    )
    .optional()?
    .ok_or(Error::NotFound("tag"))
}

/// The live tags of a space in order, with their current positions.
fn placed(conn: &Connection, space_id: &str) -> Result<Vec<Placed>> {
    let mut statement = conn.prepare(
        "SELECT id, position FROM tags
          WHERE space_id = ?1 AND deleted_at IS NULL
          ORDER BY position, created_at, id",
    )?;
    let rows = statement
        .query_map([space_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Fails if another live tag of the space has this name, whatever its case.
fn require_unused(
    conn: &Connection,
    space_id: &str,
    name: &str,
    except: Option<&str>,
) -> Result<()> {
    let mut statement =
        conn.prepare("SELECT id, name FROM tags WHERE space_id = ?1 AND deleted_at IS NULL")?;
    let names = statement
        .query_map([space_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let wanted = name.to_lowercase();
    if names
        .iter()
        .any(|(id, other)| Some(id.as_str()) != except && other.to_lowercase() == wanted)
    {
        return Err(Error::Invalid(
            "this space already has a tag with that name".into(),
        ));
    }
    Ok(())
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("a tag needs a name".into()));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "a tag name can be at most {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name.to_string())
}
