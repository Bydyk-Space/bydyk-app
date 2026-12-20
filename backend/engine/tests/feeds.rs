//! Calendar feeds: subscribing, taking in what was fetched, and how feed
//! events show in the calendar, driven through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use engine::agenda::Entry;
use engine::dates::Now;
use engine::feeds::{Feed, FeedEdit, NewFeed, Response, Which};
use engine::ids::INBOX_SPACE_ID;
use engine::keystore::MemoryKeyStore;
use engine::spaces::Removed;
use engine::{Error, Vault};

/// A Monday morning in Kyiv (UTC+2).
const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";
const URL: &str = "https://calendar.example.com/private/secret-token/basic.ics";

/// A small work calendar: a weekly standup with one date skipped, a
/// three-day offsite, and a one-off call given in UTC.
const WORK: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Example//Calendar//EN\r
X-WR-CALNAME:Team calendar\r
BEGIN:VEVENT\r
UID:standup@example\r
DTSTART;TZID=Europe/Kyiv:20261207T093000\r
DTEND;TZID=Europe/Kyiv:20261207T094500\r
RRULE:FREQ=WEEKLY;BYDAY=MO,WE\r
EXDATE;TZID=Europe/Kyiv:20261216T093000\r
SUMMARY:Standup\r
LOCATION:Room 2\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:offsite@example\r
DTSTART;VALUE=DATE:20261215\r
DTEND;VALUE=DATE:20261218\r
SUMMARY:Offsite\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:call@example\r
DTSTART:20261214T160000Z\r
DTEND:20261214T163000Z\r
SUMMARY:Customer call\r
DESCRIPTION:Dial in from the usual link.\r
END:VEVENT\r
END:VCALENDAR\r
";

/// The same calendar after the offsite was called off.
const WORK_LATER: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Example//Calendar//EN\r
BEGIN:VEVENT\r
UID:call@example\r
DTSTART:20261214T160000Z\r
DTEND:20261214T163000Z\r
SUMMARY:Customer call\r
END:VEVENT\r
END:VCALENDAR\r
";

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

fn subscribe(vault: &mut Vault, name: Option<&str>, space: Option<&str>) -> Feed {
    vault
        .create_feed(&NewFeed {
            url: URL.into(),
            name: name.map(Into::into),
            space_id: space.map(Into::into),
            tags: Vec::new(),
            email: None,
            reminder: None,
        })
        .expect("create feed")
}

fn only_feed(vault: &Vault) -> Feed {
    let feeds = vault.feeds().expect("feeds");
    assert_eq!(feeds.len(), 1);
    feeds.into_iter().next().expect("one feed")
}

/// What the calendar shows on one day: own things by title, feed events as
/// `[feed] title` with their times.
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
            Entry::Event { event, .. } | Entry::Deadline { event, .. } => event.title.clone(),
            Entry::External {
                event,
                day,
                days,
                starts,
                ends,
                ..
            } => {
                let mut parts = vec![format!("[{}] {}", event.feed_name, event.title)];
                if *days > 1 {
                    parts.push(format!("({day}/{days})"));
                }
                parts.extend(starts.iter().map(|time| format!("from {time}")));
                parts.extend(ends.iter().map(|time| format!("to {time}")));
                parts.join(" ")
            }
        })
        .collect()
}

const NOTHING: [&str; 0] = [];

#[test]
fn a_new_feed_is_listed_by_its_server_and_waits_to_be_fetched() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, None, None);

    assert_eq!(feed.name, "calendar.example.com", "no name yet: the server");
    assert_eq!(feed.host, "calendar.example.com");
    assert_eq!(feed.space_id, INBOX_SPACE_ID);
    assert_eq!((feed.events, feed.minutes_since_update), (0, None));
    assert_eq!(feed.error, None);

    // It is due at once, and the request carries the address.
    let due = vault.feed_requests(Which::Due).expect("requests");
    assert_eq!(due.len(), 1);
    let request = due.first().expect("one");
    assert_eq!(
        (request.id.as_str(), request.url.as_str()),
        (feed.id.as_str(), URL)
    );
}

#[test]
fn the_address_never_leaves_through_the_feed_list() {
    let (_dir, mut vault) = vault();
    subscribe(&mut vault, Some("Work"), None);
    let listed = serde_json::to_string(&vault.feeds().expect("feeds")).expect("json");
    assert!(!listed.contains("secret-token"), "{listed}");
}

