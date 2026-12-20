//! Reminders: when they come due, that each is given once, and which count
//! as missed, driven through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use engine::dates::{Due, Now};
use engine::events::{NewEvent, When};
use engine::feeds::{FeedEdit, NewFeed};
use engine::keystore::MemoryKeyStore;
use engine::reminders::{Kind, Reminder};
use engine::settings::TimeFormat;
use engine::tasks::{NewTask, Repeat, Task, TaskEdit};
use engine::{Error, Vault};

/// A Monday morning in Kyiv (UTC+2).
const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

/// A calendar with a call on Monday at 18:00 Kyiv time, a declined review
/// at 19:00, and a weekly standup at 09:30 on Mondays and Wednesdays.
const WORK: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Example//Calendar//EN\r
BEGIN:VEVENT\r
UID:call@example\r
DTSTART:20261214T160000Z\r
DTEND:20261214T163000Z\r
SUMMARY:Customer call\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:review@example\r
DTSTART:20261214T170000Z\r
DTEND:20261214T173000Z\r
SUMMARY:Review\r
ORGANIZER:mailto:boss@example.com\r
ATTENDEE;PARTSTAT=DECLINED:mailto:me@example.com\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:standup@example\r
DTSTART;TZID=Europe/Kyiv:20261207T093000\r
DTEND;TZID=Europe/Kyiv:20261207T094500\r
RRULE:FREQ=WEEKLY;BYDAY=MO,WE\r
SUMMARY:Standup\r
END:VEVENT\r
END:VCALENDAR\r
";

fn at(moment: &str) -> Now {
    Now::at(moment.parse().expect("a zoned date-time"))
}

/// Moves the clock to a date and time in Kyiv.
fn go(vault: &mut Vault, moment: &str) {
    vault.set_now(Some(at(&format!("{moment}:00+02:00[Europe/Kyiv]"))));
}

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = Vault::new(dir.path().join("data"), MemoryKeyStore::new());
    vault.start().expect("start");
    vault.create(None).expect("create");
    vault.set_now(Some(at(NOW)));
    (dir, vault)
}

fn task(vault: &mut Vault, title: &str, date: &str, time: Option<&str>, reminders: &[u32]) -> Task {
    vault
        .create_task(&NewTask {
            title: title.into(),
            due: Some(Due {
                date: date.into(),
                time: time.map(Into::into),
                zone: None,
            }),
            reminders: reminders.to_vec(),
            ..NewTask::default()
        })
        .expect("create task")
}

fn edit_of(task: &Task) -> TaskEdit {
    TaskEdit {
        title: task.title.clone(),
        notes: task.notes.clone(),
        tags: task.tags.clone(),
        due: task.due.clone(),
        start_date: task.start_date.clone(),
        work: task.work.clone(),
        repeat: task.repeat,
        event_id: task.event_id.clone(),
        reminders: task.reminders.clone(),
        due_at_cfp: task.due_at_cfp,
    }
}

/// What was handed out, as `title: summary`, with `(missed)` where it was.
fn lines(reminders: &[Reminder]) -> Vec<String> {
    reminders
        .iter()
        .map(|reminder| {
            let missed = if reminder.missed { " (missed)" } else { "" };
            format!("{}: {}{missed}", reminder.title, reminder.summary)
        })
        .collect()
}

fn taken(vault: &mut Vault) -> Vec<String> {
    lines(&vault.take_reminders().expect("take"))
}

const NONE: [&str; 0] = [];

#[test]
fn a_reminder_comes_due_its_minutes_before_and_is_given_once() {
    let (_dir, mut vault) = vault();
    let slides = task(
        &mut vault,
        "Slides",
        "2026-12-14",
        Some("15:00"),
        &[10, 60, 10],
    );
    // Tidied: no repeats, longest first.
    assert_eq!(slides.reminders, [60, 10]);

    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-14T13:59");
    assert_eq!(taken(&mut vault), NONE);

    go(&mut vault, "2026-12-14T14:00");
    let due = vault.take_reminders().expect("take");
    assert_eq!(lines(&due), ["Slides: Due today at 15:00"]);
    assert_eq!(due[0].kind, Kind::Task);
    assert_eq!(due[0].item_id, slides.id);
    assert_eq!(due[0].local.date, "2026-12-14");
    assert_eq!(due[0].local.time.as_deref(), Some("15:00"));
    assert_eq!(taken(&mut vault), NONE);

    // A few minutes late is still an announcement, not a miss.
    go(&mut vault, "2026-12-14T14:54");
    assert_eq!(taken(&mut vault), ["Slides: Due today at 15:00"]);
    assert_eq!(taken(&mut vault), NONE);
    assert_eq!(vault.missed_reminders().expect("missed"), []);
}

