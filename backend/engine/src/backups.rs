//! Backups: copies of the database file.
//!
//! A backup is the database as it is on disk, encrypted with the same key,
//! so it is as unreadable as the original and holds everything, settings
//! included. Three kinds are kept in the backups folder, each pruned on its
//! own: one before a schema upgrade (see `migrations`), one a day while
//! Bydyk runs, and one of what was there before a restore. The user can
//! also save one anywhere they like.
//!
//! Restoring replaces the database with a backup that this vault's key
//! opens. The file is checked before anything is replaced.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::civil::Date;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::keys::DerivedKey;
use crate::{db, migrations, settings};

/// Daily backups are named for their day, so sorting by name is by age.
const DAILY_PREFIX: &str = "bydyk-daily-";
const BEFORE_RESTORE_PREFIX: &str = "bydyk-before-restore-";
const EXTENSION: &str = ".db";
const DAILY_TO_KEEP: usize = 7;
const BEFORE_RESTORE_TO_KEEP: usize = 3;

/// What the user is told about backups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Backups {
    /// Where the automatic backups are kept.
    pub folder: String,
    /// `YYYY-MM-DD`: the day of the newest daily backup, if there is one.
    pub last_daily: Option<String>,
    /// How many daily backups there are.
    pub daily: u32,
}

/// The name offered for a backup the user saves themselves.
pub fn file_name(today: Date) -> String {
    format!("bydyk-backup-{today}{EXTENSION}")
}

/// Copies the database to `target`, complete as of now.
pub(crate) fn copy(conn: &Connection, db_path: &Path, target: &Path) -> Result<()> {
    // Fold the write-ahead log into the main file so the copy is complete.
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    fs::copy(db_path, target)?;
    Ok(())
}

/// Makes today's backup unless there is one already, and lets go of the
/// oldest beyond a week's worth. Returns the new file, if one was made.
pub(crate) fn daily(
    conn: &Connection,
    db_path: &Path,
    dir: &Path,
    today: Date,
) -> Result<Option<PathBuf>> {
    let target = dir.join(format!("{DAILY_PREFIX}{today}{EXTENSION}"));
    if target.is_file() {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    // Under another name until it is whole, so a copy cut short is never
    // taken for a backup.
    let partial = dir.join(format!("{DAILY_PREFIX}{today}.part"));
    copy(conn, db_path, &partial)?;
    fs::rename(&partial, &target)?;
    keep_newest(dir, DAILY_PREFIX, DAILY_TO_KEEP);
    Ok(Some(target))
}

/// Copies the database aside before a restore replaces it.
pub(crate) fn before_restore(conn: &Connection, db_path: &Path, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let millis = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let target = dir.join(format!("{BEFORE_RESTORE_PREFIX}{millis}{EXTENSION}"));
    copy(conn, db_path, &target)?;
    keep_newest(dir, BEFORE_RESTORE_PREFIX, BEFORE_RESTORE_TO_KEEP);
    Ok(target)
}

pub(crate) fn status(dir: &Path) -> Backups {
    let daily = named(dir, DAILY_PREFIX);
    Backups {
        folder: dir.display().to_string(),
        last_daily: daily.last().and_then(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let day = name.strip_prefix(DAILY_PREFIX)?.strip_suffix(EXTENSION)?;
            Some(day.to_string())
        }),
        daily: u32::try_from(daily.len()).unwrap_or(u32::MAX),
    }
}

/// Copies the backup at `source` to `staged`, next to the database, and
/// checks it there: that `key` opens it, that it is a Bydyk database, and
/// that this version can read it. Returns the device id it carries. On
/// failure nothing is left behind.
pub(crate) fn stage(source: &Path, staged: &Path, key: &DerivedKey) -> Result<Option<String>> {
    discard(staged);
    let checked = fs::copy(source, staged)
        .map_err(Error::from)
        .and_then(|_| check(staged, key));
    // Opening it may have left a write-ahead log beside it; it is folded in.
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(beside(staged, suffix));
    }
    if checked.is_err() {
        discard(staged);
    }
    checked
}

fn check(staged: &Path, key: &DerivedKey) -> Result<Option<String>> {
    let not_ours = || {
        Error::Invalid(
            "That file is not a backup of this Bydyk: it is not a Bydyk database, or it was \
             made with a different key."
                .into(),
        )
    };
    let conn = db::open(staged, key).map_err(|e| match e {
        Error::WrongKey => not_ours(),
        other => other,
    })?;
    let found = migrations::schema_version(&conn)?;
    let supported = migrations::MIGRATIONS.last().map_or(0, |m| m.version);
    if found == 0 {
        return Err(not_ours());
    }
    if found > supported {
        return Err(Error::DatabaseTooNew { found, supported });
    }
    let device_id = settings::get(&conn, settings::DEVICE_ID).map_err(|_| not_ours())?;
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    Ok(device_id)
}

/// Removes a staged file and what SQLite may have put beside it.
pub(crate) fn discard(staged: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(beside(staged, suffix));
    }
}

/// The path of the file SQLite keeps beside a database, such as `x.db-wal`.
pub(crate) fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Keeps the newest `keep` backups whose name starts with `prefix`.
/// Failure here must not block whatever made the backup.
pub(crate) fn keep_newest(dir: &Path, prefix: &str, keep: usize) {
    let backups = named(dir, prefix);
    let excess = backups.len().saturating_sub(keep);
    for path in backups.into_iter().take(excess) {
        if let Err(e) = fs::remove_file(&path) {
            log::warn!("could not remove old backup {}: {e}", path.display());
        }
    }
}

/// The backups in `dir` whose name starts with `prefix`, oldest first.
fn named(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut backups: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with(prefix) && name.ends_with(EXTENSION)
        })
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    // By age, and by name where the clock cannot tell two apart.
    backups.sort();
    backups.into_iter().map(|(_, path)| path).collect()
}
