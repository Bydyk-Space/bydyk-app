//! Shared fixtures for unit tests that need a real database.

use rusqlite::Connection;

use crate::changes::Writer;
use crate::dates::Now;
use crate::error::Result;
use crate::hlc::Clock;
use crate::keys::{KEY_LEN, RootKey};
use crate::{db, migrations};

/// An encrypted, fully migrated database in a temporary folder.
pub(crate) struct TestDb {
    _dir: tempfile::TempDir,
    pub(crate) conn: Connection,
    clock: Clock,
}

impl TestDb {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("daybook.db");
        let key = RootKey::from_bytes([5; KEY_LEN]).database_key();
        let mut conn = db::open(&path, &key).expect("open");
        migrations::migrate(&mut conn, &path, &dir.path().join("backups")).expect("migrate");
        Self {
            _dir: dir,
            conn,
            clock: Clock::new("cccccccccccccccccccccccccccccccc", None).expect("clock"),
        }
    }

    pub(crate) fn write<T>(&mut self, edit: impl FnOnce(&mut Writer<'_>) -> Result<T>) -> T {
        let tx = self.conn.transaction().expect("begin");
        let value = edit(&mut Writer::new(&tx, &mut self.clock)).expect("edit");
        tx.commit().expect("commit");
        value
    }

    /// The columns changed for a row, in the order the changes were made.
    pub(crate) fn changed_columns(&self, row_id: &str) -> Vec<String> {
        let mut statement = self
            .conn
            .prepare("SELECT column_name FROM changes WHERE row_id = ?1 ORDER BY hlc")
            .expect("prepare");
        statement
            .query_map([row_id], |row| row.get(0))
            .expect("query")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("rows")
    }

    /// Every value the change log holds, as one string to search in.
    pub(crate) fn change_log_text(&self) -> String {
        let mut statement = self
            .conn
            .prepare("SELECT value FROM changes ORDER BY hlc")
            .expect("prepare");
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("rows")
            .join("\n")
    }
}

pub(crate) fn now(moment: &str) -> Now {
    Now::at(moment.parse().expect("a zoned date-time"))
}
