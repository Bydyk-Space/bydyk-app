//! The vault from first launch to recovery, as a shell would drive it.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use std::sync::Arc;

use engine::ids::INBOX_SPACE_ID;
use engine::keyfile::KdfParams;
use engine::keystore::{KeyStore, MemoryKeyStore};
use engine::settings::{TextSize, Theme, TimeFormat, WeekStart};
use engine::{Error, Status, Unlock, Vault, db};
use serde_json::json;

/// Cheap passphrase stretching so the tests run quickly.
const QUICK: KdfParams = KdfParams {
    memory_kib: 64,
    iterations: 1,
    parallelism: 1,
};

struct Machine {
    dir: tempfile::TempDir,
    keychain: Arc<MemoryKeyStore>,
}

impl Machine {
    fn with_keychain() -> Self {
        Self {
            dir: tempfile::tempdir().expect("tempdir"),
            keychain: Arc::new(MemoryKeyStore::new()),
        }
    }

    fn without_keychain() -> Self {
        Self {
            dir: tempfile::tempdir().expect("tempdir"),
            keychain: Arc::new(MemoryKeyStore::unavailable()),
        }
    }

    /// A launch of the app: a new vault over the same folder and keychain.
    fn launch(&self) -> Vault {
        let mut vault =
            Vault::new(self.dir.path().join("data"), self.keychain.clone()).with_kdf_params(QUICK);
        vault.start().expect("start");
        vault
    }
}

#[test]
fn first_launch_to_recovery() {
    let machine = Machine::with_keychain();

    // A fresh install has nothing and needs no passphrase.
    let mut vault = machine.launch();
    assert_eq!(
        vault.status(),
        Status::FirstRun {
            needs_passphrase: false
        }
    );
    assert!(matches!(vault.spaces(), Err(Error::Locked)));

    // Setting up creates an encrypted database and hands back the recovery code.
    let code = vault.create(None).expect("create");
    assert_eq!(code.split('-').count(), 14);
    assert_eq!(
        vault.status(),
        Status::Ready {
            recovery_code_acknowledged: false
        }
    );
    assert!(!db::is_plain_sqlite(&vault.database_path()).expect("header"));
    assert_eq!(vault.recovery_code().expect("code"), code);

    // The seeded Inbox is there.
    let spaces = vault.spaces().expect("spaces");
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].id, INBOX_SPACE_ID);
    assert_eq!(spaces[0].name, "Inbox");
    assert!(spaces[0].is_inbox);

    vault.acknowledge_recovery_code().expect("acknowledge");
    drop(vault);

    // The next launch opens without asking for anything.
    let vault = machine.launch();
    assert_eq!(
        vault.status(),
        Status::Ready {
            recovery_code_acknowledged: true
        }
    );
    assert_eq!(vault.spaces().expect("spaces").len(), 1);
    drop(vault);

    // Losing the keychain entry locks the vault...
    machine.keychain.delete().expect("delete");
    let mut vault = machine.launch();
    assert_eq!(
        vault.status(),
        Status::Locked {
            unlock: Unlock::RecoveryCode,
            needs_passphrase: false
        }
    );
    assert!(matches!(vault.spaces(), Err(Error::Locked)));

    // ...a mistyped code is rejected, and so is a valid code for another vault...
    assert!(matches!(
        vault.unlock_with_recovery_code("not a code", None),
        Err(Error::InvalidRecoveryCode)
    ));
    let other_code = Machine::with_keychain()
        .launch()
        .create(None)
        .expect("other vault");
    assert!(matches!(
        vault.unlock_with_recovery_code(&other_code, None),
        Err(Error::WrongKey)
    ));
    assert!(
        machine.keychain.load().expect("load").is_none(),
        "a key that does not open the database is never stored"
    );

    // ...and the right code restores access and puts the key back.
    vault
        .unlock_with_recovery_code(&code.to_lowercase(), None)
        .expect("unlock");
    assert_eq!(vault.spaces().expect("spaces")[0].name, "Inbox");
    drop(vault);

    let vault = machine.launch();
    assert!(matches!(vault.status(), Status::Ready { .. }));
}

