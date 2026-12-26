//! Field-level change tracking: the single path for writing synced data.
//!
//! Every edit to a synced table goes through [`Writer`]. It records one change
//! per field in the `changes` table and applies it to the row. Sync will later
//! ship those changes between devices and feed incoming ones to
//! [`apply_remote`], which uses the same rule: for each cell, the change with
//! the highest clock stamp wins. Two devices editing different fields of one
//! row therefore both keep their edit, and every device ends with the same row
//! whatever order the changes arrive in.
//!
//! Deleting is an edit too: it sets `deleted_at`, and restoring clears it. Rows
//! are never removed, which is what makes delete undoable and mergeable.

use rusqlite::types::Value as SqlValue;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::Value as Json;

use crate::error::{Error, Result};
use crate::hlc::{Clock, Hlc, now_millis};

#[derive(Debug)]
pub struct TableSpec {
    pub name: &'static str,
    /// Columns that can be written, not counting `id`.
    pub columns: &'static [&'static str],
}

/// Every synced table and its writable columns. Table and column names are
/// placed into SQL text, so nothing outside this list is ever accepted.
pub const SYNCED_TABLES: &[TableSpec] = &[
    TableSpec {
        name: "spaces",
        columns: &[
            "name",
            "icon",
            "position",
            "created_at",
            "deleted_at",
            "deletion_id",
            "purged_at",
        ],
    },
    TableSpec {
        name: "tags",
        columns: &[
            "space_id",
            "name",
            "color",
            "position",
            "created_at",
            "deleted_at",
        ],
    },
    TableSpec {
        name: "item_tags",
        columns: &["item_id", "tag_id", "tagged"],
    },
    TableSpec {
        name: "tasks",
        columns: &[
            "space_id",
            "title",
            "notes",
            "due_date",
            "due_time",
            "due_zone",
            "start_date",
            "work_date",
            "work_time",
            "work_zone",
            "repeat",
            "completed_at",
            "position",
            "event_id",
            "reminders",
            "due_at_cfp",
            "created_at",
            "deleted_at",
            "deletion_id",
            "purged_at",
        ],
    },
    TableSpec {
        name: "feeds",
        columns: &[
            "space_id",
            "name",
            "url",
            "email",
            "reminder_minutes",
            "created_at",
            "deleted_at",
            "deletion_id",
            "purged_at",
        ],
    },
    TableSpec {
        name: "events",
        columns: &[
            "space_id",
            "title",
            "notes",
            "location",
            "start_date",
            "end_date",
            "start_time",
            "end_time",
            "zone",
            "event_type",
            "conference_status",
            "reminders",
            "cfp_date",
            "cfp_time",
            "cfp_zone",
            "created_at",
            "deleted_at",
            "deletion_id",
            "purged_at",
        ],
    },
    TableSpec {
        name: "task_days",
        columns: &["task_id", "day", "done"],
    },
];

const DELETED_AT: &str = "deleted_at";

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub hlc: Hlc,
    pub table: String,
    pub row_id: String,
    pub column: String,
    pub value: Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The change is now the cell's value.
    Applied,
    /// Recorded, but a later edit to the same cell already exists.
    Superseded,
    /// This exact change was already in the log.
    AlreadyKnown,
}

/// Records and applies local edits inside one transaction.
#[derive(Debug)]
pub struct Writer<'a> {
    tx: &'a Transaction<'a>,
    clock: &'a mut Clock,
    edits: Vec<Edit>,
}

/// One cell written through a [`Writer`], with its value before and after,
/// for the audit log.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edit {
    pub(crate) table: &'static str,
    pub(crate) row_id: String,
    pub(crate) column: &'static str,
    pub(crate) before: Json,
    pub(crate) after: Json,
}

impl<'a> Writer<'a> {
    pub fn new(tx: &'a Transaction<'a>, clock: &'a mut Clock) -> Self {
        Self {
            tx,
            clock,
            edits: Vec::new(),
        }
    }

    /// The cells written so far whose value changed, in order.
    pub(crate) fn edits(&self) -> &[Edit] {
        &self.edits
    }

