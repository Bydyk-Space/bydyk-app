//! Spaces, tasks, how tasks show in the calendar, and the Trash, driven
//! through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use engine::agenda::Entry;
use engine::dates::{Due, Now};
use engine::ids::INBOX_SPACE_ID;
use engine::keystore::MemoryKeyStore;
use engine::spaces::Removed;
use engine::tasks::{NewTask, Task, TaskEdit};
use engine::{Error, Vault};

/// A Monday morning in Kyiv (UTC+2).
const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

fn at(moment: &str) -> Now {
    Now::at(moment.parse().expect("a zoned date-time"))
}

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = Vault::new(dir.path().join("data"), MemoryKeyStore::new());
    vault.start().expect("start");
    vault.create(None).expect("create");
    vault.set_now(Some(at(NOW)));
    (dir, vault)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "call sites pass the result straight into an optional field"
)]
fn due(date: &str) -> Option<Due> {
    Some(Due {
        date: date.into(),
        time: None,
        zone: None,
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "call sites pass the result straight into an optional field"
)]
fn due_at(date: &str, time: &str, zone: Option<&str>) -> Option<Due> {
    Some(Due {
        date: date.into(),
        time: Some(time.into()),
        zone: zone.map(Into::into),
    })
}

fn add(vault: &mut Vault, title: &str, space: Option<&str>, due: Option<Due>) -> Task {
    vault
        .create_task(&NewTask {
            title: title.into(),
            space_id: space.map(Into::into),
            due,
            ..NewTask::default()
        })
        .expect("create task")
}

fn edit_of(task: &Task) -> TaskEdit {
    TaskEdit {
        title: task.title.clone(),
        notes: task.notes.clone(),
        space_id: task.space_id.clone(),
        due: task.due.clone(),
        start_date: task.start_date.clone(),
        event_id: task.event_id.clone(),
    }
}

fn titles(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|task| task.title.as_str()).collect()
}

/// What the calendar shows on one day, as titles. Any day of the three weeks
/// around "now" can be asked for.
fn day(vault: &Vault, date: &str) -> Vec<String> {
    vault
        .calendar("2026-12-07", "2026-12-27")
        .expect("calendar")
        .days
        .iter()
        .find(|day| day.date == date)
        .expect("the day is in the calendar")
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Task { task, working } => {
                if *working {
                    format!("{} (working)", task.title)
                } else {
                    task.title.clone()
                }
            }
            Entry::Event { event, .. } => event.title.clone(),
            Entry::External { event, .. } => event.title.clone(),
        })
        .collect()
}

#[test]
fn the_calendar_puts_each_task_on_its_due_day() {
    let (_dir, mut vault) = vault();
    add(&mut vault, "last week", None, due("2026-12-07"));
    add(&mut vault, "yesterday", None, due("2026-12-13"));
    add(&mut vault, "today", None, due("2026-12-14"));
    add(&mut vault, "tomorrow", None, due("2026-12-15"));
    add(&mut vault, "in a week", None, due("2026-12-21"));
    add(&mut vault, "no date", None, None);
    let done = add(&mut vault, "done", None, due("2026-12-14"));
    vault.set_task_completed(&done.id, true).expect("complete");

    let calendar = vault
        .calendar("2026-12-07", "2026-12-21")
        .expect("calendar");
    assert_eq!(calendar.today, "2026-12-14");
    assert_eq!(calendar.days.len(), 15);

    // An overdue task stays on the day it was due.
    assert_eq!(day(&vault, "2026-12-07"), ["last week"]);
    assert_eq!(day(&vault, "2026-12-13"), ["yesterday"]);
    // A completed task stays on its day too. Today also carries the open
    // ones that are overdue or due within the week.
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "today",
            "done",
            "last week (working)",
            "yesterday (working)",
            "tomorrow (working)",
            "in a week (working)"
        ]
    );
    assert_eq!(day(&vault, "2026-12-15"), ["tomorrow"]);
    assert_eq!(day(&vault, "2026-12-16"), [] as [&str; 0]);
    assert_eq!(day(&vault, "2026-12-21"), ["in a week"]);

    let overdue: Vec<(String, bool)> = calendar
        .days
        .iter()
        .flat_map(|day| &day.entries)
        .filter_map(|entry| match entry {
            Entry::Task {
                task,
                working: false,
            } => Some((task.title.clone(), task.overdue)),
            Entry::Task { .. } | Entry::Event { .. } | Entry::External { .. } => None,
        })
        .filter(|(_, overdue)| *overdue)
        .collect();
    assert_eq!(
        overdue,
        [
            ("last week".to_string(), true),
            ("yesterday".to_string(), true)
        ],
        "only open tasks from before today are overdue"
    );
}