#[test]
fn invalid_addresses_and_missing_spaces_are_refused() {
    let (_dir, mut vault) = vault();
    let refused = |vault: &mut Vault, url: &str| {
        let result = vault.create_feed(&NewFeed {
            url: url.into(),
            ..NewFeed::default()
        });
        assert!(
            matches!(result, Err(Error::Invalid(_))),
            "{url:?}: {result:?}"
        );
    };
    refused(&mut vault, "");
    refused(&mut vault, "calendar.example.com/basic.ics");
    refused(&mut vault, "ftp://example.com/basic.ics");

    let nowhere = vault.create_feed(&NewFeed {
        url: URL.into(),
        space_id: Some("0193b2c4-d5e6-7000-8000-00000000dead".into()),
        ..NewFeed::default()
    });
    assert!(matches!(nowhere, Err(Error::NotFound("space"))));
    assert_eq!(vault.feeds().expect("feeds"), []);
}

#[test]
fn a_webcal_address_is_fetched_over_https() {
    let (_dir, mut vault) = vault();
    vault
        .create_feed(&NewFeed {
            url: "webcal://calendar.example.com/basic.ics".into(),
            ..NewFeed::default()
        })
        .expect("create");
    let requests = vault.feed_requests(Which::All).expect("requests");
    assert_eq!(
        requests.first().expect("one").url,
        "https://calendar.example.com/basic.ics"
    );
}

#[test]
fn fetched_events_show_in_the_calendar_in_local_time() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, None, None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");

    let feed = only_feed(&vault);
    assert_eq!(feed.name, "Team calendar", "the calendar's own name");
    assert_eq!(feed.minutes_since_update, Some(0));
    assert_eq!(feed.error, None);
    assert!(
        feed.events > 100,
        "the weekly rule is unfolded: {}",
        feed.events
    );

    // Monday: the standup at 09:30 Kyiv time, and the call at 16:00 UTC,
    // which is 18:00 in Kyiv. At 10:00 the standup is over, so it comes last.
    assert_eq!(
        day(&vault, "2026-12-14"),
        [
            "[Team calendar] Customer call from 18:00 to 18:30",
            "[Team calendar] Standup from 09:30 to 09:45",
        ]
    );
    // The offsite covers Tuesday to Thursday; Wednesday's standup is skipped.
    assert_eq!(day(&vault, "2026-12-15"), ["[Team calendar] Offsite (1/3)"]);
    assert_eq!(day(&vault, "2026-12-16"), ["[Team calendar] Offsite (2/3)"]);
    assert_eq!(day(&vault, "2026-12-17"), ["[Team calendar] Offsite (3/3)"]);
    assert_eq!(day(&vault, "2026-12-18"), NOTHING);
    assert_eq!(
        day(&vault, "2026-12-21"),
        ["[Team calendar] Standup from 09:30 to 09:45"]
    );
    assert_eq!(
        day(&vault, "2026-12-23"),
        ["[Team calendar] Standup from 09:30 to 09:45"]
    );
}

#[test]
fn feed_events_sit_in_the_days_order_with_own_events_and_tasks() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, Some("Work"), None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    vault
        .create_task(&engine::tasks::NewTask {
            title: "Send notes".into(),
            due: Some(engine::dates::Due {
                date: "2026-12-14".into(),
                time: Some("12:00".into()),
                zone: None,
            }),
            ..engine::tasks::NewTask::default()
        })
        .expect("task");
    vault
        .create_event(&engine::events::NewEvent {
            title: "Lunch".into(),
            when: engine::events::When {
                start_date: "2026-12-14".into(),
                end_date: "2026-12-14".into(),
                start_time: Some("13:00".into()),
                end_time: Some("14:00".into()),
                zone: None,
            },
            ..engine::events::NewEvent::default()
        })
        .expect("event");

    assert_eq!(
        day(&vault, "2026-12-14"),
        // In time order, with the standup, over by now, below the rest.
        [
            "Send notes",
            "Lunch",
            "[Work] Customer call from 18:00 to 18:30",
            "[Work] Standup from 09:30 to 09:45",
        ]
    );
}

#[test]
fn a_later_fetch_replaces_what_was_stored() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, Some("Work"), None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("first");
    vault.record_feed(&feed.id, Ok(WORK_LATER)).expect("second");

    assert_eq!(only_feed(&vault).events, 1);
    assert_eq!(day(&vault, "2026-12-15"), NOTHING, "the offsite is gone");
    assert_eq!(
        day(&vault, "2026-12-14"),
        ["[Work] Customer call from 18:00 to 18:30"]
    );
    assert_eq!(only_feed(&vault).name, "Work", "a chosen name is kept");
}