    /// The transaction, for reading what the edits should be based on.
    pub fn tx(&self) -> &Transaction<'a> {
        self.tx
    }

    /// Sets fields on a row, creating the row if it does not exist yet.
    pub fn set(&mut self, table: &str, row_id: &str, fields: &[(&str, Json)]) -> Result<()> {
        for (column, value) in fields {
            let (table_name, column_name) = checked_names(table, column)?;
            let before = cell(self.tx, table_name, row_id, column_name)?;
            if before != stored(value) {
                self.edits.push(Edit {
                    table: table_name,
                    row_id: row_id.to_string(),
                    column: column_name,
                    before,
                    after: value.clone(),
                });
            }
            let change = Change {
                hlc: self.clock.tick(),
                table: table.to_string(),
                row_id: row_id.to_string(),
                column: (*column).to_string(),
                value: value.clone(),
            };
            apply(self.tx, &change)?;
        }
        Ok(())
    }

    /// Soft-deletes a row.
    pub fn delete(&mut self, table: &str, row_id: &str) -> Result<()> {
        self.set(table, row_id, &[(DELETED_AT, Json::from(now_millis()))])
    }

    /// Undoes a soft delete.
    pub fn restore(&mut self, table: &str, row_id: &str) -> Result<()> {
        self.set(table, row_id, &[(DELETED_AT, Json::Null)])
    }
}

/// Merges a change that came from another device.
pub fn apply_remote(tx: &Transaction<'_>, clock: &mut Clock, change: &Change) -> Result<Outcome> {
    clock.observe(&change.hlc);
    apply(tx, change)
}

/// The highest stamp in the log, used to restart the clock.
pub fn latest_stamp(conn: &rusqlite::Connection) -> Result<Option<Hlc>> {
    let text: Option<String> =
        conn.query_row("SELECT max(hlc) FROM changes", [], |row| row.get(0))?;
    text.as_deref().map(Hlc::parse).transpose()
}

fn apply(tx: &Transaction<'_>, change: &Change) -> Result<Outcome> {
    let (table, column) = checked_names(&change.table, &change.column)?;
    let sql_value = to_sql_value(&change.value)?;
    let stamp = change.hlc.to_string();

    let inserted = tx.execute(
        "INSERT OR IGNORE INTO changes (hlc, table_name, row_id, column_name, value)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            stamp,
            table,
            change.row_id,
            column,
            change.value.to_string()
        ],
    )?;
    if inserted == 0 {
        return Ok(Outcome::AlreadyKnown);
    }

    tx.execute(
        &format!("INSERT OR IGNORE INTO {table} (id) VALUES (?1)"),
        params![change.row_id],
    )?;

    let newest: Option<String> = tx
        .query_row(
            "SELECT max(hlc) FROM changes
             WHERE table_name = ?1 AND row_id = ?2 AND column_name = ?3",
            params![table, change.row_id, column],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    if newest.as_deref() != Some(stamp.as_str()) {
        return Ok(Outcome::Superseded);
    }

    tx.execute(
        &format!("UPDATE {table} SET {column} = ?1 WHERE id = ?2"),
        params![sql_value, change.row_id],
    )?;
    Ok(Outcome::Applied)
}

/// A value as it reads back once stored: a flag is kept as 0 or 1.
fn stored(value: &Json) -> Json {
    match value {
        Json::Bool(flag) => Json::from(i64::from(*flag)),
        other => other.clone(),
    }
}

/// A cell's current value as JSON. A row that does not exist yet is created
/// first, so a new row's cells start from the schema's defaults and only
/// what differs from them counts as changed.
fn cell(
    tx: &Transaction<'_>,
    table: &'static str,
    row_id: &str,
    column: &'static str,
) -> Result<Json> {
    tx.execute(
        &format!("INSERT OR IGNORE INTO {table} (id) VALUES (?1)"),
        params![row_id],
    )?;
    let value: SqlValue = tx.query_row(
        &format!("SELECT {column} FROM {table} WHERE id = ?1"),
        params![row_id],
        |row| row.get(0),
    )?;
    Ok(match value {
        SqlValue::Null => Json::Null,
        SqlValue::Integer(integer) => Json::from(integer),
        SqlValue::Real(real) => Json::from(real),
        SqlValue::Text(text) => Json::from(text),
        SqlValue::Blob(_) => {
            return Err(Error::Internal(format!("{table}.{column} holds a blob")));
        }
    })
}