#[test]
fn a_day_lists_timed_tasks_first_then_untimed_by_space_in_manual_order() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let home = vault.create_space("Home").expect("space");
    let today = "2026-12-14";

    add(&mut vault, "home 1", Some(&home), due(today));
    add(&mut vault, "work 1", Some(&work), due(today));
    add(&mut vault, "inbox 1", None, due(today));
    let work_2 = add(&mut vault, "work 2", Some(&work), due(today));
    add(
        &mut vault,
        "home 15:00",
        Some(&home),
        due_at(today, "15:00", None),
    );
    add(
        &mut vault,
        "work 11:30",
        Some(&work),
        due_at(today, "11:30", None),
    );
    // Manual order within Work: "work 2" moves above "work 1".
    vault.move_task(&work_2.id, None).expect("to the end first");
    let first_in_work = vault.space_tasks(&work, false).expect("tasks");
    let top = first_in_work.first().expect("a task");
    vault.move_task(&work_2.id, Some(&top.id)).expect("move up");

    assert_eq!(
        day(&vault, today),
        [
            "work 11:30",
            "home 15:00",
            "inbox 1",
            "work 2",
            "work 1",
            "home 1"
        ]
    );
}

#[test]
fn a_timed_task_is_overdue_once_its_time_has_passed() {
    let (_dir, mut vault) = vault();
    let early = add(
        &mut vault,
        "09:00",
        None,
        due_at("2026-12-14", "09:00", None),
    );
    let late = add(
        &mut vault,
        "18:00",
        None,
        due_at("2026-12-14", "18:00", None),
    );
    assert!(early.overdue, "it is 10:00");
    assert!(!late.overdue);

    // Both sit under today.
    assert_eq!(day(&vault, "2026-12-14"), ["09:00", "18:00"]);
}

#[test]
fn a_deadline_pinned_to_another_zone_shows_in_local_time() {
    let (_dir, mut vault) = vault();
    // A CFP closing at 23:59 "anywhere on Earth" on the 14th...
    let cfp = add(
        &mut vault,
        "Submit CFP",
        None,
        due_at("2026-12-14", "23:59", Some("Etc/GMT+12")),
    );
    // ...is 13:59 on the 15th for someone in Kyiv.
    let local = cfp.local_due.expect("a due date");
    assert_eq!(local.date, "2026-12-15");
    assert_eq!(local.time.as_deref(), Some("13:59"));
    assert_eq!(
        cfp.due.expect("as entered").zone.as_deref(),
        Some("Etc/GMT+12")
    );

    // It is due tomorrow, so today carries it as work in hand.
    assert_eq!(day(&vault, "2026-12-14"), ["Submit CFP (working)"]);
    assert_eq!(day(&vault, "2026-12-15"), ["Submit CFP"]);
}