#[test]
fn a_reminder_that_came_due_while_away_is_missed_until_dismissed() {
    let (_dir, mut vault) = vault();
    task(
        &mut vault,
        "Call the bank",
        "2026-12-14",
        Some("18:00"),
        &[0],
    );
    vault
        .create_event(&NewEvent {
            title: "Dinner".into(),
            when: When {
                start_date: "2026-12-15".into(),
                end_date: "2026-12-15".into(),
                start_time: Some("19:00".into()),
                end_time: Some("21:00".into()),
                zone: None,
            },
            reminders: vec![120],
            ..NewEvent::default()
        })
        .expect("create event");

    // Back two days later: both are handed out as missed, oldest first.
    go(&mut vault, "2026-12-16T09:00");
    let expected = [
        "Call the bank: Was due Mon, Dec 14 at 18:00 (missed)",
        "Dinner: Started yesterday at 19:00 (missed)",
    ];
    assert_eq!(taken(&mut vault), expected);
    assert_eq!(taken(&mut vault), NONE);
    // They stay listed, across restarts, until dismissed.
    assert_eq!(lines(&vault.missed_reminders().expect("missed")), expected);
    vault.dismiss_missed_reminders().expect("dismiss");
    assert_eq!(vault.missed_reminders().expect("missed"), []);
    assert_eq!(taken(&mut vault), NONE);
}

#[test]
fn a_reminder_more_than_a_week_old_is_let_go() {
    let (_dir, mut vault) = vault();
    task(&mut vault, "Old", "2026-12-15", Some("12:00"), &[0]);
    go(&mut vault, "2026-12-23T09:00");
    assert_eq!(taken(&mut vault), NONE);
}

#[test]
fn an_item_without_a_time_is_reminded_about_at_the_set_time_of_day() {
    let (_dir, mut vault) = vault();
    assert_eq!(vault.settings().expect("settings").reminder_time, "09:00");
    task(&mut vault, "Renew passport", "2026-12-16", None, &[0, 1440]);

    go(&mut vault, "2026-12-15T08:59");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-15T09:00");
    let due = vault.take_reminders().expect("take");
    assert_eq!(lines(&due), ["Renew passport: Due tomorrow"]);
    assert_eq!(due[0].local.time, None);

    // The time of day can be changed; reminders count back from the new one.
    let saved = vault.set_reminder_time("07:30").expect("set");
    assert_eq!(saved.reminder_time, "07:30");
    assert!(matches!(
        vault.set_reminder_time("25:00"),
        Err(Error::Invalid(_))
    ));
    go(&mut vault, "2026-12-16T07:29");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-16T07:30");
    assert_eq!(taken(&mut vault), ["Renew passport: Due today"]);
}

#[test]
fn saving_an_item_does_not_announce_reminders_already_past() {
    let (_dir, mut vault) = vault();
    // Due in half an hour, with a reminder an hour before: that moment has gone.
    let soon = task(&mut vault, "Soon", "2026-12-14", Some("10:30"), &[60, 10]);
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-14T10:20");
    assert_eq!(taken(&mut vault), ["Soon: Due today at 10:30"]);

    // Moved to another time, it is reminded about again.
    let mut edit = edit_of(&soon);
    edit.due = Some(Due {
        date: "2026-12-14".into(),
        time: Some("16:00".into()),
        zone: None,
    });
    vault.update_task(&soon.id, &edit).expect("update");
    go(&mut vault, "2026-12-14T15:00");
    assert_eq!(taken(&mut vault), ["Soon: Due today at 16:00"]);
}

