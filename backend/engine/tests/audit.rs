//! The audit log: what gets recorded, what it says, and what happens to it
//! on purge, restore and with age.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use std::sync::Arc;

use engine::audit::{Action, Activity, FieldChange};
use engine::dates::{Due, Now};
use engine::feeds::{FeedEdit, NewFeed};
use engine::ids::HOME_SPACE_ID;
use engine::keyfile::KdfParams;
use engine::keystore::MemoryKeyStore;
use engine::settings::{AssistantAccess, Theme};
use engine::tasks::{NewTask, Repeat, TaskEdit};
use engine::{Error, Vault};

const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

/// Cheap passphrase stretching so the tests run quickly.
const QUICK: KdfParams = KdfParams {
    memory_kib: 64,
    iterations: 1,
    parallelism: 1,
};

fn at(moment: &str) -> Now {
    Now::at(moment.parse().expect("a zoned date-time"))
}

struct Machine {
    dir: tempfile::TempDir,
    keychain: Arc<MemoryKeyStore>,
}

impl Machine {
    fn new(keychain: MemoryKeyStore) -> Self {
        Self {
            dir: tempfile::tempdir().expect("tempdir"),
            keychain: Arc::new(keychain),
        }
    }

    /// Opens Bydyk as at `now`, setting it up the first time.
    fn launch(&self, now: &str) -> Vault {
        let mut vault =
            Vault::new(self.dir.path().join("data"), self.keychain.clone()).with_kdf_params(QUICK);
        vault.set_now(Some(at(now)));
        vault.start().expect("start");
        vault
    }
}

fn ready(now: &str) -> (Machine, Vault) {
    let machine = Machine::new(MemoryKeyStore::new());
    let mut vault = machine.launch(now);
    vault.create(None).expect("create");
    (machine, vault)
}

fn log(vault: &Vault) -> Vec<Activity> {
    vault.activity(None, 100).expect("activity")
}

fn actions(vault: &Vault) -> Vec<Action> {
    log(vault).into_iter().map(|entry| entry.action).collect()
}

fn latest(vault: &Vault) -> Activity {
    log(vault).into_iter().next().expect("an entry")
}

fn change(field: &str, before: Option<&str>, after: Option<&str>) -> FieldChange {
    FieldChange {
        field: field.into(),
        before: before.map(Into::into),
        after: after.map(Into::into),
    }
}

fn add(vault: &mut Vault, title: &str) -> String {
    vault
        .create_task(&NewTask {
            title: title.into(),
            due: Some(Due {
                date: "2026-12-20".into(),
                time: None,
                zone: None,
            }),
            ..NewTask::default()
        })
        .expect("create task")
        .id
}

fn edit_of(vault: &Vault, id: &str) -> TaskEdit {
    let task = vault.task(id).expect("task");
    TaskEdit {
        title: task.title,
        notes: task.notes,
        tags: task.tags,
        due: task.due,
        start_date: task.start_date,
        work: task.work,
        repeat: task.repeat,
        event_id: task.event_id,
        reminders: task.reminders,
        due_at_cfp: task.due_at_cfp,
    }
}

