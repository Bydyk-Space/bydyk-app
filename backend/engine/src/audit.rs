//! The audit log: what the user did in Bydyk, one entry per action.
//!
//! Every action that changes data or touches the key adds an entry: creating,
//! editing, deleting and restoring items, changing settings, saving and
//! restoring backups, unlocking, and showing or saving the recovery code.
//! Looking at things is not recorded. An entry about an item keeps its title
//! at the time and, for each field the action changed, the value before and
//! after. The one exception is a linked calendar's address, which is a
//! secret: only its host is kept. Entries about synced data are written in the same transaction as
//! the change, so the log and the data never disagree.
//!
//! An action taken by an assistant connected to Bydyk is recorded like the
//! user's own, with the assistant's name as its actor.
//!
//! The log is device-local: it is never synced, and a restored backup takes
//! over the log of the database it replaces (see [`take`] and [`put`]).
//! Entries are kept for [`RETENTION_DAYS`]. When an item's content is erased
//! from the Trash, so is what its entries say about it (see [`forget`]).

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::changes::{Edit, Writer};
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::settings::Settings;

/// How long an entry is kept.
pub const RETENTION_DAYS: u32 = 365;

const DAY_MILLIS: i64 = 24 * 60 * 60 * 1000;

/// What was done. Stored by its name, so a variant is never renamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Action {
    // The vault and its key.
    VaultCreated,
    UnlockedWithPassphrase,
    UnlockedWithRecoveryCode,
    /// Attempts with a wrong passphrase or recovery code, recorded with the
    /// next unlock that worked (before it, there is no open log to write to).
    UnlockFailed,
    RecoveryCodeShown,
    RecoveryCodeSaved,
    RecoveryCodeAcknowledged,
    // Backups.
    BackupSaved,
    BackupRestored,
    // Settings.
    SettingsChanged,
    // Items.
    SpaceCreated,
    SpaceEdited,
    SpaceDeleted,
    SpaceRestored,
    SpaceShown,
    SpaceHidden,
    TagCreated,
    TagEdited,
    TagDeleted,
    TagRestored,
    TaskCreated,
    TaskEdited,
    TaskCompleted,
    TaskReopened,
    TaskDeleted,
    TaskRestored,
    EventCreated,
    EventEdited,
    EventDeleted,
    EventRestored,
    FeedCreated,
    FeedEdited,
    FeedDeleted,
    FeedRestored,
    /// Bydyk erased the content of items in the Trash past their time.
    TrashPurged,
}

/// An entry of the log, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// Later entries have higher ids.
    pub id: u32,
    /// `YYYY-MM-DD` and `HH:MM` in the user's time zone.
    pub date: String,
    pub time: String,
    pub action: Action,
    /// The assistant that did it, by the name it gave; `None` for the user.
    pub actor: Option<String>,
    /// The item's title or name at the time. Empty for an action on no item,
    /// and once the item's content has been erased.
    pub title: String,
    /// The fields the action changed, as their database columns name them.
    pub changes: Vec<FieldChange>,
    /// Anything else worth knowing, such as how many tasks went with a space.
    pub facts: Vec<Fact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    pub field: String,
    /// The value as text; `None` for no value.
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub name: String,
    pub value: String,
}

/// What a caller says about an action; the rest is worked out from what was
/// written.
#[derive(Debug, Clone)]
pub(crate) struct Note {
    action: Action,
    item: Option<(&'static str, String)>,
    facts: Vec<Fact>,
    actor: Option<String>,
}

impl Note {
    pub(crate) fn new(action: Action) -> Self {
        Self {
            action,
            item: None,
            facts: Vec::new(),
            actor: None,
        }
    }

    /// An action on an item: `table` is its table, such as "tasks".
    pub(crate) fn on(action: Action, table: &'static str, id: &str) -> Self {
        Self {
            item: Some((table, id.to_string())),
            ..Self::new(action)
        }
    }

    #[must_use]
    pub(crate) fn fact(mut self, name: &str, value: &impl ToString) -> Self {
        self.facts.push(Fact {
            name: name.to_string(),
            value: value.to_string(),
        });
        self
    }

