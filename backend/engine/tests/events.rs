//! Events, their linked tasks, and how both show in the calendar, driven
//! through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use engine::agenda::{Day, Entry};
use engine::dates::{Due, Now};
use engine::events::{ConferenceStatus, Event, EventEdit, EventType, NewEvent, When};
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

/// `start` and `end` are "2026-12-20" or "2026-12-20 09:00".
fn when(start: &str, end: &str) -> When {
    let split = |text: &str| match text.split_once(' ') {
        Some((date, time)) => (date.to_string(), Some(time.to_string())),
        None => (text.to_string(), None),
    };
    let (start_date, start_time) = split(start);
    let (end_date, end_time) = split(end);
    When {
        start_date,
        end_date,
        start_time,
        end_time,
        zone: None,
    }
}

fn add_event(vault: &mut Vault, title: &str, space: Option<&str>, when: When) -> Event {
    vault
        .create_event(&NewEvent {
            title: title.into(),
            space_id: space.map(Into::into),
            when,
            ..NewEvent::default()
        })
        .expect("create event")
}

fn add_task(vault: &mut Vault, title: &str, due: Option<&str>, event: Option<&str>) -> Task {
    vault
        .create_task(&NewTask {
            title: title.into(),
            due: due.map(|date| Due {
                date: date.into(),
                time: None,
                zone: None,
            }),
            event_id: event.map(Into::into),
            ..NewTask::default()
        })
        .expect("create task")
}

fn timed_task(vault: &mut Vault, title: &str, date: &str, time: &str) -> Task {
    vault
        .create_task(&NewTask {
            title: title.into(),
            due: Some(Due {
                date: date.into(),
                time: Some(time.into()),
                zone: None,
            }),
            ..NewTask::default()
        })
        .expect("create task")
}

fn edit_of(event: &Event) -> EventEdit {
    EventEdit {
        title: event.title.clone(),
        notes: event.notes.clone(),
        location: event.location.clone(),
        tags: event.tags.clone(),
        when: event.when.clone(),
        event_type: event.event_type,
        conference_status: event.conference_status,
        reminders: event.reminders.clone(),
        cfp: event.cfp.clone(),
    }
}

/// A day's lines as text: a task is its title; an event is its title with
/// what the list would show next to it.
fn lines(days: &[Day], date: &str) -> Vec<String> {
    days.iter()
        .find(|day| day.date == date)
        .expect("the day is in the list")
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Task {
                task,
                planned,
                working,
                ..
            } => {
                if *working {
                    format!("{} (working)", task.title)
                } else if *planned {
                    format!("{} (planned)", task.title)
                } else {
                    task.title.clone()
                }
            }
            Entry::Event {
                event,
                day,
                days,
                starts,
                ends,
                ..
            } => {
                let mut parts = vec![event.title.clone()];
                if *days > 1 {
                    parts.push(format!("({day}/{days})"));
                }
                parts.extend(starts.iter().map(|time| format!("from {time}")));
                parts.extend(ends.iter().map(|time| format!("to {time}")));
                parts.join(" ")
            }
            Entry::External { event, .. } => format!("external: {}", event.title),
            Entry::Deadline { event, time, past } => format!(
                "CFP of {}{}{}",
                event.title,
                time.as_ref().map_or_default(|time| format!(" at {time}")),
                if *past { " (past)" } else { "" }
            ),
        })
        .collect()
}

/// The events of several days on a day, each with its lane.
fn lanes<'a>(days: &'a [Day], date: &str) -> Vec<(&'a str, u32)> {
    days.iter()
        .find(|day| day.date == date)
        .expect("the day is in the list")
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Event { event, lane, .. } => lane.map(|lane| (event.title.as_str(), lane)),
            _ => None,
        })
        .collect()
}

/// The calendar for the three weeks around "now".
fn around_now(vault: &Vault) -> Vec<Day> {
    vault
        .calendar("2026-12-07", "2026-12-27")
        .expect("calendar")
        .days
}

fn titles(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|task| task.title.as_str()).collect()
}

const NOTHING: [&str; 0] = [];

#[test]
fn an_event_is_created_with_every_field_and_read_back() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let event = vault
        .create_event(&NewEvent {
            title: "  Planning  ".into(),
            space_id: Some(work.clone()),
            tags: Vec::new(),
            when: when("2026-12-16 14:00", "2026-12-16 15:30"),
            location: Some(" Room 4 ".into()),
            notes: Some("Bring the roadmap.".into()),
            event_type: EventType::Meeting,
            reminders: vec![15],
            cfp: None,
        })
        .expect("create");

    assert_eq!(event.title, "Planning", "titles are trimmed");
    assert_eq!(event.location, "Room 4");
    assert_eq!(event.notes, "Bring the roadmap.");
    assert_eq!(event.space_id, work);
    assert_eq!(event.when, when("2026-12-16 14:00", "2026-12-16 15:30"));
    assert_eq!(event.local.start_time.as_deref(), Some("14:00"));
    assert_eq!(event.local.end_time.as_deref(), Some("15:30"));
    assert_eq!(event.event_type, EventType::Meeting);
    assert!(!event.past);
    assert_eq!(event.task_count, 0);
    assert_eq!(vault.event(&event.id).expect("event"), event);
}