#[test]
fn an_open_task_sits_on_today_from_its_start_date_until_it_is_done() {
    let (_dir, mut vault) = vault();
    // Today is Monday 14 December; work starts a week before a deadline.
    assert_eq!(vault.settings().expect("settings").lead_days, 7);
    add(&mut vault, "today", None, due("2026-12-14"));
    add(&mut vault, "late", None, due("2026-12-10"));
    let cfp = add(&mut vault, "cfp", None, due("2026-12-18"));
    add(&mut vault, "far", None, due("2026-12-26"));
    let planned = add(&mut vault, "planned", None, due("2026-12-26"));
    let mut edit = edit_of(&planned);
    edit.start_date = Some("2026-12-10".into());
    vault.update_task(&planned.id, &edit).expect("update");
    let done = add(&mut vault, "done late", None, due("2026-12-11"));
    vault.set_now(Some(at("2026-12-13T08:00:00+02:00[Europe/Kyiv]")));
    vault.set_task_completed(&done.id, true).expect("complete");
    vault.set_now(Some(at(NOW)));

    // After what belongs to today: the overdue one, then by deadline.
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "today",
            "late (working)",
            "cfp (working)",
            "planned (working)"
        ]
    );
    // Each stays on its deadline day as well, and nothing is carried on other days.
    assert_eq!(day(&vault, "2026-12-10"), ["late"]);
    assert_eq!(day(&vault, "2026-12-11"), ["done late"]);
    assert_eq!(day(&vault, "2026-12-15"), [] as [&str; 0]);
    assert_eq!(day(&vault, "2026-12-18"), ["cfp"]);
    assert_eq!(day(&vault, "2026-12-26"), ["far", "planned"]);

    // Done, it stays on today for the rest of the day and is gone the next.
    vault.set_task_completed(&cfp.id, true).expect("complete");
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "today",
            "late (working)",
            "cfp (working)",
            "planned (working)"
        ]
    );
    vault.set_now(Some(at("2026-12-15T08:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(
        day(&vault, "2026-12-15"),
        ["late (working)", "today (working)", "planned (working)"]
    );
    assert_eq!(day(&vault, "2026-12-18"), ["cfp"]);
    vault.set_now(Some(at(NOW)));

    // A longer lead brings the far one in; a task's own start date is not affected.
    assert_eq!(vault.set_lead_days(20).expect("set").lead_days, 20);
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "today",
            "late (working)",
            "cfp (working)",
            "far (working)",
            "planned (working)"
        ]
    );
    assert_eq!(vault.set_lead_days(0).expect("set").lead_days, 0);
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "today",
            "late (working)",
            "cfp (working)",
            "planned (working)"
        ]
    );
    assert!(matches!(vault.set_lead_days(61), Err(Error::Invalid(_))));

    // On its deadline day a task is there once, as due.
    vault.set_now(Some(at("2026-12-26T08:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(
        day(&vault, "2026-12-26"),
        ["far", "planned", "late (working)", "today (working)"]
    );
}

#[test]
fn switching_a_space_off_removes_its_tasks_from_the_calendar() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    add(&mut vault, "inbox task", None, due("2026-12-14"));
    add(&mut vault, "work task", Some(&work), due("2026-12-14"));

    vault.set_space_visible(&work, false).expect("hide");
    assert_eq!(day(&vault, "2026-12-14"), ["inbox task"]);
    let spaces = vault.spaces().expect("spaces");
    assert_eq!(
        spaces
            .iter()
            .map(|s| (s.name.as_str(), s.visible))
            .collect::<Vec<_>>(),
        [("Inbox", true), ("Work", false)]
    );

    vault.set_space_visible(&work, true).expect("show");
    assert_eq!(day(&vault, "2026-12-14"), ["inbox task", "work task"]);
}

#[test]
fn editing_changes_every_field_and_moving_space_joins_the_end() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    add(&mut vault, "already in work", Some(&work), None);
    let task = add(&mut vault, "draft", None, None);

    let edited = vault
        .update_task(
            &task.id,
            &TaskEdit {
                title: "  Write abstract  ".into(),
                notes: "Use the **2025** talk as a base.".into(),
                space_id: work.clone(),
                due: due_at("2026-12-20", "17:00", Some("Europe/Kyiv")),
                start_date: Some("2026-12-10".into()),
                event_id: None,
            },
        )
        .expect("update");

    assert_eq!(edited.title, "Write abstract", "titles are trimmed");
    assert_eq!(edited.notes, "Use the **2025** talk as a base.");
    assert_eq!(edited.space_id, work);
    assert_eq!(edited.start_date.as_deref(), Some("2026-12-10"));
    assert_eq!(
        edited.due,
        due_at("2026-12-20", "17:00", Some("Europe/Kyiv"))
    );
    assert_eq!(
        titles(&vault.space_tasks(&work, false).expect("tasks")),
        ["already in work", "Write abstract"]
    );
    assert_eq!(vault.space_tasks(INBOX_SPACE_ID, false).expect("tasks"), []);

    // Clearing the due date clears the time and zone with it.
    let mut edit = edit_of(&edited);
    edit.due = None;
    assert_eq!(
        vault.update_task(&task.id, &edit).expect("update").due,
        None
    );
}

