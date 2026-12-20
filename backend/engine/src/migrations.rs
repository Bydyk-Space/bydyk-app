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
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "foundations",
        sql: include_str!("../migrations/0001_foundations.sql"),
    },
    Migration {
        version: 2,
        name: "tasks",
        sql: include_str!("../migrations/0002_tasks.sql"),
    },
    Migration {
        version: 3,
        name: "events",
        sql: include_str!("../migrations/0003_events.sql"),
    },
    Migration {
        version: 4,
        name: "conference status",
        sql: include_str!("../migrations/0004_conference_status.sql"),
    },
    Migration {
        version: 5,
        name: "event type",
        sql: include_str!("../migrations/0005_event_type.sql"),
    },
    Migration {
        version: 6,
        name: "feeds",
        sql: include_str!("../migrations/0006_feeds.sql"),
    },
    Migration {
        version: 7,
        name: "feed responses",
        sql: include_str!("../migrations/0007_feed_responses.sql"),
    },
    Migration {
        version: 8,
        name: "scope color",
        sql: include_str!("../migrations/0008_scope_color.sql"),
    },
    Migration {
        version: 9,
        name: "spaces",
        sql: include_str!("../migrations/0009_spaces.sql"),
    },
    Migration {
        version: 10,
        name: "reminders",
        sql: include_str!("../migrations/0010_reminders.sql"),
    },
    Migration {
        version: 11,
        name: "cfp deadline",
        sql: include_str!("../migrations/0011_cfp_deadline.sql"),
    },
    Migration {
        version: 12,
        name: "work time",
        sql: include_str!("../migrations/0012_work_time.sql"),
    },
    Migration {
        version: 13,
        name: "task repeat",
        sql: include_str!("../migrations/0013_task_repeat.sql"),
    },
    Migration {
        version: 14,
        name: "task days",
        sql: include_str!("../migrations/0014_task_days.sql"),
    },
    Migration {
        version: 15,
        name: "tags",
        sql: include_str!("../migrations/0015_tags.sql"),
    },
    Migration {
        version: 16,
        name: "space icon",
        sql: include_str!("../migrations/0016_space_icon.sql"),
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

    /// Rows of three text columns.
    fn rows(conn: &Connection, sql: &str) -> Vec<[String; 3]> {
        let mut statement = conn.prepare(sql).expect("prepare");
        statement
            .query_map([], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))
            .expect("query")
            .collect::<rusqlite::Result<_>>()
            .expect("rows")
    }

    const INBOX: &str = "00000000-0000-7000-8000-000000000001";
    const DEVICE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// A database as it was before tags (migration 15), with things in it.
    fn before_tags(fixture: &Fixture) -> Connection {
        let mut conn = fixture.open();
        let before: Vec<Migration> = MIGRATIONS
            .iter()
            .filter(|m| m.version < 15)
            .map(|m| Migration {
                version: m.version,
                name: m.name,
                sql: m.sql,
            })
            .collect();
        fixture.migrate(&mut conn, &before).expect("to 14");
        conn.execute_batch(&format!(
            "INSERT INTO local_settings (key, value) VALUES ('device_id', '{DEVICE}');
             INSERT INTO spaces (id, name, color, position, created_at) VALUES
                 ('work', 'Work', 'plum', 0, 10),
                 ('home', 'Home', '', 1, 20),
                 ('late', 'Late', 'slate', 2, 30);
             INSERT INTO spaces (id, name, color, created_at, deleted_at)
                 VALUES ('gone', 'Gone', 'sage', 40, 50);
             INSERT INTO tasks (id, space_id, title) VALUES
                 ('task-1', 'work', 'one'), ('task-2', '{INBOX}', 'two');
             INSERT INTO events (id, space_id, title) VALUES ('event-1', 'home', 'three');
             INSERT INTO feeds (id, space_id) VALUES ('feed-1', 'gone');
             INSERT INTO changes (hlc, table_name, row_id, column_name, value) VALUES
                 ('000000000001-0000-{DEVICE}', 'spaces', 'work', 'color', '\"plum\"'),
                 ('000000000002-0000-{DEVICE}', 'spaces', 'work', 'name', '\"Work\"');"
        ))
        .expect("old data");
        conn
    }

    #[test]
    fn spaces_hand_their_color_to_a_first_tag_that_everything_in_them_gets() {
        let fixture = Fixture::new();
        let mut conn = before_tags(&fixture);
        fixture
            .migrate(&mut conn, MIGRATIONS)
            .expect("to the latest");

        // Chosen colors are kept. Spaces without one keep the color they
        // were shown in: the first ones no live space had chosen, the Inbox
        // before the others.
        assert_eq!(
            rows(
                &conn,
                "SELECT id || '=' || space_id, name, color FROM tags ORDER BY created_at"
            ),
            [
                [&format!("{INBOX}={INBOX}"), "Inbox", "steel"],
                ["work=work", "Work", "plum"],
                ["home=home", "Home", "sage"],
                ["late=late", "Late", "slate"],
                ["gone=gone", "Gone", "sage"],
            ]
        );
        assert_eq!(
            rows(
                &conn,
                "SELECT id, item_id, tag_id FROM item_tags WHERE tagged = 1 ORDER BY id"
            ),
            [
                ["event-1:home", "event-1", "home"],
                ["feed-1:gone", "feed-1", "gone"],
                ["task-1:work", "task-1", "work"],
                [&format!("task-2:{INBOX}"), "task-2", INBOX],
            ]
        );

        // Every new cell is in the change log once, under a stamp of this
        // device that reads as one and is later than what was there.
        let logged = rows(
            &conn,
            "SELECT hlc, row_id, column_name FROM changes
              WHERE table_name IN ('tags', 'item_tags') ORDER BY hlc",
        );
        assert_eq!(logged.len(), 5 * 5 + 4 * 3);
        for entry in &logged {
            let hlc = crate::hlc::Hlc::parse(&entry[0]).expect("a clock stamp");
            assert_eq!(hlc.device(), DEVICE);
            assert!(hlc.millis() > 2);
        }
        assert_eq!(
            rows(
                &conn,
                "SELECT value, row_id, column_name FROM changes
                  WHERE table_name = 'tags' AND row_id = 'work' AND column_name = 'name'"
            ),
            [["\"Work\"", "work", "name"]]
        );

        // Spaces have no color any more, in the table or in the log.
        assert!(conn.prepare("SELECT color FROM spaces").is_err());
        let left: i64 = conn
            .query_row(
                "SELECT count(*) FROM changes WHERE table_name = 'spaces'",
                [],
                |row| row.get(0),
            )
            .expect("count");
        assert_eq!(left, 1, "the name's entry stays");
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

    /// Migration 4 renames the submission status and two of its values, in
    /// the table and in the change log.
    #[test]
    fn the_submission_status_becomes_the_conference_status() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture
            .migrate(&mut conn, &MIGRATIONS[..3])
            .expect("to version 3");
        for (id, submission) in [
            ("a", "to_submit"),
            ("b", "submitted"),
            ("c", "accepted"),
            ("d", "rejected"),
        ] {
            conn.execute(
                "INSERT INTO events (id, submission) VALUES (?1, ?2)",
                [id, submission],
            )
            .expect("insert event");
            conn.execute(
                "INSERT INTO changes (hlc, table_name, row_id, column_name, value)
                 VALUES (?1, 'events', ?1, 'submission', ?2)",
                [id, &format!("\"{submission}\"")],
            )
            .expect("insert change");
        }

        fixture
            .migrate(&mut conn, &MIGRATIONS[..4])
            .expect("to version 4");

        let read = |sql: &str| -> Vec<String> {
            let mut statement = conn.prepare(sql).expect("prepare");
            statement
                .query_map([], |row| row.get(0))
                .expect("query")
                .collect::<rusqlite::Result<Vec<_>>>()
                .expect("rows")
        };
        assert_eq!(
            read("SELECT conference_status FROM events ORDER BY id"),
            ["attending", "submitted", "speaking", "rejected"]
        );
        assert_eq!(
            read(
                "SELECT value FROM changes WHERE column_name = 'conference_status' ORDER BY row_id"
            ),
            [
                "\"attending\"",
                "\"submitted\"",
                "\"speaking\"",
                "\"rejected\""
            ]
        );
        assert_eq!(
            read("SELECT name FROM pragma_table_info('events') WHERE name = 'submission'"),
            [] as [&str; 0]
        );
    }

    /// Migration 5 turns the conference flag into an event type, in the
    /// table and in the change log.
    #[test]
    fn the_conference_flag_becomes_the_event_type() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        fixture
            .migrate(&mut conn, &MIGRATIONS[..4])
            .expect("to version 4");
        for (id, conference, logged) in [("a", 1, "true"), ("b", 0, "false")] {
            conn.execute(
                "INSERT INTO events (id, conference) VALUES (?1, ?2)",
                rusqlite::params![id, conference],
            )
            .expect("insert event");
            conn.execute(
                "INSERT INTO changes (hlc, table_name, row_id, column_name, value)
                 VALUES (?1, 'events', ?1, 'conference', ?2)",
                [id, logged],
            )
            .expect("insert change");
        }

        fixture
            .migrate(&mut conn, &MIGRATIONS[..5])
            .expect("to version 5");

        let read = |sql: &str| -> Vec<String> {
            let mut statement = conn.prepare(sql).expect("prepare");
            statement
                .query_map([], |row| row.get(0))
                .expect("query")
                .collect::<rusqlite::Result<Vec<_>>>()
                .expect("rows")
        };
        assert_eq!(
            read("SELECT event_type FROM events ORDER BY id"),
            ["conference", "other"]
        );
        assert_eq!(
            read("SELECT value FROM changes WHERE column_name = 'event_type' ORDER BY row_id"),
            ["\"conference\"", "\"other\""]
        );
        assert_eq!(
            read("SELECT name FROM pragma_table_info('events') WHERE name = 'conference'"),
            [] as [&str; 0]
        );
    }

    #[test]
    fn shipped_migrations_apply_to_a_new_database() {
        let fixture = Fixture::new();
        let mut conn = fixture.open();
        let report = fixture.migrate(&mut conn, MIGRATIONS).expect("migrate");
        assert_eq!(report.to as usize, MIGRATIONS.len());
    }
}