#[test]
fn an_event_without_a_space_or_type_goes_to_the_inbox_as_other() {
    let (_dir, mut vault) = vault();
    let event = add_event(
        &mut vault,
        "Dentist",
        None,
        when("2026-12-15", "2026-12-15"),
    );
    assert_eq!(event.space_id, INBOX_SPACE_ID);
    assert_eq!(event.event_type, EventType::Other);

    let mut edit = edit_of(&event);
    edit.event_type = EventType::Appointment;
    let edited = vault.update_event(&event.id, &edit).expect("update");
    assert_eq!(edited.event_type, EventType::Appointment);
}

#[test]
fn invalid_events_are_refused_and_change_nothing() {
    let (_dir, mut vault) = vault();
    let bad = |vault: &mut Vault, title: &str, when: When| {
        let result = vault.create_event(&NewEvent {
            title: title.into(),
            when,
            ..NewEvent::default()
        });
        assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    };
    bad(&mut vault, "   ", when("2026-12-15", "2026-12-15"));
    bad(&mut vault, "Backwards", when("2026-12-16", "2026-12-15"));
    bad(
        &mut vault,
        "Half timed",
        when("2026-12-15 09:00", "2026-12-15"),
    );
    bad(&mut vault, "No date", when("", ""));

    let missing_space = vault.create_event(&NewEvent {
        title: "Nowhere".into(),
        space_id: Some("0193b2c4-d5e6-7000-8000-00000000dead".into()),
        when: when("2026-12-15", "2026-12-15"),
        ..NewEvent::default()
    });
    assert!(matches!(missing_space, Err(Error::NotFound("space"))));
    assert_eq!(vault.events().expect("events"), []);
}

#[test]
fn a_day_lists_untimed_events_then_everything_timed_then_untimed_tasks() {
    let (_dir, mut vault) = vault();
    add_task(&mut vault, "untimed task", Some("2026-12-15"), None);
    timed_task(&mut vault, "task at 09:00", "2026-12-15", "09:00");
    timed_task(&mut vault, "task at 14:00", "2026-12-15", "14:00");
    add_event(
        &mut vault,
        "Lunch",
        None,
        when("2026-12-15 12:00", "2026-12-15 13:00"),
    );
    add_event(
        &mut vault,
        "Standup",
        None,
        when("2026-12-15 09:00", "2026-12-15 09:15"),
    );
    add_event(
        &mut vault,
        "Zoo day",
        None,
        when("2026-12-15", "2026-12-15"),
    );
    add_event(
        &mut vault,
        "Birthday",
        None,
        when("2026-12-15", "2026-12-15"),
    );

    assert_eq!(
        lines(&around_now(&vault), "2026-12-15"),
        [
            "Birthday",
            "Zoo day",
            "Standup from 09:00 to 09:15",
            "task at 09:00",
            "Lunch from 12:00 to 13:00",
            "task at 14:00",
            "untimed task",
        ]
    );
}

#[test]
fn a_multi_day_event_shows_under_each_of_its_days() {
    let (_dir, mut vault) = vault();
    add_event(
        &mut vault,
        "RustConf",
        None,
        when("2026-12-15", "2026-12-17"),
    );
    // Starts Wednesday evening, ends Friday noon.
    add_event(
        &mut vault,
        "Retreat",
        None,
        when("2026-12-16 18:00", "2026-12-18 12:00"),
    );

    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-14"), NOTHING);
    assert_eq!(lines(&days, "2026-12-15"), ["RustConf (1/3)"]);
    assert_eq!(
        lines(&days, "2026-12-16"),
        ["RustConf (2/3)", "Retreat (1/3) from 18:00"]
    );
    // Each keeps its place from the top on all of its days, so the days of
    // one event line up: RustConf came first and holds the first lane.
    assert_eq!(
        lines(&days, "2026-12-17"),
        ["RustConf (3/3)", "Retreat (2/3)"]
    );
    assert_eq!(lines(&days, "2026-12-18"), ["Retreat (3/3) to 12:00"]);
    assert_eq!(lines(&days, "2026-12-19"), NOTHING);
    assert_eq!(lanes(&days, "2026-12-15"), [("RustConf", 0)]);
    assert_eq!(
        lanes(&days, "2026-12-16"),
        [("RustConf", 0), ("Retreat", 1)]
    );
    assert_eq!(
        lanes(&days, "2026-12-17"),
        [("RustConf", 0), ("Retreat", 1)]
    );
    // On Friday the first lane is empty above it; Retreat stays in the second.
    assert_eq!(lanes(&days, "2026-12-18"), [("Retreat", 1)]);
}