#[test]
fn without_a_keychain_a_passphrase_protects_the_key() {
    let machine = Machine::without_keychain();

    let mut vault = machine.launch();
    assert_eq!(
        vault.status(),
        Status::FirstRun {
            needs_passphrase: true
        }
    );
    assert!(matches!(vault.create(None), Err(Error::PassphraseRequired)));
    assert!(matches!(
        vault.create(Some("short")),
        Err(Error::PassphraseTooShort { .. })
    ));
    assert!(
        !vault.database_path().exists(),
        "no database is created until the key is safely stored"
    );

    let code = vault.create(Some("correct horse")).expect("create");
    drop(vault);

    // Each launch asks for the passphrase.
    let mut vault = machine.launch();
    assert_eq!(
        vault.status(),
        Status::Locked {
            unlock: Unlock::Passphrase,
            needs_passphrase: true
        }
    );
    assert!(matches!(
        vault.unlock_with_passphrase("wrong horse!"),
        Err(Error::WrongPassphrase)
    ));
    vault
        .unlock_with_passphrase("correct horse")
        .expect("unlock");
    assert_eq!(vault.spaces().expect("spaces").len(), 1);
    drop(vault);

    // A forgotten passphrase is replaced using the recovery code.
    let mut vault = machine.launch();
    assert!(matches!(
        vault.unlock_with_recovery_code(&code, None),
        Err(Error::PassphraseRequired)
    ));
    vault
        .unlock_with_recovery_code(&code, Some("a new passphrase"))
        .expect("unlock");
    drop(vault);

    let mut vault = machine.launch();
    assert!(matches!(
        vault.unlock_with_passphrase("correct horse"),
        Err(Error::WrongPassphrase)
    ));
    vault
        .unlock_with_passphrase("a new passphrase")
        .expect("unlock");
}

#[test]
fn the_recovery_code_can_be_saved_to_a_file_only_while_unlocked() {
    let machine = Machine::with_keychain();
    let target = machine.dir.path().join("bydyk-recovery-code.txt");

    let mut vault = machine.launch();
    assert!(matches!(
        vault.save_recovery_code(&target),
        Err(Error::Locked)
    ));
    assert!(!target.exists());

    let code = vault.create(None).expect("create");
    vault.save_recovery_code(&target).expect("save");
    let saved = std::fs::read_to_string(&target).expect("read");
    assert!(saved.contains(&code));

    // The saved file is enough to get back in after the key is lost.
    drop(vault);
    machine.keychain.delete().expect("delete");
    let mut vault = machine.launch();
    let line = saved
        .lines()
        .find(|line| line.contains('-') && !line.contains(' '))
        .expect("the code is on a line of its own");
    vault.unlock_with_recovery_code(line, None).expect("unlock");
}

#[test]
fn setting_up_twice_is_refused() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert!(matches!(vault.create(None), Err(Error::AlreadySetUp)));
    drop(vault);

    let mut vault = machine.launch();
    assert!(matches!(vault.create(None), Err(Error::AlreadySetUp)));
}

#[test]
fn settings_persist_across_launches() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert_eq!(vault.settings().expect("settings").theme, Theme::System);
    assert_eq!(
        vault.set_theme(Theme::Dark).expect("set theme").theme,
        Theme::Dark
    );
    drop(vault);

    assert_eq!(
        machine.launch().settings().expect("settings").theme,
        Theme::Dark
    );
}

#[test]
fn the_default_time_zone_is_checked_saved_and_can_be_cleared() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert_eq!(vault.settings().expect("settings").default_zone, None);

    let saved = vault
        .set_default_zone(Some("Europe/Kyiv"))
        .expect("a real zone");
    assert_eq!(saved.default_zone.as_deref(), Some("Europe/Kyiv"));
    assert!(vault.set_default_zone(Some("Mars/Olympus")).is_err());
    drop(vault);

    let mut vault = machine.launch();
    assert_eq!(
        vault.settings().expect("settings").default_zone.as_deref(),
        Some("Europe/Kyiv"),
        "the rejected zone changed nothing"
    );
    assert_eq!(
        vault.set_default_zone(None).expect("clear").default_zone,
        None
    );
}

#[test]
fn text_is_medium_sized_until_changed() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert_eq!(
        vault.settings().expect("settings").text_size,
        TextSize::Medium
    );

    let saved = vault.set_text_size(TextSize::Large).expect("set");
    assert_eq!(saved.text_size, TextSize::Large);
    drop(vault);

    assert_eq!(
        machine.launch().settings().expect("settings").text_size,
        TextSize::Large
    );
}

