//! Backups: saving one, the daily one, and restoring, driven through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use std::path::Path;

use engine::dates::Now;
use engine::ids::INBOX_SPACE_ID;
use engine::keystore::MemoryKeyStore;
use engine::tasks::NewTask;
use engine::{Error, Vault, db};

const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

fn at(moment: &str) -> Now {
    Now::at(moment.parse().expect("a zoned date-time"))
}

fn vault(dir: &Path) -> Vault {
    let mut vault = Vault::new(dir.join("data"), MemoryKeyStore::new());
    vault.start().expect("start");
    vault.create(None).expect("create");
    vault.set_now(Some(at(NOW)));
    vault
}

fn add(vault: &mut Vault, title: &str) {
    vault
        .create_task(&NewTask {
            title: title.into(),
            ..NewTask::default()
        })
        .expect("create task");
}

fn titles(vault: &Vault) -> Vec<String> {
    vault
        .space_tasks(INBOX_SPACE_ID, true)
        .expect("tasks")
        .into_iter()
        .map(|task| task.title)
        .collect()
}

fn files(dir: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix))
        .collect();
    names.sort();
    names
}

#[test]
fn a_backup_is_encrypted_and_restoring_it_brings_back_what_it_held() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = vault(dir.path());
    add(&mut vault, "a very recognisable sentence");
    assert_eq!(vault.backup_file_name(), "bydyk-backup-2026-12-14.db");

    let backup = dir.path().join("elsewhere").join("saved.db");
    std::fs::create_dir_all(backup.parent().expect("parent")).expect("mkdir");
    vault.back_up_to(&backup).expect("back up");

    assert!(!db::is_plain_sqlite(&backup).expect("read header"));
    let bytes = std::fs::read(&backup).expect("read");
    let needle = b"a very recognisable sentence";
    assert!(!bytes.windows(needle.len()).any(|window| window == needle));

    add(&mut vault, "added afterwards");
    assert_eq!(titles(&vault).len(), 2);

    vault.restore_backup(&backup).expect("restore");
    assert_eq!(titles(&vault), ["a very recognisable sentence"]);
    // It goes on working, and nothing is left lying beside the database.
    add(&mut vault, "after the restore");
    assert_eq!(titles(&vault).len(), 2);
    assert_eq!(files(&dir.path().join("data"), "restore"), [] as [&str; 0]);
    // The file restored from is left as it was.
    assert_eq!(std::fs::read(&backup).expect("read"), bytes);

    // What was replaced was put aside first, and can itself be restored.
    let aside = files(&vault.backup_dir(), "bydyk-before-restore-");
    assert_eq!(aside.len(), 1);
    vault
        .restore_backup(&vault.backup_dir().join(&aside[0]))
        .expect("restore what was put aside");
    assert_eq!(
        titles(&vault),
        ["a very recognisable sentence", "added afterwards"]
    );
}

#[test]
fn a_file_that_is_not_a_backup_of_this_bydyk_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = vault(dir.path());
    add(&mut vault, "mine");

    let text = dir.path().join("notes.db");
    std::fs::write(&text, "not a database at all").expect("write");
    assert!(matches!(
        vault.restore_backup(&text),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.restore_backup(&dir.path().join("missing.db")),
        Err(Error::Io(_))
    ));

    // Another Bydyk's backup: a different key.
    let other_dir = tempfile::tempdir().expect("tempdir");
    let mut other = self::vault(other_dir.path());
    add(&mut other, "theirs");
    let theirs = dir.path().join("theirs.db");
    other.back_up_to(&theirs).expect("back up");
    assert!(matches!(
        vault.restore_backup(&theirs),
        Err(Error::Invalid(_))
    ));

    // The database in use is neither a place to save a backup nor one to restore.
    assert!(matches!(
        vault.back_up_to(&vault.database_path()),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.restore_backup(&vault.database_path()),
        Err(Error::Invalid(_))
    ));

    assert_eq!(titles(&vault), ["mine"]);
    assert_eq!(
        files(&vault.backup_dir(), "bydyk-before-restore-"),
        [] as [&str; 0]
    );
    assert_eq!(files(&dir.path().join("data"), "restore"), [] as [&str; 0]);
    add(&mut vault, "still working");
}

#[test]
fn one_backup_is_made_a_day_and_a_weeks_worth_is_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = vault(dir.path());
    assert_eq!(vault.backups().expect("backups").last_daily, None);

    assert!(vault.back_up_daily().expect("daily"));
    assert!(!vault.back_up_daily().expect("daily"), "one a day");
    let status = vault.backups().expect("backups");
    assert_eq!(status.last_daily.as_deref(), Some("2026-12-14"));
    assert_eq!(status.daily, 1);

    for day in 15..=23 {
        vault.set_now(Some(at(&format!(
            "2026-12-{day}T10:00:00+02:00[Europe/Kyiv]"
        ))));
        assert!(vault.back_up_daily().expect("daily"));
    }
    let kept = files(&vault.backup_dir(), "bydyk-daily-");
    assert_eq!(kept.len(), 7);
    assert_eq!(kept[0], "bydyk-daily-2026-12-17.db");
    assert_eq!(
        vault.backups().expect("backups").last_daily.as_deref(),
        Some("2026-12-23")
    );

    // A daily backup restores like any other.
    add(&mut vault, "late");
    vault
        .restore_backup(&vault.backup_dir().join(&kept[6]))
        .expect("restore");
    assert_eq!(titles(&vault), [] as [&str; 0]);
}