#[test]
fn events_of_several_days_come_first_and_a_freed_lane_is_used_again() {
    let (_dir, mut vault) = vault();
    add_event(
        &mut vault,
        "Offsite",
        None,
        when("2026-12-14", "2026-12-15"),
    );
    add_event(
        &mut vault,
        "Conference",
        None,
        when("2026-12-14", "2026-12-18"),
    );
    add_event(
        &mut vault,
        "Workshop",
        None,
        when("2026-12-17", "2026-12-18"),
    );
    add_event(
        &mut vault,
        "Birthday",
        None,
        when("2026-12-17", "2026-12-17"),
    );
    // Runs over the weekend into the next week, where lanes start afresh.
    add_event(&mut vault, "Trip", None, when("2026-12-19", "2026-12-22"));

    let days = around_now(&vault);
    // The longer of two that start together chooses first.
    assert_eq!(
        lanes(&days, "2026-12-14"),
        [("Conference", 0), ("Offsite", 1)]
    );
    // Offsite is over, so Workshop takes its lane; a one-day event has none
    // and comes after those that do, whatever its title.
    assert_eq!(
        lines(&days, "2026-12-17"),
        ["Conference (4/5)", "Workshop (1/2)", "Birthday"]
    );
    assert_eq!(
        lanes(&days, "2026-12-17"),
        [("Conference", 0), ("Workshop", 1)]
    );
    assert_eq!(lanes(&days, "2026-12-19"), [("Trip", 0)]);
    assert_eq!(lanes(&days, "2026-12-21"), [("Trip", 0)]);
}

#[test]
fn an_event_that_began_before_the_days_asked_for_shows_on_its_remaining_days() {
    let (_dir, mut vault) = vault();
    add_event(
        &mut vault,
        "Long trip",
        None,
        when("2026-12-12", "2026-12-15"),
    );
    add_event(&mut vault, "Over", None, when("2026-12-12", "2026-12-13"));

    // Asked for from the 14th on, the event shows on its remaining days and
    // counts them from its real start; the one that is over does not show.
    let calendar = vault
        .calendar("2026-12-14", "2026-12-20")
        .expect("calendar");
    assert_eq!(lines(&calendar.days, "2026-12-14"), ["Long trip (3/4)"]);
    assert_eq!(lines(&calendar.days, "2026-12-15"), ["Long trip (4/4)"]);
    assert_eq!(lines(&calendar.days, "2026-12-16"), NOTHING);
}

#[test]
fn an_event_pinned_to_another_zone_shows_in_local_time() {
    let (_dir, mut vault) = vault();
    // 20:00 to 21:00 on the 14th in San Francisco is 06:00 to 07:00 on the 15th in Kyiv.
    let talk = add_event(
        &mut vault,
        "Remote talk",
        None,
        When {
            zone: Some("America/Los_Angeles".into()),
            ..when("2026-12-14 20:00", "2026-12-14 21:00")
        },
    );
    assert_eq!(talk.when.start_date, "2026-12-14", "stored as entered");
    assert_eq!(talk.local.start_date, "2026-12-15");
    assert_eq!(talk.local.start_time.as_deref(), Some("06:00"));

    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-14"), NOTHING);
    assert_eq!(
        lines(&days, "2026-12-15"),
        ["Remote talk from 06:00 to 07:00"]
    );
}

#[test]
fn an_event_is_past_once_it_has_ended() {
    let (_dir, mut vault) = vault();
    let early = add_event(
        &mut vault,
        "Breakfast",
        None,
        when("2026-12-14 08:00", "2026-12-14 09:00"),
    );
    let all_day = add_event(&mut vault, "Today", None, when("2026-12-14", "2026-12-14"));
    assert!(early.past, "it ended an hour ago");
    assert!(
        !all_day.past,
        "an all-day event lasts until the day is over"
    );

    // Still listed under today.
    let days = around_now(&vault);
    assert_eq!(
        lines(&days, "2026-12-14"),
        ["Today", "Breakfast from 08:00 to 09:00"]
    );

    vault.set_now(Some(at("2026-12-15T00:30:00+02:00[Europe/Kyiv]")));
    assert!(vault.event(&all_day.id).expect("event").past);
}

#[test]
fn switching_a_space_off_removes_its_events_from_the_list_and_calendar() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    add_event(
        &mut vault,
        "Offsite",
        Some(&work),
        when("2026-12-15", "2026-12-15"),
    );
    add_event(
        &mut vault,
        "Dentist",
        None,
        when("2026-12-15", "2026-12-15"),
    );

    vault.set_space_visible(&work, false).expect("hide");
    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-15"), ["Dentist"]);
    let calendar = vault
        .calendar("2026-12-01", "2026-12-31")
        .expect("calendar");
    assert_eq!(lines(&calendar.days, "2026-12-15"), ["Dentist"]);

    vault.set_space_visible(&work, true).expect("show");
    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-15"), ["Dentist", "Offsite"]);
}