#[test]
fn a_task_can_be_created_with_every_field_at_once() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let task = vault
        .create_task(&NewTask {
            title: "Prepare slides".into(),
            space_id: Some(work.clone()),
            due: due_at("2026-12-18", "09:00", None),
            start_date: Some("2026-12-16".into()),
            notes: Some("Reuse the *intro* from last year.".into()),
            event_id: None,
        })
        .expect("create");

    assert_eq!(task.space_id, work);
    assert_eq!(task.due, due_at("2026-12-18", "09:00", None));
    assert_eq!(task.start_date.as_deref(), Some("2026-12-16"));
    assert_eq!(task.notes, "Reuse the *intro* from last year.");
    assert!(task.deferred, "hidden until the 16th");

    let bad_start = NewTask {
        title: "x".into(),
        start_date: Some("next week".into()),
        ..NewTask::default()
    };
    assert!(vault.create_task(&bad_start).is_err());
}

#[test]
fn invalid_input_is_refused_and_changes_nothing() {
    let (_dir, mut vault) = vault();
    let task = add(&mut vault, "real", None, due("2026-12-14"));
    let new = |title: &str, space: Option<&str>, due: Option<Due>| NewTask {
        title: title.into(),
        space_id: space.map(Into::into),
        due,
        ..NewTask::default()
    };

    assert!(vault.create_task(&new("   ", None, None)).is_err());
    assert!(
        vault
            .create_task(&new("x", Some("no-such-space"), None))
            .is_err()
    );
    assert!(
        vault
            .create_task(&new("x", None, due("14/12/2026")))
            .is_err()
    );
    assert!(
        vault
            .create_task(&new("x", None, due_at("2026-12-14", "25:00", None)))
            .is_err()
    );
    let zone_without_time = Some(Due {
        date: "2026-12-14".into(),
        time: None,
        zone: Some("Europe/Kyiv".into()),
    });
    assert!(
        vault
            .create_task(&new("x", None, zone_without_time))
            .is_err()
    );

    let mut edit = edit_of(&task);
    edit.title = String::new();
    assert!(vault.update_task(&task.id, &edit).is_err());
    assert!(vault.reschedule_task(&task.id, Some("soon")).is_err());
    assert!(matches!(
        vault.update_task("no-such-task", &edit_of(&task)),
        Err(Error::NotFound("task"))
    ));

    assert_eq!(
        titles(&vault.space_tasks(INBOX_SPACE_ID, true).expect("tasks")),
        ["real"]
    );
}

#[test]
fn tasks_can_be_reordered_within_their_space() {
    let (_dir, mut vault) = vault();
    let a = add(&mut vault, "a", None, None);
    let b = add(&mut vault, "b", None, None);
    let c = add(&mut vault, "c", None, None);
    let order = |vault: &Vault| -> Vec<String> {
        vault
            .space_tasks(INBOX_SPACE_ID, false)
            .expect("tasks")
            .into_iter()
            .map(|task| task.title)
            .collect()
    };
    assert_eq!(order(&vault), ["a", "b", "c"]);

    vault.move_task(&c.id, Some(&a.id)).expect("c before a");
    assert_eq!(order(&vault), ["c", "a", "b"]);
    vault.move_task(&c.id, None).expect("c to the end");
    assert_eq!(order(&vault), ["a", "b", "c"]);
    vault.move_task(&a.id, Some(&c.id)).expect("a before c");
    assert_eq!(order(&vault), ["b", "a", "c"]);
    vault.move_task(&b.id, Some(&b.id)).expect("onto itself");
    assert_eq!(
        order(&vault),
        ["a", "c", "b"],
        "an unknown target means the end"
    );
}

#[test]
fn rescheduling_keeps_the_time_and_zone() {
    let (_dir, mut vault) = vault();
    let task = add(
        &mut vault,
        "call",
        None,
        due_at("2026-12-14", "16:00", Some("Europe/Kyiv")),
    );
    vault
        .reschedule_task(&task.id, Some("2026-12-17"))
        .expect("reschedule");
    assert_eq!(
        vault.task(&task.id).expect("task").due,
        due_at("2026-12-17", "16:00", Some("Europe/Kyiv"))
    );

    vault.reschedule_task(&task.id, None).expect("clear");
    assert_eq!(vault.task(&task.id).expect("task").due, None);
}