#[test]
fn a_completed_task_is_not_reminded_about() {
    let (_dir, mut vault) = vault();
    let done = task(&mut vault, "Done", "2026-12-14", Some("12:00"), &[0]);
    vault
        .set_task_completed(&done.id, true, None)
        .expect("complete");
    go(&mut vault, "2026-12-14T12:00");
    assert_eq!(taken(&mut vault), NONE);

    // Reopened after its time, it does not turn up as missed either.
    go(&mut vault, "2026-12-14T13:00");
    vault
        .set_task_completed(&done.id, false, None)
        .expect("reopen");
    assert_eq!(taken(&mut vault), NONE);
}

#[test]
fn a_calendar_feed_reminds_about_each_event_the_user_has_not_declined() {
    let (_dir, mut vault) = vault();
    let feed = vault
        .create_feed(&NewFeed {
            url: "https://calendar.example.com/private/secret-token/basic.ics".into(),
            email: Some("me@example.com".into()),
            reminder: Some(10),
            ..NewFeed::default()
        })
        .expect("create feed");
    assert_eq!(feed.reminder, Some(10));
    // Monday's standup was at 09:30: on first fetch that is not a miss.
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    assert_eq!(taken(&mut vault), NONE);

    go(&mut vault, "2026-12-14T17:50");
    assert_eq!(taken(&mut vault), ["Customer call: Starts today at 18:00"]);
    // Fetching the feed again gives its events new ids, not new reminders.
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    assert_eq!(taken(&mut vault), NONE);
    // The declined review at 19:00 is passed over.
    go(&mut vault, "2026-12-14T18:55");
    assert_eq!(taken(&mut vault), NONE);
    // Each date of a repeating event has its own reminder.
    go(&mut vault, "2026-12-16T09:20");
    let due = vault.take_reminders().expect("take");
    assert_eq!(lines(&due), ["Standup: Starts today at 09:30"]);
    assert_eq!(due[0].kind, Kind::External);
    assert_eq!(due[0].item_id, feed.id);

    // Switched off and on again: nothing from before the change is announced.
    let mut edit = FeedEdit {
        name: feed.name.clone(),
        tags: feed.tags.clone(),
        url: None,
        email: feed.email.clone(),
        reminder: None,
    };
    assert_eq!(
        vault.update_feed(&feed.id, &edit).expect("off").reminder,
        None
    );
    go(&mut vault, "2026-12-21T09:25");
    assert_eq!(taken(&mut vault), NONE);
    edit.reminder = Some(30);
    vault.update_feed(&feed.id, &edit).expect("on");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-23T09:00");
    assert_eq!(taken(&mut vault), ["Standup: Starts today at 09:30"]);
}

#[test]
fn times_in_a_reminder_follow_the_time_format() {
    let (_dir, mut vault) = vault();
    vault.set_time_format(TimeFormat::TwelveHour).expect("set");
    task(&mut vault, "Slides", "2026-12-14", Some("15:05"), &[0]);
    task(&mut vault, "Lunch", "2026-12-14", Some("12:00"), &[0]);
    go(&mut vault, "2026-12-14T15:05");
    assert_eq!(
        taken(&mut vault),
        [
            "Lunch: Was due today at 12:00 pm (missed)",
            "Slides: Due today at 3:05 pm"
        ]
    );
}