/// Returns the registry's own `&'static str` names, so only those reach SQL text.
fn checked_names(table: &str, column: &str) -> Result<(&'static str, &'static str)> {
    let spec = SYNCED_TABLES
        .iter()
        .find(|spec| spec.name == table)
        .ok_or_else(|| Error::Internal(format!("{table:?} is not a synced table")))?;
    let column = spec
        .columns
        .iter()
        .find(|name| **name == column)
        .ok_or_else(|| Error::Internal(format!("{table}.{column} is not a synced column")))?;
    Ok((spec.name, column))
}

fn to_sql_value(value: &Json) -> Result<SqlValue> {
    match value {
        Json::Null => Ok(SqlValue::Null),
        Json::Bool(flag) => Ok(SqlValue::Integer(i64::from(*flag))),
        Json::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Ok(SqlValue::Integer(integer))
            } else if let Some(real) = number.as_f64() {
                Ok(SqlValue::Real(real))
            } else {
                Err(Error::Internal(format!("number out of range: {number}")))
            }
        }
        Json::String(text) => Ok(SqlValue::Text(text.clone())),
        Json::Array(_) | Json::Object(_) => Err(Error::Internal(
            "a field value must be a single value, not a list or object".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use serde_json::json;

    use super::*;
    use crate::db;
    use crate::keys::{KEY_LEN, RootKey};
    use crate::migrations;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const ROW: &str = "0193b2c4-d5e6-7000-8000-000000000042";

    struct Device {
        _dir: tempfile::TempDir,
        conn: Connection,
        clock: Clock,
    }

    impl Device {
        fn new(id: &str) -> Self {
            let dir = tempfile::tempdir().expect("tempdir");
            let path = dir.path().join("bydyk.db");
            let key = RootKey::from_bytes([9; KEY_LEN]).database_key();
            let mut conn = db::open(&path, &key).expect("open");
            migrations::migrate(&mut conn, &path, &dir.path().join("backups")).expect("migrate");
            Self {
                _dir: dir,
                conn,
                clock: Clock::new(id, None).expect("clock"),
            }
        }

        fn write(&mut self, edit: impl FnOnce(&mut Writer<'_>) -> Result<()>) {
            let tx = self.conn.transaction().expect("begin");
            edit(&mut Writer::new(&tx, &mut self.clock)).expect("edit");
            tx.commit().expect("commit");
        }

        fn receive(&mut self, changes: &[Change]) -> Vec<Outcome> {
            let tx = self.conn.transaction().expect("begin");
            let outcomes = changes
                .iter()
                .map(|change| apply_remote(&tx, &mut self.clock, change).expect("apply"))
                .collect();
            tx.commit().expect("commit");
            outcomes
        }

        fn log(&self) -> Vec<Change> {
            let mut statement = self
                .conn
                .prepare(
                    "SELECT hlc, table_name, row_id, column_name, value FROM changes ORDER BY hlc",
                )
                .expect("prepare");
            statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })
                .expect("query")
                .map(|row| {
                    let (hlc, table, row_id, column, value) = row.expect("row");
                    Change {
                        hlc: Hlc::parse(&hlc).expect("stamp"),
                        table,
                        row_id,
                        column,
                        value: serde_json::from_str(&value).expect("json"),
                    }
                })
                .collect()
        }

        /// `(name, created_at, deleted_at)` of the test row.
        fn row(&self) -> Option<(String, Option<i64>, Option<i64>)> {
            self.conn
                .query_row(
                    "SELECT name, created_at, deleted_at FROM spaces WHERE id = ?1",
                    [ROW],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .expect("query")
        }
    }

    /// The rule that keeps upgrades from ever needing the user: in a synced
    /// table nothing but the id is required by the database. A row can exist
    /// with any of its fields missing (sync fills it in one field at a
    /// time), and a migration can add a column without asking for a value.
    /// What a task or an event must have is checked by the engine when it is
    /// written, not by the schema.
    #[test]
    fn nothing_but_the_id_is_required_by_the_schema_of_a_synced_table() {
        let db = crate::testing::TestDb::new();
        for table in SYNCED_TABLES {
            let mut statement = db
                .conn
                .prepare(&format!("PRAGMA table_info({})", table.name))
                .expect("prepare");
            let columns = statement
                .query_map([], |row| {
                    let name: String = row.get(1)?;
                    let not_null: bool = row.get(3)?;
                    let default: Option<String> = row.get(4)?;
                    Ok((name, not_null, default))
                })
                .expect("query")
                .collect::<rusqlite::Result<Vec<_>>>()
                .expect("columns");
            assert!(!columns.is_empty(), "{} does not exist", table.name);

            for (name, not_null, default) in &columns {
                if name == "id" {
                    continue;
                }
                assert!(
                    !not_null || default.is_some(),
                    "{}.{name} is required and has no default",
                    table.name
                );
                assert!(
                    table.columns.contains(&name.as_str()),
                    "{}.{name} is not registered for sync",
                    table.name
                );
            }
            for registered in table.columns {
                assert!(
                    columns.iter().any(|(name, ..)| name == registered),
                    "{}.{registered} is registered but not in the schema",
                    table.name
                );
            }
        }
    }

    /// The other half of the rule: a row that has only its id, as one
    /// half-arrived from another device would, breaks no list.
    #[test]
    fn a_row_with_only_its_id_breaks_nothing() {
        let db = crate::testing::TestDb::new();
        for table in SYNCED_TABLES {
            db.conn
                .execute(
                    &format!("INSERT INTO {} (id) VALUES ('bare')", table.name),
                    [],
                )
                .expect("a row with only an id");
        }
        let now = crate::dates::Now::system();
        crate::spaces::list(&db.conn).expect("spaces");
        crate::tasks::in_space(&db.conn, crate::ids::HOME_SPACE_ID, true, &now).expect("tasks");
        crate::events::list(&db.conn, &now).expect("events");
        crate::feeds::list(&db.conn, &now).expect("feeds");
        crate::trash::list(&db.conn, &now).expect("trash");
        crate::reminders::take(&db.conn, &now).expect("reminders");
        let shown = crate::agenda::Shown {
            hidden_spaces: &[],
            lead_days: 7,
        };
        let today = now.today().to_string();
        crate::agenda::calendar(&db.conn, &shown, &today, &today, &now).expect("calendar");
    }

    #[test]
    fn a_local_edit_creates_the_row_and_logs_each_field() {
        let mut device = Device::new(A);
        device.write(|w| {
            w.set(
                "spaces",
                ROW,
                &[("name", json!("Work")), ("created_at", json!(5))],
            )
        });

        assert_eq!(device.row(), Some(("Work".into(), Some(5), None)));
        let log = device.log();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].column, "name");
        assert_eq!(log[1].column, "created_at");
        assert!(log[0].hlc < log[1].hlc);
    }

    #[test]
    fn delete_is_soft_and_can_be_undone() {
        let mut device = Device::new(A);
        device.write(|w| w.set("spaces", ROW, &[("name", json!("Work"))]));

        device.write(|w| w.delete("spaces", ROW));
        let (name, _, deleted_at) = device.row().expect("the row is still there");
        assert_eq!(name, "Work");
        assert!(deleted_at.is_some());

        device.write(|w| w.restore("spaces", ROW));
        assert_eq!(device.row().expect("row").2, None);
    }

    #[test]
    fn unknown_tables_and_columns_are_refused() {
        let mut device = Device::new(A);
        let tx = device.conn.transaction().expect("begin");
        let mut writer = Writer::new(&tx, &mut device.clock);
        assert!(
            writer
                .set("local_settings", "x", &[("value", json!("1"))])
                .is_err()
        );
        assert!(
            writer
                .set("spaces", ROW, &[("id", json!("other"))])
                .is_err()
        );
        assert!(
            writer
                .set("spaces; DROP TABLE spaces", ROW, &[("name", json!("x"))])
                .is_err()
        );
        assert!(
            writer
                .set("spaces", ROW, &[("name", json!(["a"]))])
                .is_err()
        );
    }

    #[test]
    fn edits_to_different_fields_on_two_devices_both_survive() {
        let mut a = Device::new(A);
        let mut b = Device::new(B);
        a.write(|w| {
            w.set(
                "spaces",
                ROW,
                &[("name", json!("Work")), ("created_at", json!(1))],
            )
        });
        b.receive(&a.log());

        a.write(|w| w.set("spaces", ROW, &[("name", json!("Work (renamed on A)"))]));
        b.write(|w| w.set("spaces", ROW, &[("created_at", json!(99))]));

        let (from_a, from_b) = (a.log(), b.log());
        a.receive(&from_b);
        b.receive(&from_a);

        let expected = Some(("Work (renamed on A)".to_string(), Some(99), None));
        assert_eq!(a.row(), expected);
        assert_eq!(b.row(), expected);
    }

    #[test]
    fn the_later_edit_to_the_same_field_wins_in_any_arrival_order() {
        let mut a = Device::new(A);
        let mut b = Device::new(B);
        a.write(|w| w.set("spaces", ROW, &[("name", json!("first"))]));
        b.receive(&a.log());
        // B has seen A's edit, so B's edit is stamped after it.
        b.write(|w| w.set("spaces", ROW, &[("name", json!("second"))]));

        let changes = b.log();
        let mut in_order = Device::new(A);
        in_order.receive(&changes);
        let mut reversed = Device::new(A);
        let backwards: Vec<Change> = changes.iter().rev().cloned().collect();
        let outcomes = reversed.receive(&backwards);

        assert_eq!(outcomes, vec![Outcome::Applied, Outcome::Superseded]);
        assert_eq!(in_order.row().expect("row").0, "second");
        assert_eq!(reversed.row().expect("row").0, "second");
    }

    #[test]
    fn receiving_the_same_change_twice_is_harmless() {
        let mut a = Device::new(A);
        a.write(|w| w.set("spaces", ROW, &[("name", json!("Work"))]));
        let changes = a.log();

        let mut b = Device::new(B);
        assert_eq!(b.receive(&changes), vec![Outcome::Applied]);
        assert_eq!(b.receive(&changes), vec![Outcome::AlreadyKnown]);
        assert_eq!(b.log().len(), 1);
    }

    #[test]
    fn a_delete_on_one_device_and_an_edit_on_another_merge() {
        let mut a = Device::new(A);
        let mut b = Device::new(B);
        a.write(|w| w.set("spaces", ROW, &[("name", json!("Work"))]));
        b.receive(&a.log());

        a.write(|w| w.delete("spaces", ROW));
        b.write(|w| w.set("spaces", ROW, &[("name", json!("Renamed"))]));
        let (from_a, from_b) = (a.log(), b.log());
        a.receive(&from_b);
        b.receive(&from_a);

        // Both keep the rename and both see the row as deleted; restoring it
        // brings back the renamed row.
        assert_eq!(a.row(), b.row());
        let (name, _, deleted_at) = a.row().expect("row");
        assert_eq!(name, "Renamed");
        assert!(deleted_at.is_some());
    }

    #[test]
    fn the_clock_restarts_after_the_log() {
        let mut device = Device::new(A);
        device.write(|w| w.set("spaces", ROW, &[("name", json!("Work"))]));
        let latest = latest_stamp(&device.conn).expect("query").expect("a stamp");
        assert_eq!(latest, device.log()[0].hlc);

        let empty = Device::new(B);
        assert_eq!(latest_stamp(&empty.conn).expect("query"), None);
    }
}