#[test]
fn completing_hides_a_task_and_can_be_undone() {
    let (_dir, mut vault) = vault();
    let task = add(&mut vault, "pay invoice", None, due("2026-12-14"));

    vault.set_task_completed(&task.id, true).expect("complete");
    assert_eq!(vault.space_tasks(INBOX_SPACE_ID, false).expect("tasks"), []);
    let all = vault.space_tasks(INBOX_SPACE_ID, true).expect("tasks");
    assert!(all.first().expect("a task").completed);
    assert_eq!(
        vault
            .spaces()
            .expect("spaces")
            .first()
            .expect("inbox")
            .open_tasks,
        0
    );

    vault.set_task_completed(&task.id, false).expect("reopen");
    assert_eq!(day(&vault, "2026-12-14"), ["pay invoice"]);
    assert_eq!(
        vault
            .spaces()
            .expect("spaces")
            .first()
            .expect("inbox")
            .open_tasks,
        1
    );
}

#[test]
fn a_deleted_task_goes_to_the_trash_and_can_be_restored() {
    let (_dir, mut vault) = vault();
    let task = add(&mut vault, "old idea", None, due("2026-12-14"));

    vault.delete_task(&task.id).expect("delete");
    assert_eq!(day(&vault, "2026-12-14"), [] as [&str; 0]);
    assert!(matches!(vault.task(&task.id), Err(Error::NotFound("task"))));
    let trash = vault.trash().expect("trash");
    assert_eq!(trash.tasks.len(), 1);
    let trashed = trash.tasks.first().expect("one");
    assert_eq!(
        (trashed.title.as_str(), trashed.days_left),
        ("old idea", 30)
    );

    vault.restore_task(&task.id).expect("restore");
    assert_eq!(vault.task(&task.id).expect("task").title, "old idea");
    assert_eq!(vault.trash().expect("trash").tasks, []);
    assert!(matches!(
        vault.restore_task(&task.id),
        Err(Error::NotFound("task"))
    ));
}

#[test]
fn deleting_a_space_takes_its_tasks_and_restoring_brings_back_exactly_those() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    add(&mut vault, "keep 1", Some(&work), None);
    add(&mut vault, "keep 2", Some(&work), due("2026-12-14"));
    let earlier = add(&mut vault, "deleted earlier", Some(&work), None);
    vault.delete_task(&earlier.id).expect("delete one first");

    assert_eq!(
        vault.delete_space(&work).expect("delete space"),
        Removed {
            tasks: 2,
            events: 0,
            feeds: 0
        }
    );
    assert_eq!(
        vault
            .spaces()
            .expect("spaces")
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["Inbox"]
    );
    assert_eq!(day(&vault, "2026-12-14"), [] as [&str; 0]);

    // The Trash shows the space once, with its task count, and the task that
    // was deleted on its own separately.
    let trash = vault.trash().expect("trash");
    let space = trash.spaces.first().expect("the space");
    assert_eq!((space.name.as_str(), space.task_count), ("Work", 2));
    assert_eq!(
        trash
            .tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>(),
        ["deleted earlier"]
    );

    vault.restore_space(&work).expect("restore space");
    assert_eq!(
        titles(&vault.space_tasks(&work, false).expect("tasks")),
        ["keep 1", "keep 2"]
    );
    assert_eq!(
        vault
            .trash()
            .expect("trash")
            .tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>(),
        ["deleted earlier"],
        "a task deleted before the space stays deleted"
    );
}

#[test]
fn restoring_a_task_whose_space_is_gone_puts_it_in_the_inbox() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let task = add(&mut vault, "orphan", Some(&work), None);
    vault.delete_task(&task.id).expect("delete task");
    vault.delete_space(&work).expect("delete space");

    vault.restore_task(&task.id).expect("restore");
    assert_eq!(vault.task(&task.id).expect("task").space_id, INBOX_SPACE_ID);
}