    /// Who did it, when it was not the user: an assistant's name.
    #[must_use]
    pub(crate) fn by(mut self, actor: Option<&str>) -> Self {
        self.actor = actor.map(str::to_string);
        self
    }

    /// A count, left out when it is zero.
    #[must_use]
    pub(crate) fn count(self, name: &str, count: u32) -> Self {
        if count == 0 {
            self
        } else {
            self.fact(name, &count)
        }
    }
}

/// Columns that are bookkeeping, not something the user set. What they
/// record is in the action itself (deleted, restored, done).
const UNSHOWN: &[&str] = &[
    "completed_at",
    "created_at",
    "deleted_at",
    "deletion_id",
    "position",
    "purged_at",
];

/// Records an action on synced data from what `writer` wrote. Nothing is
/// recorded when nothing changed and there is nothing else to say.
pub(crate) fn record(writer: &Writer<'_>, note: Note, now: &Now) -> Result<()> {
    if writer.edits().is_empty() && note.facts.is_empty() {
        return Ok(());
    }
    let conn: &Connection = writer.tx();
    let mut note = note;
    let mut changes = Vec::new();
    if let Some((table, id)) = &note.item {
        changes = item_changes(conn, writer.edits(), table, id)?;
        // A repeating task is done or not one day at a time.
        let prefix = format!("{id}:");
        for edit in writer.edits() {
            if edit.table == "task_days"
                && edit.column == "done"
                && let Some(day) = edit.row_id.strip_prefix(&prefix)
            {
                note.facts.push(Fact {
                    name: "day".into(),
                    value: day.to_string(),
                });
            }
        }
    }
    insert(conn, &note, &changes, now)
}

/// Records an action that wrote nothing through a [`Writer`]: unlocking, a
/// backup, a device-local setting.
pub(crate) fn record_plain(conn: &Connection, note: &Note, now: &Now) -> Result<()> {
    insert(conn, note, &[], now)
}

/// Records a change of settings, field by field. Nothing is recorded when
/// nothing changed.
pub(crate) fn record_settings(
    conn: &Connection,
    before: &Settings,
    after: &Settings,
    now: &Now,
) -> Result<()> {
    let (Json::Object(before), Json::Object(after)) = (
        serde_json::to_value(before).map_err(|e| json_error(&e))?,
        serde_json::to_value(after).map_err(|e| json_error(&e))?,
    ) else {
        return Err(Error::Internal("settings are not an object".into()));
    };
    let changes: Vec<FieldChange> = after
        .iter()
        .filter(|(field, value)| before.get(*field) != Some(value))
        .map(|(field, value)| FieldChange {
            field: field.clone(),
            before: before.get(field).and_then(shown),
            after: shown(value),
        })
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    insert(conn, &Note::new(Action::SettingsChanged), &changes, now)
}

/// The latest entries before the one with id `before` (or the latest of
/// all), newest first, at most `limit`.
pub fn list(
    conn: &Connection,
    before: Option<u32>,
    limit: u32,
    now: &Now,
) -> Result<Vec<Activity>> {
    let mut statement = conn.prepare(
        "SELECT id, at, action, title, details, actor FROM audit_log
          WHERE ?1 IS NULL OR id < ?1
          ORDER BY id DESC
          LIMIT ?2",
    )?;
    let rows = statement.query_map(params![before, limit], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
        ))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, at, action, title, details, actor) = row?;
        // An entry this version cannot read (written by a newer one) is skipped.
        let Ok(action) = serde_json::from_value::<Action>(Json::String(action)) else {
            continue;
        };
        let details: Details = serde_json::from_str(&details).unwrap_or_default();
        let moment = Timestamp::from_millisecond(at)
            .map_err(|e| Error::Internal(format!("bad audit time {at}: {e}")))?
            .to_zoned_datetime(now.zone().clone());
        entries.push(Activity {
            id,
            date: moment.date().to_string(),
            time: moment.time().strftime("%H:%M").to_string(),
            action,
            actor: (!actor.is_empty()).then_some(actor),
            title,
            changes: details.changes,
            facts: details.facts,
        });
    }
    Ok(entries)
}

