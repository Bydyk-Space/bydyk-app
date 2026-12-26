//! The Trash: deleted spaces, events, tasks and calendar feeds, restorable
//! for a while.
//!
//! Deleting only marks a row. After [`RETENTION_DAYS`] its content is erased:
//! the text is blanked and the superseded entries in the change log, which
//! still hold the old text, are removed. The emptied row itself stays as a
//! marker so that other devices learn it was deleted.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::Result;

pub const RETENTION_DAYS: u32 = 30;
const DAY_MILLIS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Trash {
    pub spaces: Vec<TrashedSpace>,
    /// Events deleted on their own. Events deleted with their space are
    /// counted on the space and come back with it.
    pub events: Vec<TrashedEvent>,
    /// Tasks deleted on their own. Tasks deleted with their space or event
    /// are counted there and come back with it.
    pub tasks: Vec<TrashedTask>,
    /// Calendar feeds removed on their own. Feeds deleted with their space
    /// come back with it.
    pub feeds: Vec<TrashedFeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TrashedSpace {
    pub id: String,
    pub name: String,
    /// Tasks that were deleted with the space.
    pub task_count: u32,
    /// Events that were deleted with the space.
    pub event_count: u32,
    /// Whole days until the content is erased.
    pub days_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TrashedEvent {
    pub id: String,
    pub title: String,
    /// Tasks that were deleted with the event.
    pub task_count: u32,
    pub days_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TrashedTask {
    pub id: String,
    pub title: String,
    pub days_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TrashedFeed {
    pub id: String,
    pub name: String,
    pub days_left: u32,
}

/// Everything that can still be restored, most recently deleted first.
pub fn list(conn: &Connection, now: &Now) -> Result<Trash> {
    Ok(Trash {
        spaces: spaces(conn, now)?,
        events: events(conn, now)?,
        tasks: tasks(conn, now)?,
        feeds: feeds(conn, now)?,
    })
}

fn spaces(conn: &Connection, now: &Now) -> Result<Vec<TrashedSpace>> {
    let mut statement = conn.prepare(
        "SELECT s.id, s.name, s.deleted_at,
                (SELECT count(*) FROM tasks t
                  WHERE t.deletion_id = s.deletion_id AND t.deleted_at IS NOT NULL),
                (SELECT count(*) FROM events e
                  WHERE e.deletion_id = s.deletion_id AND e.deleted_at IS NOT NULL)
           FROM spaces s
          WHERE s.deleted_at IS NOT NULL AND s.purged_at IS NULL
          ORDER BY s.deleted_at DESC, s.id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(TrashedSpace {
                id: row.get(0)?,
                name: row.get(1)?,
                days_left: days_left(row.get(2)?, now),
                task_count: count(row.get(3)?),
                event_count: count(row.get(4)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn events(conn: &Connection, now: &Now) -> Result<Vec<TrashedEvent>> {
    let mut statement = conn.prepare(
        "SELECT e.id, e.title, e.deleted_at,
                (SELECT count(*) FROM tasks t
                  WHERE t.deletion_id = e.deletion_id AND t.deleted_at IS NOT NULL)
           FROM events e
          WHERE e.deleted_at IS NOT NULL AND e.purged_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM spaces s
                             WHERE s.deletion_id = e.deletion_id AND s.deleted_at IS NOT NULL)
          ORDER BY e.deleted_at DESC, e.id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(TrashedEvent {
                id: row.get(0)?,
                title: row.get(1)?,
                days_left: days_left(row.get(2)?, now),
                task_count: count(row.get(3)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn tasks(conn: &Connection, now: &Now) -> Result<Vec<TrashedTask>> {
    let mut statement = conn.prepare(
        "SELECT t.id, t.title, t.deleted_at
           FROM tasks t
          WHERE t.deleted_at IS NOT NULL AND t.purged_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM spaces s
                             WHERE s.deletion_id = t.deletion_id AND s.deleted_at IS NOT NULL)
            AND NOT EXISTS (SELECT 1 FROM events e
                             WHERE e.deletion_id = t.deletion_id AND e.deleted_at IS NOT NULL)
          ORDER BY t.deleted_at DESC, t.id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(TrashedTask {
                id: row.get(0)?,
                title: row.get(1)?,
                days_left: days_left(row.get(2)?, now),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn feeds(conn: &Connection, now: &Now) -> Result<Vec<TrashedFeed>> {
    let mut statement = conn.prepare(
        "SELECT f.id, f.name, f.deleted_at
           FROM feeds f
          WHERE f.deleted_at IS NOT NULL AND f.purged_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM spaces s
                             WHERE s.deletion_id = f.deletion_id AND s.deleted_at IS NOT NULL)
          ORDER BY f.deleted_at DESC, f.id",
    )?;
    let rows = statement
        .query_map([], |row| {
            let name: String = row.get(1)?;
            Ok(TrashedFeed {
                id: row.get(0)?,
                name: if name.is_empty() {
                    "Calendar feed".to_string()
                } else {
                    name
                },
                days_left: days_left(row.get(2)?, now),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// The two fields that mark a row as deleted. Rows deleted in one action
/// share `deletion_id`, so undoing that action restores exactly those rows.
pub(crate) fn deleted(now: &Now, deletion_id: &str) -> [(&'static str, Json); 2] {
    [
        ("deleted_at", json!(now.millis())),
        ("deletion_id", json!(deletion_id)),
    ]
}

/// The same two fields, cleared.
pub(crate) fn restored() -> [(&'static str, Json); 2] {
    [("deleted_at", Json::Null), ("deletion_id", Json::Null)]
}

fn count(rows: i64) -> u32 {
    u32::try_from(rows).unwrap_or(u32::MAX)
}

/// Erases the content of everything deleted more than [`RETENTION_DAYS`] ago.
/// Returns how many rows were erased.
pub(crate) fn purge_expired(writer: &mut Writer<'_>, now: &Now) -> Result<u32> {
    let cutoff = now.millis() - i64::from(RETENTION_DAYS) * DAY_MILLIS;
    let purged = json!(now.millis());
    let mut erased = 0_u32;

    for id in expired(writer.tx(), "tasks", cutoff)? {
        let blank: [(&str, Json); 7] = [
            ("title", json!("")),
            ("notes", json!("")),
            ("due_date", Json::Null),
            ("due_time", Json::Null),
            ("due_zone", Json::Null),
            ("start_date", Json::Null),
            ("purged_at", purged.clone()),
        ];
        writer.set("tasks", &id, &blank)?;
        forget_history(writer.tx(), "tasks", &id)?;
        crate::audit::forget(writer.tx(), "tasks", &id)?;
        erased = erased.saturating_add(1);
    }
    for id in expired(writer.tx(), "events", cutoff)? {
        let blank: [(&str, Json); 9] = [
            ("title", json!("")),
            ("notes", json!("")),
            ("location", json!("")),
            ("start_date", Json::Null),
            ("end_date", Json::Null),
            ("start_time", Json::Null),
            ("end_time", Json::Null),
            ("zone", Json::Null),
            ("purged_at", purged.clone()),
        ];
        writer.set("events", &id, &blank)?;
        forget_history(writer.tx(), "events", &id)?;
        crate::audit::forget(writer.tx(), "events", &id)?;
        erased = erased.saturating_add(1);
    }
    for id in expired(writer.tx(), "feeds", cutoff)? {
        let blank: [(&str, Json); 3] = [
            ("name", json!("")),
            ("url", json!("")),
            ("purged_at", purged.clone()),
        ];
        writer.set("feeds", &id, &blank)?;
        forget_history(writer.tx(), "feeds", &id)?;
        crate::audit::forget(writer.tx(), "feeds", &id)?;
        crate::feeds::forget_fetched(writer.tx(), &id)?;
        erased = erased.saturating_add(1);
    }
    for id in expired(writer.tx(), "spaces", cutoff)? {
        writer.set(
            "spaces",
            &id,
            &[("name", json!("")), ("purged_at", purged.clone())],
        )?;
        forget_history(writer.tx(), "spaces", &id)?;
        crate::audit::forget(writer.tx(), "spaces", &id)?;
        erased = erased.saturating_add(1);
    }
    Ok(erased)
}

fn expired(conn: &Connection, table: &'static str, cutoff: i64) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT id FROM {table}
          WHERE deleted_at IS NOT NULL AND deleted_at < ?1 AND purged_at IS NULL"
    );
    let mut statement = conn.prepare(&sql)?;
    let ids = statement
        .query_map([cutoff], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// Drops every change to a row except the latest for each field. The latest
/// ones are all that "latest edit wins" ever consults; the rest only held
/// the content being erased.
fn forget_history(conn: &Connection, table: &str, row_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM changes
          WHERE table_name = ?1 AND row_id = ?2
            AND hlc NOT IN (SELECT max(hlc) FROM changes
                             WHERE table_name = ?1 AND row_id = ?2
                             GROUP BY column_name)",
        params![table, row_id],
    )?;
    Ok(())
}

fn days_left(deleted_at: i64, now: &Now) -> u32 {
    let erase_at = deleted_at.saturating_add(i64::from(RETENTION_DAYS) * DAY_MILLIS);
    let remaining = erase_at.saturating_sub(now.millis()).max(0);
    // Round up: something erased in an hour still has "1 day" left, not 0.
    u32::try_from(remaining.saturating_add(DAY_MILLIS - 1) / DAY_MILLIS).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{self, NewTask, TaskEdit};
    use crate::testing::{TestDb, now};

    #[test]
    fn erasing_removes_the_text_from_the_row_and_from_the_change_log() {
        let mut db = TestDb::new();
        let created = now("2026-12-14T10:00:00+02:00[Europe/Kyiv]");
        let new = NewTask {
            title: "First secret title".into(),
            ..NewTask::default()
        };
        let id = db.write(|w| tasks::create(w, &new, &created));
        let edit = TaskEdit {
            title: "Second secret title".into(),
            notes: "Secret notes".into(),
            tags: vec![crate::ids::HOME_SPACE_ID.into()],
            due: None,
            start_date: None,
            work: None,
            repeat: None,
            event_id: None,
            reminders: Vec::new(),
            due_at_cfp: false,
        };
        db.write(|w| tasks::update(w, &id, &edit));
        db.write(|w| tasks::delete(w, &id, &created));
        assert!(db.change_log_text().contains("First secret title"));

        let later = now("2027-01-20T10:00:00+02:00[Europe/Kyiv]");
        assert_eq!(db.write(|w| purge_expired(w, &later)), 1);

        let (title, notes, deleted): (String, String, bool) = db
            .conn
            .query_row(
                "SELECT title, notes, deleted_at IS NOT NULL FROM tasks WHERE id = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("the emptied row stays as a marker");
        assert_eq!((title.as_str(), notes.as_str(), deleted), ("", "", true));

        let log = db.change_log_text();
        assert!(!log.contains("secret"), "no trace of the text: {log}");
        assert!(!log.contains("Secret"), "no trace of the text: {log}");
        // The deletion itself is still recorded, for other devices.
        assert!(db.changed_columns(&id).contains(&"deleted_at".to_string()));
    }

    #[test]
    fn days_left_counts_down_and_rounds_up() {
        let deleted = now("2026-12-14T10:00:00+02:00[Europe/Kyiv]");
        let at = |moment: &str| days_left(deleted.millis(), &now(moment));
        assert_eq!(at("2026-12-14T10:00:00+02:00[Europe/Kyiv]"), 30);
        assert_eq!(at("2026-12-14T10:00:01+02:00[Europe/Kyiv]"), 30);
        assert_eq!(at("2026-12-15T10:00:01+02:00[Europe/Kyiv]"), 29);
        assert_eq!(at("2027-01-13T09:00:00+02:00[Europe/Kyiv]"), 1);
        assert_eq!(at("2027-01-13T11:00:00+02:00[Europe/Kyiv]"), 0);
    }
}