#[test]
fn bydyk_looks_for_updates_unless_turned_off() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    assert!(
        !vault.checks_updates(),
        "nothing set up yet, so no choice to read"
    );
    vault.create(None).expect("create");
    assert!(vault.settings().expect("settings").check_updates);
    assert!(vault.checks_updates());

    let saved = vault.set_check_updates(false).expect("set");
    assert!(!saved.check_updates);
    drop(vault);

    let vault = machine.launch();
    assert!(!vault.settings().expect("settings").check_updates);
    assert!(!vault.checks_updates());
}

#[test]
fn times_are_written_in_24_hour_form_until_changed() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert_eq!(
        vault.settings().expect("settings").time_format,
        TimeFormat::TwentyFourHour
    );

    let saved = vault.set_time_format(TimeFormat::TwelveHour).expect("set");
    assert_eq!(saved.time_format, TimeFormat::TwelveHour);
    drop(vault);

    assert_eq!(
        machine.launch().settings().expect("settings").time_format,
        TimeFormat::TwelveHour
    );
}

#[test]
fn the_week_starts_on_monday_until_changed() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");
    assert_eq!(
        vault.settings().expect("settings").week_start,
        WeekStart::Monday
    );

    let saved = vault.set_week_start(WeekStart::Sunday).expect("set");
    assert_eq!(saved.week_start, WeekStart::Sunday);
    drop(vault);

    assert_eq!(
        machine.launch().settings().expect("settings").week_start,
        WeekStart::Sunday
    );
}

#[test]
fn edits_go_through_the_change_log_and_persist() {
    let machine = Machine::with_keychain();
    let mut vault = machine.launch();
    vault.create(None).expect("create");

    vault
        .write(|w| w.set("spaces", INBOX_SPACE_ID, &[("name", json!("In tray"))]))
        .expect("rename");
    assert_eq!(vault.spaces().expect("spaces")[0].name, "In tray");

    // A failed edit leaves nothing behind.
    let failed = vault.write(|w| {
        w.set("spaces", INBOX_SPACE_ID, &[("name", json!("half done"))])?;
        w.set("spaces", INBOX_SPACE_ID, &[("no_such_column", json!(1))])
    });
    assert!(failed.is_err());
    assert_eq!(vault.spaces().expect("spaces")[0].name, "In tray");

    // A soft-deleted space disappears from the list and comes back on restore.
    vault
        .write(|w| w.delete("spaces", INBOX_SPACE_ID))
        .expect("delete");
    assert_eq!(vault.spaces().expect("spaces"), []);
    vault
        .write(|w| w.restore("spaces", INBOX_SPACE_ID))
        .expect("restore");
    drop(vault);

    let vault = machine.launch();
    assert_eq!(vault.spaces().expect("spaces")[0].name, "In tray");
}

/// What the first users of a new version go through: a database made by the
/// previous version is upgraded in place, after a backup, and keeps its data.
#[test]
fn a_database_from_the_previous_version_is_upgraded_and_backed_up() {
    use engine::keys::RootKey;
    use engine::migrations::{self, MIGRATIONS};

    let machine = Machine::with_keychain();
    let data_dir = machine.dir.path().join("data");
    let db_path = data_dir.join("bydyk.db");
    let backups = data_dir.join("backups");

    // Build a schema-1 database by hand, as version 0.1.0 would have left it.
    let key = RootKey::generate().expect("random");
    machine.keychain.store(&key).expect("store");
    {
        let mut conn = db::open(&db_path, &key.database_key()).expect("open");
        migrations::migrate_with(&mut conn, &db_path, &backups, &MIGRATIONS[..1])
            .expect("schema 1");
        // Spaces were called scopes until schema 9.
        conn.execute("UPDATE scopes SET name = 'In tray'", [])
            .expect("rename");
    }
    assert!(!backups.exists());

    let mut vault = machine.launch();
    assert!(matches!(vault.status(), Status::Ready { .. }));
    let spaces = vault.spaces().expect("spaces");
    let inbox = spaces.first().expect("the Inbox");
    assert_eq!((inbox.name.as_str(), inbox.open_tasks), ("In tray", 0));
    vault
        .create_task(&engine::tasks::NewTask {
            title: "works after the upgrade".into(),
            ..Default::default()
        })
        .expect("create task");

    let saved: Vec<_> = std::fs::read_dir(&backups)
        .expect("a backup folder")
        .flatten()
        .collect();
    assert_eq!(saved.len(), 1, "one backup, taken before upgrading");
}