/// Erases what the entries about an item say, when its content is erased.
pub(crate) fn forget(conn: &Connection, table: &str, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE audit_log SET title = '', details = '{}' WHERE item_table = ?1 AND item_id = ?2",
        params![table, id],
    )?;
    Ok(())
}

/// Deletes the entries older than [`RETENTION_DAYS`]. Returns how many.
pub(crate) fn prune(conn: &Connection, now: &Now) -> Result<usize> {
    let cutoff = now.millis() - i64::from(RETENTION_DAYS) * DAY_MILLIS;
    Ok(conn.execute("DELETE FROM audit_log WHERE at < ?1", params![cutoff])?)
}

/// The whole log, as stored, to carry it over to a restored database.
#[derive(Debug)]
pub(crate) struct Saved(Vec<SavedRow>);

#[derive(Debug)]
struct SavedRow {
    id: i64,
    at: i64,
    action: String,
    item_table: Option<String>,
    item_id: Option<String>,
    title: String,
    details: String,
    actor: String,
}

pub(crate) fn take(conn: &Connection) -> Result<Saved> {
    let mut statement = conn.prepare(
        "SELECT id, at, action, item_table, item_id, title, details, actor
           FROM audit_log ORDER BY id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(SavedRow {
                id: row.get(0)?,
                at: row.get(1)?,
                action: row.get(2)?,
                item_table: row.get(3)?,
                item_id: row.get(4)?,
                title: row.get(5)?,
                details: row.get(6)?,
                actor: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Saved(rows))
}

/// Replaces the log with one taken from another database.
pub(crate) fn put(conn: &Connection, saved: &Saved) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM audit_log", [])?;
    for row in &saved.0 {
        tx.execute(
            "INSERT INTO audit_log (id, at, action, item_table, item_id, title, details, actor)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.id,
                row.at,
                row.action,
                row.item_table,
                row.item_id,
                row.title,
                row.details,
                row.actor
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Details {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changes: Vec<FieldChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    facts: Vec<Fact>,
}

fn insert(conn: &Connection, note: &Note, changes: &[FieldChange], now: &Now) -> Result<()> {
    let (table, id) = match &note.item {
        Some((table, id)) => (Some(*table), Some(id.as_str())),
        None => (None, None),
    };
    let title = match (table, id) {
        (Some(table), Some(id)) => title_of(conn, table, id)?,
        _ => String::new(),
    };
    let action = serde_json::to_value(note.action).map_err(|e| json_error(&e))?;
    let details = serde_json::to_string(&Details {
        changes: changes.to_vec(),
        facts: note.facts.clone(),
    })
    .map_err(|e| json_error(&e))?;
    conn.execute(
        "INSERT INTO audit_log (at, action, item_table, item_id, title, details, actor)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            now.millis(),
            action.as_str().unwrap_or_default(),
            table,
            id,
            title,
            details,
            note.actor.as_deref().unwrap_or_default()
        ],
    )?;
    Ok(())
}

fn json_error(error: &serde_json::Error) -> Error {
    Error::Internal(format!("audit log JSON: {error}"))
}

/// What the user calls an item: a task's or event's title, anything else's name.
fn title_of(conn: &Connection, table: &str, id: &str) -> Result<String> {
    let sql = match table {
        "tasks" => "SELECT title FROM tasks WHERE id = ?1",
        "events" => "SELECT title FROM events WHERE id = ?1",
        "spaces" => "SELECT name FROM spaces WHERE id = ?1",
        "tags" => "SELECT name FROM tags WHERE id = ?1",
        "feeds" => "SELECT name FROM feeds WHERE id = ?1",
        other => return Err(Error::Internal(format!("{other} has no title"))),
    };
    Ok(conn
        .query_row(sql, params![id], |row| row.get::<_, String>(0))
        .optional()?
        .unwrap_or_default())
}

/// The fields of one item that `edits` changed, each once with its first
/// value and its last, references shown by name, and its tags as one field.
fn item_changes(
    conn: &Connection,
    edits: &[Edit],
    table: &str,
    id: &str,
) -> Result<Vec<FieldChange>> {
    let mut fields: Vec<(&'static str, Json, Json)> = Vec::new();
    for edit in edits {
        if edit.table != table || edit.row_id != id || UNSHOWN.contains(&edit.column) {
            continue;
        }
        match fields
            .iter_mut()
            .find(|(column, _, _)| *column == edit.column)
        {
            Some((_, _, after)) => after.clone_from(&edit.after),
            None => fields.push((edit.column, edit.before.clone(), edit.after.clone())),
        }
    }

    let mut changes = Vec::new();
    for (column, before, after) in fields {
        if before == after {
            continue;
        }
        let (before, after) = match column {
            "space_id" => (
                named(conn, "spaces", &before)?,
                named(conn, "spaces", &after)?,
            ),
            "event_id" => (
                named(conn, "events", &before)?,
                named(conn, "events", &after)?,
            ),
            "due_at_cfp" => (yes_no(&before), yes_no(&after)),
            // A calendar's address is a secret; its host is all that is kept.
            "url" if table == "feeds" => (host(&before), host(&after)),
            _ => (shown(&before), shown(&after)),
        };
        changes.push(FieldChange {
            field: column.to_string(),
            before,
            after,
        });
    }
    if let Some(tags) = tag_change(conn, edits, id)? {
        changes.push(tags);
    }
    Ok(changes)
}

/// The item's tags before and after, by name, if they changed.
fn tag_change(conn: &Connection, edits: &[Edit], id: &str) -> Result<Option<FieldChange>> {
    let prefix = format!("{id}:");
    let toggled: Vec<(&str, bool)> = edits
        .iter()
        .filter(|edit| edit.table == "item_tags" && edit.column == "tagged")
        .filter_map(|edit| {
            let tag = edit.row_id.strip_prefix(&prefix)?;
            Some((tag, edit.after == 1))
        })
        .collect();
    if toggled.is_empty() {
        return Ok(None);
    }

    let mut statement = conn.prepare(
        "SELECT tag_id FROM item_tags WHERE item_id = ?1 AND tagged = 1 ORDER BY tag_id",
    )?;
    let now_tagged = statement
        .query_map(params![id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut was_tagged = now_tagged.clone();
    for (tag, tagged) in &toggled {
        if *tagged {
            was_tagged.retain(|existing| existing != tag);
        } else if !was_tagged.iter().any(|existing| existing == tag) {
            was_tagged.push((*tag).to_string());
        }
    }
    if was_tagged.iter().collect::<std::collections::BTreeSet<_>>()
        == now_tagged.iter().collect::<std::collections::BTreeSet<_>>()
    {
        return Ok(None);
    }
    Ok(Some(FieldChange {
        field: "tags".into(),
        before: tag_names(conn, &was_tagged)?,
        after: tag_names(conn, &now_tagged)?,
    }))
}

fn tag_names(conn: &Connection, ids: &[String]) -> Result<Option<String>> {
    let mut names = Vec::new();
    for id in ids {
        names.push(title_of(conn, "tags", id)?);
    }
    names.sort();
    Ok((!names.is_empty()).then(|| names.join(", ")))
}

/// A reference shown by the name of what it points at.
fn named(conn: &Connection, table: &str, id: &Json) -> Result<Option<String>> {
    match id {
        Json::String(id) if !id.is_empty() => {
            let name = title_of(conn, table, id)?;
            Ok(Some(if name.is_empty() { id.clone() } else { name }))
        }
        _ => Ok(None),
    }
}

/// The host of a calendar's address: the one part that is safe to keep.
fn host(url: &Json) -> Option<String> {
    let host = crate::feeds::host_of(url.as_str()?);
    (!host.is_empty()).then(|| host.to_string())
}

fn yes_no(value: &Json) -> Option<String> {
    match value {
        Json::Null => None,
        Json::Number(number) if number.as_i64() == Some(0) => Some("no".into()),
        Json::Bool(false) => Some("no".into()),
        _ => Some("yes".into()),
    }
}

/// A value as text: strings as they are, nothing for null or an empty string.
fn shown(value: &Json) -> Option<String> {
    match value {
        Json::Null => None,
        Json::String(text) if text.is_empty() => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}