#[test]
fn the_calendar_covers_the_days_asked_for_with_completed_tasks() {
    let (_dir, mut vault) = vault();
    add_event(&mut vault, "Trip", None, when("2026-11-29", "2026-12-02"));
    add_task(&mut vault, "open", Some("2026-12-03"), None);
    let done = add_task(&mut vault, "done", Some("2026-12-03"), None);
    vault
        .set_task_completed(&done.id, true, None)
        .expect("complete");
    vault
        .create_task(&NewTask {
            title: "deferred".into(),
            due: Some(Due {
                date: "2026-12-30".into(),
                time: None,
                zone: None,
            }),
            start_date: Some("2026-12-25".into()),
            ..NewTask::default()
        })
        .expect("create");
    add_task(&mut vault, "outside", Some("2027-01-20"), None);

    let calendar = vault
        .calendar("2026-11-30", "2027-01-10")
        .expect("calendar");
    assert_eq!(calendar.today, "2026-12-14");
    assert_eq!(calendar.days.len(), 42);
    assert_eq!(calendar.days.first().expect("first").date, "2026-11-30");
    assert_eq!(calendar.days.last().expect("last").date, "2027-01-10");

    assert_eq!(lines(&calendar.days, "2026-11-30"), ["Trip (2/4)"]);
    assert_eq!(lines(&calendar.days, "2026-12-02"), ["Trip (4/4)"]);
    // An open task is always on its deadline day; before its start date
    // that is the only place. The open task from 3 December is overdue, so
    // it is also carried on today. The one that was done today is on today
    // and no longer on the day it was due.
    assert_eq!(lines(&calendar.days, "2026-12-03"), ["open"]);
    assert_eq!(lines(&calendar.days, "2026-12-30"), ["deferred"]);
    assert_eq!(
        lines(&calendar.days, "2026-12-14"),
        ["open (working)", "done"]
    );

    vault.set_now(Some(at("2026-12-25T09:00:00+02:00[Europe/Kyiv]")));
    let calendar = vault
        .calendar("2026-11-30", "2027-01-10")
        .expect("calendar");
    assert_eq!(lines(&calendar.days, "2026-12-30"), ["deferred"]);
    assert_eq!(
        lines(&calendar.days, "2026-12-25"),
        ["open (working)", "deferred (working)"]
    );
}

#[test]
fn the_calendar_refuses_a_backwards_or_oversized_range() {
    let (_dir, vault) = vault();
    assert!(matches!(
        vault.calendar("2026-12-10", "2026-12-01"),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.calendar("2026-01-01", "2026-12-31"),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.calendar("December", "2026-12-31"),
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        vault
            .calendar("2026-12-01", "2026-12-01")
            .expect("one day")
            .days
            .len(),
        1
    );
}

#[test]
fn editing_changes_every_field() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let talks = vault.create_tag(&work, "Talks", None).expect("tag");
    let event = add_event(
        &mut vault,
        "Draft",
        Some(&work),
        when("2026-12-15", "2026-12-15"),
    );
    assert_eq!(
        event.tags,
        std::slice::from_ref(&work),
        "the space's first tag"
    );

    let edited = vault
        .update_event(
            &event.id,
            &EventEdit {
                title: "RustConf".into(),
                notes: "Hotel booked.".into(),
                location: "Montreal".into(),
                tags: vec![work.clone(), talks.clone()],
                when: when("2026-12-16", "2026-12-18"),
                event_type: EventType::Conference,
                conference_status: ConferenceStatus::Submitted,
                reminders: Vec::new(),
                cfp: None,
            },
        )
        .expect("update");

    assert_eq!(edited.title, "RustConf");
    assert_eq!(edited.notes, "Hotel booked.");
    assert_eq!(edited.location, "Montreal");
    assert_eq!(edited.tags, [work, talks]);
    assert_eq!(edited.local.end_date, "2026-12-18");
    assert_eq!(edited.event_type, EventType::Conference);
    assert_eq!(edited.conference_status, ConferenceStatus::Submitted);

    let mut backwards = edit_of(&edited);
    backwards.when = when("2026-12-18", "2026-12-16");
    assert!(matches!(
        vault.update_event(&event.id, &backwards),
        Err(Error::Invalid(_))
    ));
    assert_eq!(vault.event(&event.id).expect("event"), edited);
}