#[test]
fn too_many_or_too_distant_reminders_are_refused() {
    let (_dir, mut vault) = vault();
    let refused = |reminders: &[u32]| NewTask {
        title: "Task".into(),
        reminders: reminders.to_vec(),
        ..NewTask::default()
    };
    assert!(matches!(
        vault.create_task(&refused(&[1, 2, 3, 4, 5, 6])),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.create_task(&refused(&[28 * 24 * 60 + 1])),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn closing_the_window_keeps_bydyk_running_unless_turned_off() {
    let (_dir, mut vault) = vault();
    assert!(vault.settings().expect("settings").keep_running);
    assert!(vault.keeps_running());
    let saved = vault.set_keep_running(false).expect("set");
    assert!(!saved.keep_running);
    assert!(!vault.keeps_running());
}

#[test]
fn a_task_with_a_time_to_work_on_it_is_reminded_about_that_and_not_the_deadline() {
    let (_dir, mut vault) = vault();
    let slides = task(&mut vault, "Slides", "2026-12-14", Some("17:00"), &[10, 1]);
    let mut edit = edit_of(&slides);
    edit.work = Some(Due {
        date: "2026-12-14".into(),
        time: Some("12:00".into()),
        zone: None,
    });
    vault.update_task(&slides.id, &edit).expect("update");

    go(&mut vault, "2026-12-14T11:49");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-14T11:50");
    assert_eq!(taken(&mut vault), ["Slides: Planned for today at 12:00"]);
    go(&mut vault, "2026-12-14T11:59");
    assert_eq!(taken(&mut vault), ["Slides: Planned for today at 12:00"]);

    // Nothing more before the deadline.
    go(&mut vault, "2026-12-14T16:59");
    assert_eq!(taken(&mut vault), NONE);

    // With the time to work removed, the deadline is what counts again.
    edit.work = None;
    vault.update_task(&slides.id, &edit).expect("update");
    assert_eq!(taken(&mut vault), NONE, "those already past are not news");
    go(&mut vault, "2026-12-14T17:00");
    assert_eq!(taken(&mut vault), NONE);
}

#[test]
fn a_task_with_only_a_time_to_work_on_it_is_reminded_about() {
    let (_dir, mut vault) = vault();
    vault
        .create_task(&NewTask {
            title: "Tidy".into(),
            work: Some(Due {
                date: "2026-12-14".into(),
                time: Some("12:00".into()),
                zone: None,
            }),
            reminders: vec![10],
            ..NewTask::default()
        })
        .expect("create task");
    go(&mut vault, "2026-12-14T11:50");
    assert_eq!(taken(&mut vault), ["Tidy: Planned for today at 12:00"]);
}

#[test]
fn the_reminders_set_in_one_go_are_ten_and_one_minute_until_changed() {
    let (_dir, mut vault) = vault();
    assert_eq!(vault.settings().expect("settings").reminder_preset, [10, 1]);

    let saved = vault.set_reminder_preset(&[5, 30, 5]).expect("set");
    assert_eq!(saved.reminder_preset, [30, 5]);
    assert!(matches!(
        vault.set_reminder_preset(&[1, 2, 3, 4, 5, 6]),
        Err(Error::Invalid(_))
    ));
    assert_eq!(vault.settings().expect("settings").reminder_preset, [30, 5]);

    // None at all is a choice too, not a return to the default.
    let none = vault.set_reminder_preset(&[]).expect("clear");
    assert_eq!(none.reminder_preset, [] as [u32; 0]);
}

#[test]
fn a_repeating_task_is_reminded_about_on_each_day_it_is_not_done() {
    let (_dir, mut vault) = vault();
    let stretch = vault
        .create_task(&NewTask {
            title: "Stretch".into(),
            work: Some(Due {
                date: "2026-12-14".into(),
                time: Some("12:00".into()),
                zone: None,
            }),
            repeat: Some(Repeat::Daily),
            reminders: vec![10],
            ..NewTask::default()
        })
        .expect("create task");

    go(&mut vault, "2026-12-14T11:50");
    assert_eq!(taken(&mut vault), ["Stretch: Planned for today at 12:00"]);
    go(&mut vault, "2026-12-15T11:50");
    assert_eq!(taken(&mut vault), ["Stretch: Planned for today at 12:00"]);

    // Done ahead of time for Wednesday: no reminder that day, one the next.
    vault
        .set_task_completed(&stretch.id, true, Some("2026-12-16"))
        .expect("complete");
    go(&mut vault, "2026-12-16T11:52");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-17T11:52");
    assert_eq!(taken(&mut vault), ["Stretch: Planned for today at 12:00"]);
}

#[test]
fn a_task_repeating_every_week_is_reminded_about_once_a_week() {
    let (_dir, mut vault) = vault();
    vault
        .create_task(&NewTask {
            title: "Review".into(),
            work: Some(Due {
                date: "2026-12-14".into(),
                time: Some("12:00".into()),
                zone: None,
            }),
            repeat: Some(Repeat::Weekly),
            reminders: vec![10],
            ..NewTask::default()
        })
        .expect("create task");

    go(&mut vault, "2026-12-14T11:50");
    assert_eq!(taken(&mut vault), ["Review: Planned for today at 12:00"]);
    go(&mut vault, "2026-12-15T11:50");
    assert_eq!(taken(&mut vault), NONE);
    go(&mut vault, "2026-12-21T11:50");
    assert_eq!(taken(&mut vault), ["Review: Planned for today at 12:00"]);
}