#[test]
fn an_edit_is_recorded_field_by_field_with_its_values_before_and_after() {
    let (_machine, mut vault) = ready(NOW);
    let id = add(&mut vault, "Dentist");

    let created = latest(&vault);
    assert_eq!(created.action, Action::TaskCreated);
    assert_eq!(created.title, "Dentist");
    assert_eq!(
        (created.date.as_str(), created.time.as_str()),
        ("2026-12-14", "10:00")
    );
    assert!(
        created
            .changes
            .contains(&change("title", None, Some("Dentist")))
    );
    assert!(
        created
            .changes
            .contains(&change("due_date", None, Some("2026-12-20")))
    );
    // Only what the task was given, with the tag it got: nothing left at
    // its default is listed.
    let mut given: Vec<&str> = created.changes.iter().map(|c| c.field.as_str()).collect();
    given.sort_unstable();
    assert_eq!(given, ["due_date", "tags", "title"]);
    assert!(
        created
            .changes
            .iter()
            .all(|c| c.field != "position" && c.field != "created_at"),
        "bookkeeping is left out: {:?}",
        created.changes
    );

    let urgent = vault
        .create_tag(HOME_SPACE_ID, "Urgent", None)
        .expect("tag");
    let mut edit = edit_of(&vault, &id);
    edit.title = "Dentist, Dr Ivanenko".into();
    edit.notes = "Bring the X-ray".into();
    edit.due = Some(Due {
        date: "2026-12-22".into(),
        time: Some("15:30".into()),
        zone: None,
    });
    edit.tags = vec![urgent];
    vault.update_task(&id, &edit).expect("update");

    let edited = latest(&vault);
    assert_eq!(edited.action, Action::TaskEdited);
    assert_eq!(edited.title, "Dentist, Dr Ivanenko");
    let mut changes = edited.changes.clone();
    changes.sort_by(|a, b| a.field.cmp(&b.field));
    assert_eq!(
        changes,
        [
            change("due_date", Some("2026-12-20"), Some("2026-12-22")),
            change("due_time", None, Some("15:30")),
            change("notes", None, Some("Bring the X-ray")),
            change("tags", Some("Home"), Some("Urgent")),
            change("title", Some("Dentist"), Some("Dentist, Dr Ivanenko")),
        ]
    );

    // Saving without a change records nothing.
    let count = log(&vault).len();
    vault
        .update_task(&id, &edit_of(&vault, &id))
        .expect("update");
    assert_eq!(log(&vault).len(), count);
}

#[test]
fn looking_records_nothing_and_moving_in_a_list_records_nothing() {
    let (_machine, mut vault) = ready(NOW);
    let first = add(&mut vault, "First");
    add(&mut vault, "Second");
    let count = log(&vault).len();

    vault.task(&first).expect("task");
    vault.space_tasks(HOME_SPACE_ID, true).expect("tasks");
    vault
        .calendar("2026-12-01", "2026-12-31")
        .expect("calendar");
    vault.trash().expect("trash");
    vault.settings().expect("settings");
    vault.move_task(&first, None).expect("move");

    assert_eq!(log(&vault).len(), count);
}

#[test]
fn done_and_not_done_are_recorded_and_a_repeating_task_says_which_day() {
    let (_machine, mut vault) = ready(NOW);
    let id = add(&mut vault, "Pay rent");
    vault.set_task_completed(&id, true, None).expect("done");
    assert_eq!(latest(&vault).action, Action::TaskCompleted);
    assert_eq!(latest(&vault).changes, []);
    vault
        .set_task_completed(&id, false, None)
        .expect("not done");
    assert_eq!(latest(&vault).action, Action::TaskReopened);

    let walk = vault
        .create_task(&NewTask {
            title: "Walk".into(),
            work: Some(Due {
                date: "2026-12-14".into(),
                time: None,
                zone: None,
            }),
            repeat: Some(Repeat::Daily),
            ..NewTask::default()
        })
        .expect("create")
        .id;
    vault
        .set_task_completed(&walk, true, Some("2026-12-15"))
        .expect("done");
    let entry = latest(&vault);
    assert_eq!(entry.action, Action::TaskCompleted);
    assert_eq!(entry.title, "Walk");
    assert!(
        entry
            .facts
            .iter()
            .any(|f| f.name == "day" && f.value == "2026-12-15")
    );
}

#[test]
fn deleting_a_space_says_what_went_with_it() {
    let (_machine, mut vault) = ready(NOW);
    let space = vault.create_space("Trip").expect("space");
    // A space's first tag has its id.
    let tag = space.clone();
    for title in ["Book hotel", "Pack"] {
        vault
            .create_task(&NewTask {
                title: title.into(),
                space_id: Some(space.clone()),
                tags: vec![tag.clone()],
                ..NewTask::default()
            })
            .expect("task");
    }

    vault.delete_space(&space).expect("delete");
    let entry = latest(&vault);
    assert_eq!(entry.action, Action::SpaceDeleted);
    assert_eq!(entry.title, "Trip");
    assert!(
        entry
            .facts
            .iter()
            .any(|f| f.name == "tasks" && f.value == "2")
    );

    vault.restore_space(&space).expect("restore");
    assert_eq!(latest(&vault).action, Action::SpaceRestored);
}