#[test]
fn the_conference_status_is_set_by_hand_and_only_on_a_conference() {
    let (_dir, mut vault) = vault();
    let conference = vault
        .create_event(&NewEvent {
            title: "RustConf".into(),
            when: when("2026-12-16", "2026-12-18"),
            event_type: EventType::Conference,
            ..NewEvent::default()
        })
        .expect("create");
    assert_eq!(conference.conference_status, ConferenceStatus::Attending);

    // Completing a linked task does not touch the status.
    let cfp = add_task(
        &mut vault,
        "Submit CFP",
        Some("2026-12-15"),
        Some(&conference.id),
    );
    vault
        .set_task_completed(&cfp.id, true, None)
        .expect("complete");
    assert_eq!(
        vault
            .event(&conference.id)
            .expect("event")
            .conference_status,
        ConferenceStatus::Attending
    );

    for status in [
        ConferenceStatus::Submitted,
        ConferenceStatus::Speaking,
        ConferenceStatus::Rejected,
        ConferenceStatus::Attending,
    ] {
        vault
            .set_conference_status(&conference.id, status)
            .expect("set status");
        assert_eq!(
            vault
                .event(&conference.id)
                .expect("event")
                .conference_status,
            status
        );
    }

    let meeting = add_event(
        &mut vault,
        "Meeting",
        None,
        when("2026-12-15", "2026-12-15"),
    );
    assert!(matches!(
        vault.set_conference_status(&meeting.id, ConferenceStatus::Speaking),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn tasks_link_to_an_event_and_are_listed_with_it() {
    let (_dir, mut vault) = vault();
    let conference = add_event(
        &mut vault,
        "RustConf",
        None,
        when("2026-12-16", "2026-12-18"),
    );
    let travel = add_task(&mut vault, "Book travel", None, Some(&conference.id));
    add_task(
        &mut vault,
        "Submit CFP",
        Some("2026-12-15"),
        Some(&conference.id),
    );
    let slides = add_task(
        &mut vault,
        "Slides",
        Some("2026-12-16"),
        Some(&conference.id),
    );
    let unrelated = add_task(&mut vault, "Unrelated", None, None);

    assert_eq!(travel.event_id.as_deref(), Some(conference.id.as_str()));
    assert_eq!(travel.event_title.as_deref(), Some("RustConf"));
    assert_eq!(unrelated.event_id, None);
    assert_eq!(vault.event(&conference.id).expect("event").task_count, 3);

    // Dated ones by date, then undated; completed ones last.
    vault
        .set_task_completed(&slides.id, true, None)
        .expect("complete");
    assert_eq!(
        titles(&vault.event_tasks(&conference.id).expect("tasks")),
        ["Submit CFP", "Book travel", "Slides"]
    );

    // A linked task is an ordinary task: it shows on its own due date.
    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-15"), ["Submit CFP"]);

    // The link can be added and removed in the task editor.
    let edit = |task: &Task, event_id: Option<&str>| TaskEdit {
        title: task.title.clone(),
        notes: task.notes.clone(),
        tags: task.tags.clone(),
        due: task.due.clone(),
        start_date: task.start_date.clone(),
        work: task.work.clone(),
        repeat: task.repeat,
        event_id: event_id.map(Into::into),
        reminders: task.reminders.clone(),
        due_at_cfp: task.due_at_cfp,
    };
    let linked = vault
        .update_task(&unrelated.id, &edit(&unrelated, Some(&conference.id)))
        .expect("link");
    assert_eq!(linked.event_title.as_deref(), Some("RustConf"));
    let unlinked = vault
        .update_task(&travel.id, &edit(&travel, None))
        .expect("unlink");
    assert_eq!(unlinked.event_id, None);
    assert_eq!(vault.event(&conference.id).expect("event").task_count, 3);

    let missing = vault.update_task(
        &travel.id,
        &edit(&travel, Some("0193b2c4-d5e6-7000-8000-00000000dead")),
    );
    assert!(matches!(missing, Err(Error::NotFound("event"))));
}

#[test]
fn deleting_an_event_takes_its_tasks_and_restoring_brings_back_exactly_those() {
    let (_dir, mut vault) = vault();
    let conference = add_event(
        &mut vault,
        "RustConf",
        None,
        when("2026-12-16", "2026-12-18"),
    );
    add_task(
        &mut vault,
        "Submit CFP",
        Some("2026-12-15"),
        Some(&conference.id),
    );
    let done = add_task(&mut vault, "Book hotel", None, Some(&conference.id));
    vault
        .set_task_completed(&done.id, true, None)
        .expect("complete");
    let earlier = add_task(&mut vault, "Deleted earlier", None, Some(&conference.id));
    vault.delete_task(&earlier.id).expect("delete one first");
    add_task(&mut vault, "Unrelated", Some("2026-12-15"), None);

    assert_eq!(vault.delete_event(&conference.id).expect("delete"), 2);
    assert!(matches!(
        vault.event(&conference.id),
        Err(Error::NotFound("event"))
    ));
    let days = around_now(&vault);
    assert_eq!(lines(&days, "2026-12-15"), ["Unrelated"]);
    assert_eq!(lines(&days, "2026-12-16"), NOTHING);

    // The Trash shows the event once, with its task count, and the task that
    // was deleted on its own separately.
    let trash = vault.trash().expect("trash");
    let trashed = trash.events.first().expect("the event");
    assert_eq!(
        (
            trashed.title.as_str(),
            trashed.task_count,
            trashed.days_left
        ),
        ("RustConf", 2, 30)
    );
    assert_eq!(
        trash
            .tasks
            .iter()
            .map(|task| task.title.as_str())
            .collect::<Vec<_>>(),
        ["Deleted earlier"]
    );

    vault.restore_event(&conference.id).expect("restore");
    assert_eq!(
        titles(&vault.event_tasks(&conference.id).expect("tasks")),
        ["Submit CFP", "Book hotel"]
    );
    let trash = vault.trash().expect("trash");
    assert_eq!(trash.events, []);
    assert_eq!(
        trash
            .tasks
            .iter()
            .map(|task| task.title.as_str())
            .collect::<Vec<_>>(),
        ["Deleted earlier"],
        "a task deleted before the event stays deleted"
    );
}

#[test]
fn a_task_restored_after_its_event_was_deleted_comes_back_unlinked() {
    let (_dir, mut vault) = vault();
    let event = add_event(&mut vault, "Meetup", None, when("2026-12-16", "2026-12-16"));
    let task = add_task(&mut vault, "Bring stickers", None, Some(&event.id));
    vault.delete_task(&task.id).expect("delete task");
    vault.delete_event(&event.id).expect("delete event");

    vault.restore_task(&task.id).expect("restore task");
    assert_eq!(vault.task(&task.id).expect("task").event_id, None);

    // Bringing the event back later does not re-attach it.
    vault.restore_event(&event.id).expect("restore event");
    assert_eq!(vault.event(&event.id).expect("event").task_count, 0);
}

#[test]
fn deleting_a_space_takes_its_events_and_their_tasks() {
    let (_dir, mut vault) = vault();
    let speaking = vault.create_space("Speaking").expect("space");
    let conference = add_event(
        &mut vault,
        "RustConf",
        Some(&speaking),
        when("2026-12-16", "2026-12-18"),
    );
    // Linked to the event but kept in the Inbox.
    let cfp = add_task(
        &mut vault,
        "Submit CFP",
        Some("2026-12-15"),
        Some(&conference.id),
    );
    assert_eq!(cfp.space_id, INBOX_SPACE_ID);
    vault
        .create_task(&NewTask {
            title: "Update bio".into(),
            space_id: Some(speaking.clone()),
            ..NewTask::default()
        })
        .expect("create");
    let space = vault
        .spaces()
        .expect("spaces")
        .into_iter()
        .find(|space| space.id == speaking)
        .expect("the space");
    assert_eq!((space.open_tasks, space.events), (1, 1));

    assert_eq!(
        vault.delete_space(&speaking).expect("delete space"),
        Removed {
            tasks: 2,
            events: 1,
            feeds: 0
        }
    );
    assert_eq!(vault.events().expect("events"), []);
    let trash = vault.trash().expect("trash");
    let trashed = trash.spaces.first().expect("the space");
    assert_eq!((trashed.task_count, trashed.event_count), (2, 1));
    assert_eq!(trash.events, [], "counted on the space, not listed again");
    assert_eq!(trash.tasks, []);

    vault.restore_space(&speaking).expect("restore space");
    let restored = vault.event(&conference.id).expect("event");
    assert_eq!(
        (restored.space_id.as_str(), restored.task_count),
        (speaking.as_str(), 1)
    );
    assert_eq!(
        vault.task(&cfp.id).expect("task").event_title.as_deref(),
        Some("RustConf")
    );
}

#[test]
fn an_event_restored_after_its_space_was_deleted_returns_to_the_inbox() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let event = add_event(
        &mut vault,
        "Offsite",
        Some(&work),
        when("2026-12-16", "2026-12-16"),
    );
    vault.delete_event(&event.id).expect("delete event");
    vault.delete_space(&work).expect("delete space");

    vault.restore_event(&event.id).expect("restore");
    assert_eq!(
        vault.event(&event.id).expect("event").space_id,
        INBOX_SPACE_ID
    );
}

#[test]
fn a_deleted_event_is_erased_after_thirty_days() {
    let (_dir, mut vault) = vault();
    let event = vault
        .create_event(&NewEvent {
            title: "Secret meeting".into(),
            when: when("2026-12-16 10:00", "2026-12-16 11:00"),
            location: Some("Secret place".into()),
            notes: Some("Secret agenda".into()),
            ..NewEvent::default()
        })
        .expect("create");
    add_task(&mut vault, "Secret prep", None, Some(&event.id));
    vault.delete_event(&event.id).expect("delete");

    vault.set_now(Some(at("2027-01-20T10:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.purge_expired().expect("purge"), 2);
    let trash = vault.trash().expect("trash");
    assert_eq!((trash.events.len(), trash.tasks.len()), (0, 0));
    assert!(matches!(
        vault.restore_event(&event.id),
        Err(Error::NotFound("event"))
    ));
}

fn task_edit_of(task: &Task) -> TaskEdit {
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

/// A CFP that closes at the end of a day "anywhere on Earth" (UTC-12).
fn cfp(date: &str) -> Due {
    Due {
        date: date.into(),
        time: Some("23:59".into()),
        zone: Some("Etc/GMT+12".into()),
    }
}

#[test]
fn a_task_due_at_the_cfp_deadline_moves_with_it() {
    let (_dir, mut vault) = vault();
    let conference = vault
        .create_event(&NewEvent {
            title: "RustConf".into(),
            when: when("2027-03-10", "2027-03-12"),
            event_type: EventType::Conference,
            cfp: Some(cfp("2026-12-20")),
            ..NewEvent::default()
        })
        .expect("create event");
    assert_eq!(conference.cfp, Some(cfp("2026-12-20")));

    // Due at the deadline, the task takes it whatever date it was given.
    let submit = vault
        .create_task(&NewTask {
            title: "Submit talk".into(),
            due: Some(Due {
                date: "2026-12-01".into(),
                time: None,
                zone: None,
            }),
            event_id: Some(conference.id.clone()),
            reminders: vec![1440],
            due_at_cfp: true,
            ..NewTask::default()
        })
        .expect("create task");
    assert!(submit.due_at_cfp);
    assert_eq!(submit.due, Some(cfp("2026-12-20")));
    // The end of 20 December anywhere on Earth is the next afternoon in Kyiv.
    let local = submit.local_due.as_ref().expect("local");
    assert_eq!(
        (local.date.as_str(), local.time.as_deref()),
        ("2026-12-21", Some("13:59"))
    );
    let travel = add_task(
        &mut vault,
        "Book travel",
        Some("2026-12-22"),
        Some(&conference.id),
    );
    assert!(!travel.due_at_cfp);

    // The deadline is extended by a week: the task that follows it moves,
    // the one with a date of its own stays.
    let mut edit = edit_of(&conference);
    edit.cfp = Some(cfp("2026-12-27"));
    let extended = vault.update_event(&conference.id, &edit).expect("extend");
    assert_eq!(extended.cfp, Some(cfp("2026-12-27")));
    let submit = vault.task(&submit.id).expect("task");
    assert_eq!(submit.due, Some(cfp("2026-12-27")));
    assert!(submit.due_at_cfp);
    assert_eq!(
        vault.task(&travel.id).expect("task").due.expect("due").date,
        "2026-12-22"
    );
    // Its reminder moved along: a day before the new deadline, not the old.
    vault.set_now(Some(at("2026-12-20T14:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.take_reminders().expect("take"), []);
    vault.set_now(Some(at("2026-12-27T14:00:00+02:00[Europe/Kyiv]")));
    let due = vault.take_reminders().expect("take");
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].title, "Submit talk");

    // Saving the task again keeps it on the deadline, whatever the form says.
    let mut form = task_edit_of(&submit);
    form.due = None;
    let saved = vault.update_task(&submit.id, &form).expect("save");
    assert_eq!(saved.due, Some(cfp("2026-12-27")));

    // Moved to a day of its own, it stops following.
    vault
        .reschedule_task(&submit.id, Some("2026-12-24"))
        .expect("reschedule");
    let moved = vault.task(&submit.id).expect("task");
    assert!(!moved.due_at_cfp);
    assert_eq!(moved.due.expect("due").date, "2026-12-24");
}

#[test]
fn removing_the_cfp_deadline_leaves_its_tasks_with_the_date_they_had() {
    let (_dir, mut vault) = vault();
    let conference = vault
        .create_event(&NewEvent {
            title: "RustConf".into(),
            when: when("2027-03-10", "2027-03-12"),
            event_type: EventType::Conference,
            cfp: Some(cfp("2026-12-20")),
            ..NewEvent::default()
        })
        .expect("create event");
    let submit = add_task(&mut vault, "Submit talk", None, Some(&conference.id));
    let mut form = task_edit_of(&submit);
    form.due_at_cfp = true;
    let submit = vault.update_task(&submit.id, &form).expect("follow");
    assert_eq!(submit.due, Some(cfp("2026-12-20")));

    let mut edit = edit_of(&conference);
    edit.cfp = None;
    assert_eq!(
        vault
            .update_event(&conference.id, &edit)
            .expect("remove")
            .cfp,
        None
    );
    let kept = vault.task(&submit.id).expect("task");
    assert!(!kept.due_at_cfp);
    assert_eq!(kept.due, Some(cfp("2026-12-20")));
}

#[test]
fn only_a_task_of_an_event_with_a_cfp_deadline_can_be_due_at_it() {
    let (_dir, mut vault) = vault();
    let meeting = add_event(
        &mut vault,
        "Planning",
        None,
        when("2026-12-16", "2026-12-16"),
    );
    let following = |event_id: Option<&str>| NewTask {
        title: "Submit talk".into(),
        event_id: event_id.map(Into::into),
        due_at_cfp: true,
        ..NewTask::default()
    };
    assert!(matches!(
        vault.create_task(&following(None)),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        vault.create_task(&following(Some(&meeting.id))),
        Err(Error::Invalid(_))
    ));
    // A deadline that makes no sense is refused like a task's due date.
    let mut edit = edit_of(&meeting);
    edit.cfp = Some(Due {
        date: "2026-12-20".into(),
        time: None,
        zone: Some("Etc/GMT+12".into()),
    });
    assert!(matches!(
        vault.update_event(&meeting.id, &edit),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn a_cfp_deadline_is_a_marker_on_its_day_and_its_task_stays_where_it_was_done() {
    let (_dir, mut vault) = vault();
    let conference = vault
        .create_event(&NewEvent {
            title: "RustConf".into(),
            when: when("2027-03-10", "2027-03-12"),
            event_type: EventType::Conference,
            // The end of 16 December anywhere on Earth: the 17th, 13:59, in Kyiv.
            cfp: Some(cfp("2026-12-16")),
            ..NewEvent::default()
        })
        .expect("create event");
    let submit = vault
        .create_task(&NewTask {
            title: "Submit talk".into(),
            event_id: Some(conference.id.clone()),
            due_at_cfp: true,
            ..NewTask::default()
        })
        .expect("create task");
    let week = |vault: &Vault| {
        vault
            .calendar("2026-12-14", "2026-12-20")
            .expect("calendar")
            .days
    };

    // The deadline's day has the marker and not the task, which is worked
    // on from today.
    let days = week(&vault);
    assert_eq!(lines(&days, "2026-12-14"), ["Submit talk (working)"]);
    assert_eq!(lines(&days, "2026-12-17"), ["CFP of RustConf at 13:59"]);

    // Done on Tuesday, it stays on Tuesday, also once Tuesday is over.
    vault.set_now(Some(at("2026-12-15T11:00:00+02:00[Europe/Kyiv]")));
    vault
        .set_task_completed(&submit.id, true, None)
        .expect("complete");
    for now in [
        "2026-12-15T12:00:00+02:00[Europe/Kyiv]",
        "2026-12-16T09:00:00+02:00[Europe/Kyiv]",
    ] {
        vault.set_now(Some(at(now)));
        let days = week(&vault);
        assert_eq!(lines(&days, "2026-12-15"), ["Submit talk"]);
        assert_eq!(lines(&days, "2026-12-16"), Vec::<String>::new());
        assert_eq!(lines(&days, "2026-12-17"), ["CFP of RustConf at 13:59"]);
    }

    // Reopened, it is back on today; on the deadline's own day too, where
    // the marker alone would not say there is still something to do.
    vault
        .set_task_completed(&submit.id, false, None)
        .expect("reopen");
    assert_eq!(lines(&week(&vault), "2026-12-15"), Vec::<String>::new());
    assert_eq!(
        lines(&week(&vault), "2026-12-16"),
        ["Submit talk (working)"]
    );
    vault.set_now(Some(at("2026-12-17T09:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(
        lines(&week(&vault), "2026-12-17"),
        ["CFP of RustConf at 13:59", "Submit talk (working)"]
    );

    // Once the deadline has gone by the marker says so.
    vault.set_now(Some(at("2026-12-17T14:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(
        lines(&week(&vault), "2026-12-17"),
        ["Submit talk (working)", "CFP of RustConf at 13:59 (past)"]
    );

    // A deadline without a time lasts its day; without one at all, or on
    // an event that is no longer a conference, there is no marker.
    let mut edit = edit_of(&conference);
    edit.cfp = Some(Due {
        date: "2026-12-18".into(),
        time: None,
        zone: None,
    });
    vault.update_event(&conference.id, &edit).expect("update");
    let days = week(&vault);
    assert_eq!(lines(&days, "2026-12-17"), ["Submit talk (working)"]);
    assert_eq!(lines(&days, "2026-12-18"), ["CFP of RustConf"]);
    edit.cfp = None;
    vault.update_event(&conference.id, &edit).expect("update");
    // The task keeps the date as its own and is an ordinary task again.
    assert_eq!(lines(&week(&vault), "2026-12-18"), ["Submit talk"]);
}