#[test]
fn a_failed_fetch_is_reported_and_keeps_what_was_stored() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, Some("Work"), None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("worked");
    let stored = only_feed(&vault).events;

    vault.set_now(Some(at("2026-12-14T11:00:00+02:00[Europe/Kyiv]")));
    vault
        .record_feed(&feed.id, Err("the server answered 503"))
        .expect("record failure");
    let failed = only_feed(&vault);
    assert_eq!(failed.error.as_deref(), Some("the server answered 503"));
    assert_eq!(failed.events, stored);
    assert_eq!(
        failed.minutes_since_update,
        Some(60),
        "since it last worked"
    );
    assert_eq!(day(&vault, "2026-12-15"), ["[Work] Offsite (1/3)"]);

    // A page that is not a calendar is a failure too, not an empty calendar.
    vault
        .record_feed(&feed.id, Ok("<html>Please sign in</html>"))
        .expect("record");
    let not_a_calendar = only_feed(&vault);
    assert!(not_a_calendar.error.is_some());
    assert_eq!(not_a_calendar.events, stored);

    // The next good fetch clears the error.
    vault.record_feed(&feed.id, Ok(WORK)).expect("worked again");
    assert_eq!(only_feed(&vault).error, None);
}

#[test]
fn a_feed_is_due_again_half_an_hour_after_the_last_try() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, None, None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    assert_eq!(vault.feed_requests(Which::Due).expect("requests"), []);
    assert_eq!(vault.feed_requests(Which::All).expect("requests").len(), 1);
    assert_eq!(
        vault
            .feed_requests(Which::One(&feed.id))
            .expect("requests")
            .len(),
        1
    );

    vault.set_now(Some(at("2026-12-14T10:29:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.feed_requests(Which::Due).expect("requests"), []);
    vault.set_now(Some(at("2026-12-14T10:31:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.feed_requests(Which::Due).expect("requests").len(), 1);

    // A failed try also counts, so a broken feed is not hammered.
    vault.record_feed(&feed.id, Err("offline")).expect("record");
    assert_eq!(vault.feed_requests(Which::Due).expect("requests"), []);
}

#[test]
fn a_feed_can_be_renamed_retagged_and_pointed_somewhere_else() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let urgent = vault.create_tag(&work, "Urgent", None).expect("tag");
    let feed = subscribe(&mut vault, None, Some(&work));
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");

    // Saving the form as it is shown changes nothing.
    let shown = only_feed(&vault);
    let same = vault
        .update_feed(
            &feed.id,
            &FeedEdit {
                name: shown.name.clone(),
                tags: shown.tags.clone(),
                url: None,
                email: String::new(),
                reminder: None,
            },
        )
        .expect("update");
    assert_eq!(same, shown);

    let edited = vault
        .update_feed(
            &feed.id,
            &FeedEdit {
                name: "  Team  ".into(),
                tags: vec![urgent.clone()],
                url: None,
                email: String::new(),
                reminder: None,
            },
        )
        .expect("update");
    assert_eq!(
        (edited.name.as_str(), edited.tags.as_slice()),
        ("Team", std::slice::from_ref(&urgent))
    );
    assert_eq!(edited.space_id, work, "a feed stays in its space");
    assert!(
        edited.events > 0,
        "the address did not change, so the events stay"
    );

    // A new address starts from nothing and is due at once.
    let moved = vault
        .update_feed(
            &feed.id,
            &FeedEdit {
                name: "Team".into(),
                tags: vec![urgent],
                url: Some("https://other.example.org/team.ics".into()),
                email: String::new(),
                reminder: None,
            },
        )
        .expect("update");
    assert_eq!(moved.host, "other.example.org");
    assert_eq!((moved.events, moved.minutes_since_update), (0, None));
    assert_eq!(vault.feed_requests(Which::Due).expect("requests").len(), 1);
}

/// A calendar with two invitations: one the user declined, one they accepted.
/// The boss answered them the other way round.
const INVITED: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Example//Calendar//EN\r
BEGIN:VEVENT\r
UID:review@example\r
DTSTART:20261214T120000Z\r
DTEND:20261214T130000Z\r
ATTENDEE;PARTSTAT=ACCEPTED:mailto:boss@example.com\r
ATTENDEE;PARTSTAT=DECLINED:mailto:me@example.com\r
SUMMARY:Review\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:lunch@example\r
DTSTART:20261214T140000Z\r
DTEND:20261214T150000Z\r
ATTENDEE;PARTSTAT=DECLINED:mailto:boss@example.com\r
ATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.com\r
SUMMARY:Lunch\r
END:VEVENT\r
END:VCALENDAR\r
";

/// Each feed event on a day with the user's answer to it.
fn answers(vault: &Vault, date: &str) -> Vec<(String, Option<Response>)> {
    vault
        .calendar(date, date)
        .expect("calendar")
        .days
        .iter()
        .flat_map(|day| &day.entries)
        .filter_map(|entry| match entry {
            Entry::External { event, .. } => Some((event.title.clone(), event.response)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_users_answers_to_invitations_come_with_the_events() {
    let (_dir, mut vault) = vault();
    let feed = vault
        .create_feed(&NewFeed {
            url: URL.into(),
            email: Some("  Me@Example.com ".into()),
            ..NewFeed::default()
        })
        .expect("create feed");
    assert_eq!(feed.email, "me@example.com");

    vault.record_feed(&feed.id, Ok(INVITED)).expect("record");
    assert_eq!(
        answers(&vault, "2026-12-14"),
        // The declined review is not shown: the user is not going.
        [("Lunch".to_string(), Some(Response::Accepted))]
    );

    // Another address shows from the next fetch on; none at all means no answers.
    let edit = |email: &str| FeedEdit {
        name: feed.name.clone(),
        tags: feed.tags.clone(),
        url: None,
        email: email.into(),
        reminder: None,
    };
    let boss = vault
        .update_feed(&feed.id, &edit("boss@example.com"))
        .expect("update");
    assert_eq!(boss.email, "boss@example.com");
    vault.record_feed(&feed.id, Ok(INVITED)).expect("record");
    assert_eq!(
        answers(&vault, "2026-12-14"),
        [("Review".to_string(), Some(Response::Accepted))]
    );

    vault.update_feed(&feed.id, &edit("")).expect("update");
    vault.record_feed(&feed.id, Ok(INVITED)).expect("record");
    assert_eq!(
        answers(&vault, "2026-12-14"),
        [("Review".to_string(), None), ("Lunch".to_string(), None)]
    );

    for bad in ["me", "@example.com", "me@", "me @example.com"] {
        let result = vault.update_feed(&feed.id, &edit(bad));
        assert!(matches!(result, Err(Error::Invalid(_))), "{bad:?}");
    }
}

#[test]
fn a_space_has_a_calendar_of_its_own_even_when_switched_off() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let feed = subscribe(&mut vault, Some("Team"), Some(&work));
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    let other = vault.create_space("Home").expect("space");
    let titles = |calendar: engine::agenda::Calendar| -> Vec<String> {
        calendar
            .days
            .into_iter()
            .flat_map(|day| day.entries)
            .map(|entry| match entry {
                Entry::Task { task, .. } => task.title,
                Entry::Event { event, .. } | Entry::Deadline { event, .. } => event.title,
                Entry::External { event, .. } => event.title,
            })
            .collect()
    };

    // Monday 14 December has the standup and the customer call, both Work's.
    let day = "2026-12-14";
    assert_eq!(
        titles(vault.space_calendar(&work, day, day).expect("calendar")),
        ["Customer call", "Standup"]
    );
    assert_eq!(
        titles(vault.space_calendar(&other, day, day).expect("calendar")),
        Vec::<String>::new()
    );

    // Switched off, Work leaves the shared calendar but keeps its own.
    vault.set_space_visible(&work, false).expect("hide");
    assert_eq!(
        titles(vault.calendar(day, day).expect("calendar")),
        Vec::<String>::new()
    );
    assert_eq!(
        titles(vault.space_calendar(&work, day, day).expect("calendar")).len(),
        2
    );
    assert!(matches!(
        vault.space_calendar("0193b2c4-d5e6-7000-8000-00000000dead", day, day),
        Err(Error::NotFound("space"))
    ));
}

#[test]
fn switching_a_space_off_hides_its_feeds() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let feed = subscribe(&mut vault, Some("Work"), Some(&work));
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");

    vault.set_space_visible(&work, false).expect("hide");
    assert_eq!(day(&vault, "2026-12-15"), NOTHING);
    vault.set_space_visible(&work, true).expect("show");
    assert_eq!(day(&vault, "2026-12-15"), ["[Work] Offsite (1/3)"]);
}

#[test]
fn a_removed_feed_goes_to_the_trash_and_comes_back_with_its_events() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, Some("Work"), None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");

    vault.delete_feed(&feed.id).expect("delete");
    assert_eq!(vault.feeds().expect("feeds"), []);
    assert_eq!(day(&vault, "2026-12-15"), NOTHING);
    assert_eq!(vault.feed_requests(Which::All).expect("requests"), []);
    let trash = vault.trash().expect("trash");
    let trashed = trash.feeds.first().expect("the feed");
    assert_eq!((trashed.name.as_str(), trashed.days_left), ("Work", 30));

    // What arrives for a feed that is gone is ignored.
    vault
        .record_feed(&feed.id, Ok(WORK_LATER))
        .expect("ignored");

    vault.restore_feed(&feed.id).expect("restore");
    assert_eq!(vault.trash().expect("trash").feeds, []);
    assert_eq!(day(&vault, "2026-12-15"), ["[Work] Offsite (1/3)"]);
}

#[test]
fn deleting_a_space_takes_its_feeds_and_restoring_brings_them_back() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let feed = subscribe(&mut vault, Some("Team"), Some(&work));
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    let space = vault
        .spaces()
        .expect("spaces")
        .into_iter()
        .find(|space| space.id == work)
        .expect("the space");
    assert_eq!(space.feeds, 1);

    assert_eq!(
        vault.delete_space(&work).expect("delete space"),
        Removed {
            tasks: 0,
            events: 0,
            feeds: 1
        }
    );
    assert_eq!(vault.feeds().expect("feeds"), []);
    assert_eq!(
        vault.trash().expect("trash").feeds,
        [],
        "it went with the space, so it is not listed on its own"
    );

    vault.restore_space(&work).expect("restore space");
    assert_eq!(only_feed(&vault).space_id, work);
    assert_eq!(day(&vault, "2026-12-15"), ["[Team] Offsite (1/3)"]);
}

#[test]
fn a_feed_restored_after_its_space_was_deleted_returns_to_the_inbox() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let feed = subscribe(&mut vault, Some("Team"), Some(&work));
    vault.delete_feed(&feed.id).expect("delete feed");
    vault.delete_space(&work).expect("delete space");

    vault.restore_feed(&feed.id).expect("restore");
    assert_eq!(only_feed(&vault).space_id, INBOX_SPACE_ID);
}

#[test]
fn a_removed_feed_is_erased_after_thirty_days_with_its_address_and_events() {
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, Some("Work"), None);
    vault.record_feed(&feed.id, Ok(WORK)).expect("record");
    vault.delete_feed(&feed.id).expect("delete");

    vault.set_now(Some(at("2027-01-20T10:00:00+02:00[Europe/Kyiv]")));
    assert_eq!(vault.purge_expired().expect("purge"), 1);
    assert_eq!(vault.trash().expect("trash").feeds, []);
    assert!(matches!(
        vault.restore_feed(&feed.id),
        Err(Error::NotFound("feed"))
    ));
}

/// Takes in a real feed saved to a file and prints what the calendar makes
/// of it, for checking by eye against the calendar it came from. Run by hand:
/// `BYDYK_TEST_FEED_FILE=/path/to/feed.ics cargo test -p engine --test feeds -- --ignored --nocapture`.
#[test]
#[ignore = "needs a feed file"]
fn a_real_feed_file_is_taken_in() {
    let path = std::env::var("BYDYK_TEST_FEED_FILE").expect("BYDYK_TEST_FEED_FILE");
    let text = std::fs::read_to_string(path).expect("read the file");
    let (_dir, mut vault) = vault();
    let feed = subscribe(&mut vault, None, None);
    vault.record_feed(&feed.id, Ok(&text)).expect("record");

    let feed = only_feed(&vault);
    println!(
        "{}: {} events, error: {:?}",
        feed.name, feed.events, feed.error
    );
    assert_eq!(feed.error, None);
    for week in 0..8 {
        let from = format!("2026-12-{:02}", 7 + week * 3);
        let calendar = vault.calendar(&from, &from).expect("calendar");
        for day in &calendar.days {
            for entry in &day.entries {
                if let Entry::External { event, .. } = entry {
                    println!("  {} {}", day.date, event.title);
                }
            }
        }
    }
}
