//! Schema migrations.
//!
//! Migrations are numbered, embedded in the binary, and only ever go forward.
//! The schema version is SQLite's `user_version`. Before an existing database
//! is upgraded, a copy of the file is put in the backups folder; the copy is
//! encrypted with the same key as the original.
//!
//! An upgrade never asks the user for anything. That holds because of two
//! rules, both checked by tests in `changes.rs`:
//!
//! * In a synced table nothing but `id` is required by the schema: every
//!   other column is nullable or has a default. A new column therefore never
//!   needs a value for the rows that exist, and a row half-arrived from
//!   another device is still a valid row.
//! * What an item must have (a title, dates that fit together) is checked by
//!   the engine when the item is written, and reading copes with rows that
//!   lack it. The schema is not where "required" lives, and neither is the
//!   window: it only shows what the engine will refuse.
//!
//! A migration that changes what stored data means (a rename, one field
//! becoming another) rewrites the data itself, in SQL, change log included.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::backups;
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Append only. Never edit or reorder a migration that has shipped.
///
/// The first is the schema of the first release, 0.1.0: the migrations made
/// during development were folded into it before anything shipped. Each
/// change after it is a new migration, with a test that a database holding
/// data from the version before is carried over.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "baseline",
        sql: include_str!("../migrations/0001_baseline.sql"),
    },
    Migration {
        version: 2,
        name: "home",
        sql: include_str!("../migrations/0002_home.sql"),
    },
    Migration {
        version: 3,
        name: "audit_log",
        sql: include_str!("../migrations/0003_audit_log.sql"),
    },
    Migration {
        version: 4,
        name: "audit_actor",
        sql: include_str!("../migrations/0004_audit_actor.sql"),
    },
];

const BACKUPS_TO_KEEP: usize = 5;
const BACKUP_PREFIX: &str = "bydyk-schema";

#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub from: u32,
    pub to: u32,
    pub backup: Option<PathBuf>,
}

pub fn migrate(conn: &mut Connection, db_path: &Path, backup_dir: &Path) -> Result<Report> {
    migrate_with(conn, db_path, backup_dir, MIGRATIONS)
}

pub fn migrate_with(
    conn: &mut Connection,
    db_path: &Path,
    backup_dir: &Path,
    migrations: &[Migration],
) -> Result<Report> {
    let latest = migrations.last().map_or(0, |m| m.version);
    let current = schema_version(conn)?;

    if current > latest {
        return Err(Error::DatabaseTooNew {
            found: current,
            supported: latest,
        });
    }
    if current == latest {
        return Ok(Report {
            from: current,
            to: current,
            backup: None,
        });
    }

    // A brand-new database has nothing worth copying.
    let backup = if current > 0 {
        Some(back_up(conn, db_path, backup_dir, current)?)
    } else {
        None
    };

    for migration in migrations.iter().filter(|m| m.version > current) {
        log::info!(
            "applying migration {} ({})",
            migration.version,
            migration.name
        );
        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        tx.pragma_update(None, "user_version", migration.version)?;
        tx.commit()?;
    }

    Ok(Report {
        from: current,
        to: latest,
        backup,
    })
}