#[test]
fn each_space_has_a_color_of_its_own_until_they_run_out() {
    use engine::spaces::Color;
    let (_dir, mut vault) = vault();
    let colors = |vault: &Vault| -> Vec<(String, Color)> {
        vault
            .spaces()
            .expect("spaces")
            .into_iter()
            .map(|space| (space.name, space.color))
            .collect()
    };

    // The Inbox was never given a color, so it shows in the first one.
    assert_eq!(colors(&vault), [("Inbox".to_string(), Color::Slate)]);

    // New spaces take the next free color, or the one asked for.
    let work = vault.create_space("Work").expect("space");
    vault
        .create_space_colored("Home", Some(Color::Plum))
        .expect("space");
    vault.create_space("Talks").expect("space");
    assert_eq!(
        colors(&vault),
        [
            ("Inbox".to_string(), Color::Slate),
            ("Work".to_string(), Color::Steel),
            ("Home".to_string(), Color::Plum),
            ("Talks".to_string(), Color::Sage),
        ]
    );

    // Taking the Inbox's color moves the Inbox, which has none of its own, on.
    vault.set_space_color(&work, Color::Slate).expect("color");
    assert_eq!(
        colors(&vault).get(..2),
        Some(
            [
                ("Inbox".to_string(), Color::Steel),
                ("Work".to_string(), Color::Slate)
            ]
            .as_slice()
        )
    );

    // With every color taken they are handed out again.
    for n in 0..12 {
        vault.create_space(&format!("Extra {n}")).expect("space");
    }
    assert_eq!(colors(&vault).len(), 16);
    assert!(matches!(
        vault.set_space_color("0193b2c4-d5e6-7000-8000-00000000dead", Color::Clay),
        Err(Error::NotFound("space"))
    ));
}

#[test]
fn spaces_are_named_ordered_and_the_inbox_is_protected() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("  Work ").expect("space");
    let home = vault.create_space("Home").expect("space");
    let talks = vault.create_space("Speaking").expect("space");
    let names = |vault: &Vault| -> Vec<String> {
        vault
            .spaces()
            .expect("spaces")
            .into_iter()
            .map(|s| s.name)
            .collect()
    };
    assert_eq!(names(&vault), ["Inbox", "Work", "Home", "Speaking"]);

    vault.move_space(&talks, Some(&work)).expect("move");
    assert_eq!(names(&vault), ["Inbox", "Speaking", "Work", "Home"]);
    vault.move_space(&talks, None).expect("to the end");
    assert_eq!(names(&vault), ["Inbox", "Work", "Home", "Speaking"]);

    vault.rename_space(&home, "Personal").expect("rename");
    vault
        .rename_space(INBOX_SPACE_ID, "In tray")
        .expect("the Inbox can be renamed");
    assert_eq!(names(&vault), ["In tray", "Work", "Personal", "Speaking"]);

    assert!(vault.create_space("   ").is_err());
    assert!(vault.rename_space(&home, "").is_err());
    assert!(vault.delete_space(INBOX_SPACE_ID).is_err());
    assert!(vault.move_space(INBOX_SPACE_ID, None).is_err());
    assert!(matches!(
        vault.rename_space("no-such-space", "x"),
        Err(Error::NotFound("space"))
    ));
}

#[test]
fn the_trash_is_erased_after_thirty_days() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Secret project").expect("space");
    add(&mut vault, "in the space", Some(&work), None);
    let task = add(&mut vault, "private note", None, None);
    vault.delete_task(&task.id).expect("delete task");
    vault.delete_space(&work).expect("delete space");

    // Still restorable on day 29.
    vault.set_now(Some(at("2027-01-12T10:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.purge_expired().expect("purge"), 0);
    let trash = vault.trash().expect("trash");
    assert_eq!(trash.tasks.first().expect("task").days_left, 1);

    // Gone on day 31: the task, the space and the task inside it.
    vault.set_now(Some(at("2027-01-14T10:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.purge_expired().expect("purge"), 3);
    let trash = vault.trash().expect("trash");
    assert_eq!((trash.spaces.len(), trash.tasks.len()), (0, 0));
    assert!(matches!(
        vault.restore_task(&task.id),
        Err(Error::NotFound("task"))
    ));
    assert!(matches!(
        vault.restore_space(&work),
        Err(Error::NotFound("space"))
    ));
    assert_eq!(vault.purge_expired().expect("purge again"), 0);
}