#[test]
fn settings_record_what_changed_and_nothing_when_nothing_did() {
    let (_machine, mut vault) = ready(NOW);
    vault.set_theme(Theme::Dark).expect("theme");
    let entry = latest(&vault);
    assert_eq!(entry.action, Action::SettingsChanged);
    assert_eq!(
        entry.changes,
        [change("theme", Some("system"), Some("dark"))]
    );

    let count = log(&vault).len();
    vault.set_theme(Theme::Dark).expect("theme again");
    assert_eq!(log(&vault).len(), count);

    vault.set_space_visible(HOME_SPACE_ID, false).expect("hide");
    assert_eq!(latest(&vault).action, Action::SpaceHidden);
    assert_eq!(latest(&vault).title, "Home");
}

#[test]
fn the_recovery_code_and_backups_are_recorded() {
    let (machine, mut vault) = ready(NOW);
    assert_eq!(actions(&vault), [Action::VaultCreated]);

    vault.recovery_code().expect("code");
    let file = machine.dir.path().join("recovery.txt");
    vault.save_recovery_code(&file).expect("save");
    vault.acknowledge_recovery_code().expect("acknowledge");
    let backup = machine.dir.path().join("saved.db");
    vault.back_up_to(&backup).expect("back up");

    assert_eq!(
        actions(&vault),
        [
            Action::BackupSaved,
            Action::RecoveryCodeAcknowledged,
            Action::RecoveryCodeSaved,
            Action::RecoveryCodeShown,
            Action::VaultCreated,
        ]
    );
    let saved = latest(&vault);
    assert!(
        saved
            .facts
            .iter()
            .any(|f| f.name == "file" && f.value.ends_with("saved.db"))
    );
}

#[test]
fn a_restored_backup_keeps_this_devices_log_and_records_the_restore() {
    let (machine, mut vault) = ready(NOW);
    add(&mut vault, "Before the backup");
    let backup = machine.dir.path().join("saved.db");
    vault.back_up_to(&backup).expect("back up");
    add(&mut vault, "After the backup");

    vault.restore_backup(&backup).expect("restore");

    let entries = log(&vault);
    assert_eq!(entries[0].action, Action::BackupRestored);
    let titles: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.action == Action::TaskCreated)
        .map(|entry| entry.title.as_str())
        .collect();
    // The task added after the backup is gone from the data, but what was
    // done stays in the log.
    assert_eq!(titles, ["After the backup", "Before the backup"]);
}

#[test]
fn erasing_an_item_from_the_trash_erases_what_its_entries_say() {
    let (machine, mut vault) = ready(NOW);
    let id = add(&mut vault, "A secret plan");
    let mut edit = edit_of(&vault, &id);
    edit.notes = "Details nobody should keep".into();
    vault.update_task(&id, &edit).expect("update");
    vault.delete_task(&id).expect("delete");
    drop(vault);

    // A month and more later, opening Bydyk erases it.
    let vault = machine.launch("2027-01-20T10:00:00+02:00[Europe/Kyiv]");
    let entries = log(&vault);
    assert_eq!(entries[0].action, Action::TrashPurged);
    assert!(
        entries[0]
            .facts
            .iter()
            .any(|f| f.name == "items" && f.value == "1")
    );
    for entry in entries.iter().filter(|e| {
        matches!(
            e.action,
            Action::TaskCreated | Action::TaskEdited | Action::TaskDeleted
        )
    }) {
        assert_eq!(entry.title, "", "{entry:?}");
        assert_eq!(entry.changes, [], "{entry:?}");
    }
}