pub fn schema_version(conn: &Connection) -> Result<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn back_up(conn: &Connection, db_path: &Path, backup_dir: &Path, version: u32) -> Result<PathBuf> {
    fs::create_dir_all(backup_dir)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let target = backup_dir.join(format!("{BACKUP_PREFIX}{version}-{millis}.db"));
    backups::copy(conn, db_path, &target)?;
    log::info!("backed up the database to {}", target.display());

    backups::keep_newest(backup_dir, BACKUP_PREFIX, BACKUPS_TO_KEEP);
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::keys::{KEY_LEN, RootKey};

    const V1: Migration = Migration {
        version: 1,
        name: "one",
        sql: "CREATE TABLE things (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO things (name) VALUES ('kept');",
    };
    const V2: Migration = Migration {
        version: 2,
        name: "two",
        sql: "ALTER TABLE things ADD COLUMN colour TEXT;",
    };
    const BROKEN: Migration = Migration {
        version: 2,
        name: "broken",
        sql: "ALTER TABLE things ADD COLUMN colour TEXT; THIS IS NOT SQL;",
    };

    struct Fixture {
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().expect("tempdir"),
            }
        }
        fn db_path(&self) -> PathBuf {
            self.dir.path().join("bydyk.db")
        }
        fn backups(&self) -> PathBuf {
            self.dir.path().join("backups")
        }
        fn open(&self) -> Connection {
            let key = RootKey::from_bytes([3; KEY_LEN]).database_key();
            db::open(&self.db_path(), &key).expect("open")
        }
        fn migrate(&self, conn: &mut Connection, migrations: &[Migration]) -> Result<Report> {
            migrate_with(conn, &self.db_path(), &self.backups(), migrations)
        }
    }

    #[test]
    fn a_new_database_reaches_the_latest_version_without_a_backup() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        let report = fixture.migrate(&mut conn, &[V1, V2]).expect("migrate");
        assert_eq!(
            report,
            Report {
                from: 0,
                to: 2,
                backup: None
            }
        );
        assert_eq!(schema_version(&conn).expect("version"), 2);
        assert!(!fixture.backups().exists());
    }

    #[test]
    fn migrating_twice_does_nothing_the_second_time() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &[V1]).expect("first");
        let report = fixture.migrate(&mut conn, &[V1]).expect("second");
        assert_eq!(
            report,
            Report {
                from: 1,
                to: 1,
                backup: None
            }
        );
    }

    #[test]
    fn an_upgrade_backs_up_first_and_keeps_the_data() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &[V1]).expect("to v1");

        let report = fixture.migrate(&mut conn, &[V1, V2]).expect("to v2");
        let backup = report.backup.expect("a backup was made");
        assert!(backup.is_file());
        assert!(!db::is_plain_sqlite(&backup).expect("header"));

        let name: String = conn
            .query_row("SELECT name FROM things WHERE colour IS NULL", [], |row| {
                row.get(0)
            })
            .expect("row survives with the new column");
        assert_eq!(name, "kept");

        // The backup opens with the same key and is still at the old version.
        let key = RootKey::from_bytes([3; KEY_LEN]).database_key();
        let old = db::open(&backup, &key).expect("open backup");
        assert_eq!(schema_version(&old).expect("version"), 1);
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &[V1]).expect("to v1");

        assert!(fixture.migrate(&mut conn, &[V1, BROKEN]).is_err());
        assert_eq!(schema_version(&conn).expect("version"), 1);
        let columns: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('things')",
                [],
                |row| row.get(0),
            )
            .expect("count columns");
        assert_eq!(columns, 2, "the half-applied column was rolled back");
    }

    #[test]
    fn a_newer_database_is_refused() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &[V1, V2]).expect("to v2");
        assert!(matches!(
            fixture.migrate(&mut conn, &[V1]),
            Err(Error::DatabaseTooNew {
                found: 2,
                supported: 1
            })
        ));
    }

    #[test]
    fn shipped_migrations_are_numbered_in_order() {
        for (index, migration) in MIGRATIONS.iter().enumerate() {
            assert_eq!(migration.version as usize, index + 1);
        }
    }

    #[test]
    fn shipped_migrations_apply_to_a_new_database() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        let report = fixture.migrate(&mut conn, MIGRATIONS).expect("migrate");
        assert_eq!(report.to as usize, MIGRATIONS.len());
    }

    /// Home and its first tag exist from the start, with the ids every
    /// device shares.
    #[test]
    fn a_new_database_starts_with_home_and_its_tag() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, MIGRATIONS).expect("migrate");
        let home = crate::ids::HOME_SPACE_ID;
        let space: (String, String) = conn
            .query_row("SELECT id, name FROM spaces", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .expect("one space");
        assert_eq!(space, (home.to_string(), "Home".to_string()));
        let tag: (String, String, String) = conn
            .query_row("SELECT id, space_id, name FROM tags", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .expect("one tag");
        assert_eq!(
            tag,
            (home.to_string(), home.to_string(), "Home".to_string())
        );
    }

    fn name_of(conn: &Connection, table: &str) -> String {
        conn.query_row(
            &format!("SELECT name FROM {table} WHERE id = ?1"),
            [crate::ids::HOME_SPACE_ID],
            |row| row.get(0),
        )
        .expect("name")
    }

    /// The names the change log holds for a cell, oldest first.
    fn logged(conn: &Connection, table: &str) -> Vec<String> {
        let mut statement = conn
            .prepare(
                "SELECT value FROM changes
                 WHERE table_name = ?1 AND row_id = ?2 AND column_name = 'name'
                 ORDER BY hlc",
            )
            .expect("prepare");
        statement
            .query_map([table, crate::ids::HOME_SPACE_ID], |row| row.get(0))
            .expect("query")
            .collect::<rusqlite::Result<_>>()
            .expect("values")
    }

    /// A 0.1.0 database whose default space and tag kept the seeded name
    /// comes out with them called Home.
    #[test]
    fn the_seeded_inbox_becomes_home() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &MIGRATIONS[..1]).expect("to v1");
        assert_eq!(name_of(&conn, "spaces"), "Inbox");

        fixture.migrate(&mut conn, MIGRATIONS).expect("to latest");
        assert_eq!(name_of(&conn, "spaces"), "Home");
        assert_eq!(name_of(&conn, "tags"), "Home");
    }

    /// A name the user chose is kept. One the user set to "Inbox" by an
    /// edit is renamed, and the edit that won says Home too; older edits
    /// stay as they were.
    #[test]
    fn a_chosen_name_is_kept_and_the_change_log_follows_the_rename() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &MIGRATIONS[..1]).expect("to v1");
        conn.execute_batch(
            r#"
            INSERT INTO changes (hlc, table_name, row_id, column_name, value) VALUES
                ('1', 'spaces', '00000000-0000-7000-8000-000000000001', 'name', '"Inbox"'),
                ('2', 'spaces', '00000000-0000-7000-8000-000000000001', 'name', '"In tray"'),
                ('3', 'tags', '00000000-0000-7000-8000-000000000001', 'name', '"Old"'),
                ('4', 'tags', '00000000-0000-7000-8000-000000000001', 'name', '"Inbox"');
            UPDATE spaces SET name = 'In tray';
            "#,
        )
        .expect("edits");

        fixture.migrate(&mut conn, MIGRATIONS).expect("to latest");
        assert_eq!(name_of(&conn, "spaces"), "In tray");
        assert_eq!(logged(&conn, "spaces"), [r#""Inbox""#, r#""In tray""#]);
        assert_eq!(name_of(&conn, "tags"), "Home");
        assert_eq!(logged(&conn, "tags"), [r#""Old""#, r#""Home""#]);
    }

    /// A 0.1.x database keeps its data and gets an empty audit log.
    #[test]
    fn a_database_from_before_the_audit_log_gets_an_empty_one() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture.migrate(&mut conn, &MIGRATIONS[..2]).expect("to v2");

        fixture.migrate(&mut conn, MIGRATIONS).expect("to latest");
        assert_eq!(name_of(&conn, "spaces"), "Home");
        let entries: i64 = conn
            .query_row("SELECT count(*) FROM audit_log", [], |row| row.get(0))
            .expect("count");
        assert_eq!(entries, 0);
    }
}