#[test]
fn entries_older_than_a_year_are_deleted() {
    let (machine, mut vault) = ready(NOW);
    add(&mut vault, "Old news");
    drop(vault);

    let vault = machine.launch("2027-12-20T10:00:00+02:00[Europe/Kyiv]");
    assert!(
        log(&vault)
            .iter()
            .all(|entry| entry.action != Action::TaskCreated),
        "{:?}",
        actions(&vault)
    );
}

#[test]
fn failed_unlocks_are_recorded_with_the_next_one_that_works() {
    let machine = Machine::new(MemoryKeyStore::unavailable());
    let mut vault = machine.launch(NOW);
    vault.create(Some("correct horse")).expect("create");
    drop(vault);

    let mut vault = machine.launch(NOW);
    for _ in 0..2 {
        assert!(matches!(
            vault.unlock_with_passphrase("wrong horse!"),
            Err(Error::WrongPassphrase)
        ));
    }
    vault
        .unlock_with_passphrase("correct horse")
        .expect("unlock");

    let entries = log(&vault);
    assert_eq!(entries[0].action, Action::UnlockedWithPassphrase);
    assert_eq!(entries[1].action, Action::UnlockFailed);
    assert!(
        entries[1]
            .facts
            .iter()
            .any(|f| f.name == "attempts" && f.value == "2")
    );
}

#[test]
fn the_log_is_read_newest_first_a_page_at_a_time() {
    let (_machine, mut vault) = ready(NOW);
    for n in 1..=5 {
        add(&mut vault, &format!("Task {n}"));
    }
    let first = vault.activity(None, 2).expect("page");
    assert_eq!(
        first.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        ["Task 5", "Task 4"]
    );
    let next = vault.activity(Some(first[1].id), 2).expect("page");
    assert_eq!(
        next.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        ["Task 3", "Task 2"]
    );
}

/// Whoever has a calendar's address can read the calendar, so the log keeps
/// only its host, like everything else the app shows.
#[test]
fn a_linked_calendars_address_is_never_in_the_log() {
    let (_machine, mut vault) = ready(NOW);
    let feed = vault
        .create_feed(&NewFeed {
            url: "https://calendar.example.com/private-SECRET1/basic.ics".into(),
            name: Some("Team".into()),
            space_id: None,
            tags: Vec::new(),
            email: None,
            reminder: None,
        })
        .expect("feed");
    vault
        .update_feed(
            &feed.id,
            &FeedEdit {
                name: feed.name.clone(),
                tags: feed.tags.clone(),
                url: Some("https://other.example.org/private-SECRET2/basic.ics".into()),
                email: feed.email.clone(),
                reminder: feed.reminder,
            },
        )
        .expect("update");

    let entries = log(&vault);
    assert_eq!(entries[0].action, Action::FeedEdited);
    assert_eq!(
        entries[0].changes,
        [change(
            "url",
            Some("calendar.example.com"),
            Some("other.example.org")
        )]
    );
    assert!(
        entries[1]
            .changes
            .contains(&change("url", None, Some("calendar.example.com")))
    );
    let everything = format!("{entries:?}");
    assert!(!everything.contains("SECRET"), "{everything}");
}

#[test]
fn what_an_assistant_does_is_recorded_under_its_name() {
    let (_machine, mut vault) = ready(NOW);
    // Assistants get nothing until the user allows it, and allowing it is recorded.
    assert_eq!(vault.assistant_access(), AssistantAccess::Off);
    vault
        .set_assistant_access(AssistantAccess::ReadAndChange)
        .expect("allow");
    assert_eq!(
        latest(&vault).changes,
        [change(
            "assistantAccess",
            Some("off"),
            Some("readAndChange")
        )]
    );

    let id = vault.as_assistant("Claude", |vault| add(vault, "From Claude"));
    let entry = latest(&vault);
    assert_eq!(entry.action, Action::TaskCreated);
    assert_eq!(entry.actor.as_deref(), Some("Claude"));

    // The user's own actions carry no name, before and after.
    vault.delete_task(&id).expect("delete");
    assert_eq!(latest(&vault).actor, None);
}
