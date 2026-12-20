//! Tags: what a space starts with, what tasks, events and feeds carry, and
//! the rules that keep everything tagged, driven through the vault.

#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use engine::dates::Now;
use engine::events::{EventEdit, NewEvent, When};
use engine::feeds::NewFeed;
use engine::ids::INBOX_SPACE_ID;
use engine::keystore::MemoryKeyStore;
use engine::tags::{Color, Tag};
use engine::tasks::{NewTask, Task, TaskEdit};
use engine::{Error, Vault};

/// A Monday morning in Kyiv (UTC+2).
const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut vault = Vault::new(dir.path().join("data"), MemoryKeyStore::new());
    vault.start().expect("start");
    vault.create(None).expect("create");
    vault.set_now(Some(Now::at(NOW.parse().expect("a zoned date-time"))));
    (dir, vault)
}

/// The tags of a space, in order.
fn tags(vault: &Vault, space: &str) -> Vec<Tag> {
    vault
        .spaces()
        .expect("spaces")
        .into_iter()
        .find(|candidate| candidate.id == space)
        .expect("the space")
        .tags
}

fn names(vault: &Vault, space: &str) -> Vec<String> {
    tags(vault, space).into_iter().map(|tag| tag.name).collect()
}

fn add(vault: &mut Vault, title: &str, space: &str, tags: &[&String]) -> Task {
    vault
        .create_task(&NewTask {
            title: title.into(),
            space_id: Some(space.into()),
            tags: tags.iter().map(|tag| (*tag).clone()).collect(),
            ..NewTask::default()
        })
        .expect("create task")
}

fn retag(vault: &mut Vault, task: &Task, tags: &[&String]) -> engine::Result<Task> {
    vault.update_task(
        &task.id,
        &TaskEdit {
            title: task.title.clone(),
            notes: task.notes.clone(),
            tags: tags.iter().map(|tag| (*tag).clone()).collect(),
            due: task.due.clone(),
            start_date: task.start_date.clone(),
            work: task.work.clone(),
            repeat: task.repeat,
            event_id: task.event_id.clone(),
            reminders: task.reminders.clone(),
            due_at_cfp: task.due_at_cfp,
        },
    )
}

#[test]
fn a_space_starts_with_a_tag_named_after_it_in_a_color_of_its_own() {
    let (_dir, mut vault) = vault();
    let look = |vault: &Vault, space: &str| -> Vec<(String, Color)> {
        tags(vault, space)
            .into_iter()
            .map(|tag| (tag.name, tag.color))
            .collect()
    };
    assert_eq!(
        look(&vault, INBOX_SPACE_ID),
        [("Inbox".to_string(), Color::Slate)]
    );

    let work = vault.create_space("Work").expect("space");
    let home = vault.create_space("Home").expect("space");
    assert_eq!(look(&vault, &work), [("Work".to_string(), Color::Steel)]);
    assert_eq!(look(&vault, &home), [("Home".to_string(), Color::Sage)]);

    // More tags take the next free color, or the one asked for.
    vault.create_tag(&work, "Urgent", None).expect("tag");
    vault
        .create_tag(&work, "  Talks ", Some(Color::Plum))
        .expect("tag");
    assert_eq!(
        look(&vault, &work),
        [
            ("Work".to_string(), Color::Steel),
            ("Urgent".to_string(), Color::Clay),
            ("Talks".to_string(), Color::Plum),
        ]
    );

    // Renaming the space leaves its tags alone.
    vault.rename_space(&work, "Job").expect("rename");
    assert_eq!(names(&vault, &work), ["Work", "Urgent", "Talks"]);
}

#[test]
fn tag_names_are_checked() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let urgent = vault.create_tag(&work, "Urgent", None).expect("tag");

    for bad in ["", "   ", "urgent", " WORK ", &"x".repeat(41)] {
        assert!(
            matches!(vault.create_tag(&work, bad, None), Err(Error::Invalid(_))),
            "{bad:?} is refused"
        );
    }
    assert!(matches!(
        vault.update_tag(&urgent, "work", Color::Clay),
        Err(Error::Invalid(_))
    ));
    // Another space can use the same name, and a tag can keep its own.
    vault
        .create_tag(INBOX_SPACE_ID, "Urgent", None)
        .expect("tag");
    vault
        .update_tag(&urgent, "URGENT", Color::Rose)
        .expect("update");
    let tag = tags(&vault, &work).pop().expect("tag");
    assert_eq!((tag.name.as_str(), tag.color), ("URGENT", Color::Rose));

    assert!(matches!(
        vault.create_tag("0193b2c4-d5e6-7000-8000-00000000dead", "Lost", None),
        Err(Error::NotFound("space"))
    ));
    assert!(matches!(
        vault.update_tag("0193b2c4-d5e6-7000-8000-00000000dead", "Lost", Color::Clay),
        Err(Error::NotFound("tag"))
    ));
}

#[test]
fn a_task_gets_the_first_tag_unless_others_are_picked_and_always_keeps_one() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let urgent = vault.create_tag(&work, "Urgent", None).expect("tag");
    let talks = vault.create_tag(&work, "Talks", None).expect("tag");

    let plain = add(&mut vault, "plain", &work, &[]);
    assert_eq!(plain.tags, std::slice::from_ref(&work));
    // Tags come back in the space's order, whatever order they were picked in.
    let picked = add(&mut vault, "picked", &work, &[&talks, &urgent]);
    assert_eq!(picked.tags, [urgent.clone(), talks.clone()]);
    assert_eq!(
        add(&mut vault, "inbox", INBOX_SPACE_ID, &[]).tags,
        [INBOX_SPACE_ID.to_string()]
    );

    let retagged = retag(&mut vault, &plain, &[&talks]).expect("retag");
    assert_eq!(retagged.tags, std::slice::from_ref(&talks));
    let both = retag(&mut vault, &retagged, &[&work, &talks]).expect("retag");
    assert_eq!(both.tags, [work.clone(), talks.clone()]);

    // Never none, and never a tag of another space or one that is not there.
    assert!(matches!(
        retag(&mut vault, &both, &[]),
        Err(Error::Invalid(_))
    ));
    let inbox_tag = INBOX_SPACE_ID.to_string();
    assert!(matches!(
        retag(&mut vault, &both, &[&inbox_tag]),
        Err(Error::NotFound("tag"))
    ));
    assert!(
        vault
            .create_task(&NewTask {
                title: "stray".into(),
                space_id: Some(work.clone()),
                tags: vec![inbox_tag],
                ..NewTask::default()
            })
            .is_err()
    );
    assert_eq!(vault.task(&both.id).expect("task").tags, [work, talks]);
}

#[test]
fn the_order_of_tags_decides_the_first_and_can_be_changed() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let urgent = vault.create_tag(&work, "Urgent", None).expect("tag");
    let talks = vault.create_tag(&work, "Talks", None).expect("tag");
    let task = add(&mut vault, "all three", &work, &[&work, &urgent, &talks]);

    vault.move_tag(&talks, Some(&work)).expect("move");
    assert_eq!(names(&vault, &work), ["Talks", "Work", "Urgent"]);
    assert_eq!(
        vault.task(&task.id).expect("task").tags,
        [talks.clone(), work.clone(), urgent.clone()]
    );
    assert_eq!(
        add(&mut vault, "new", &work, &[]).tags,
        std::slice::from_ref(&talks)
    );

    vault.move_tag(&talks, None).expect("move");
    assert_eq!(names(&vault, &work), ["Work", "Urgent", "Talks"]);
}

#[test]
fn a_tag_cannot_be_deleted_while_something_has_no_other() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    assert!(
        matches!(vault.delete_tag(&work), Err(Error::Invalid(_))),
        "a space keeps at least one tag"
    );

    let urgent = vault.create_tag(&work, "Urgent", None).expect("tag");
    let only = add(&mut vault, "only urgent", &work, &[&urgent]);
    let both = add(&mut vault, "both", &work, &[&work, &urgent]);
    let counts = |vault: &Vault| -> Vec<(u32, u32)> {
        tags(vault, &work)
            .iter()
            .map(|tag| (tag.items, tag.only_tag_of))
            .collect()
    };
    assert_eq!(counts(&vault), [(1, 0), (2, 1)]);
    assert!(matches!(vault.delete_tag(&urgent), Err(Error::Invalid(_))));

    // Retagged, or in the Trash, the task no longer holds the tag.
    vault.delete_task(&only.id).expect("delete task");
    assert_eq!(counts(&vault), [(1, 0), (1, 0)]);
    vault.delete_tag(&urgent).expect("delete tag");
    assert_eq!(names(&vault, &work), ["Work"]);
    assert_eq!(
        vault.task(&both.id).expect("task").tags,
        std::slice::from_ref(&work)
    );

    // A task that comes back without any tag left gets the space's first.
    vault.restore_task(&only.id).expect("restore task");
    assert_eq!(
        vault.task(&only.id).expect("task").tags,
        std::slice::from_ref(&work)
    );

    // Undoing the deletion puts the tag back on what carried it.
    vault.restore_tag(&urgent).expect("restore tag");
    assert_eq!(names(&vault, &work), ["Work", "Urgent"]);
    assert_eq!(
        vault.task(&both.id).expect("task").tags,
        [work.clone(), urgent.clone()]
    );
    assert!(matches!(
        vault.restore_tag(&urgent),
        Err(Error::NotFound("tag"))
    ));

    // A name taken in the meantime is not taken twice.
    vault.delete_tag(&urgent).expect("delete tag");
    vault.create_tag(&work, "urgent", None).expect("tag");
    vault.restore_tag(&urgent).expect("restore tag");
    assert_eq!(names(&vault, &work), ["Work", "urgent", "Urgent 2"]);
}

#[test]
fn what_returns_to_the_inbox_takes_the_inbox_tag() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let task = add(&mut vault, "orphan", &work, &[]);
    vault.delete_task(&task.id).expect("delete task");
    vault.delete_space(&work).expect("delete space");

    vault.restore_task(&task.id).expect("restore");
    let back = vault.task(&task.id).expect("task");
    assert_eq!(back.space_id, INBOX_SPACE_ID);
    assert_eq!(back.tags, [INBOX_SPACE_ID.to_string()]);

    // A space that comes back has its tags, and its things have theirs.
    let home = vault.create_space("Home").expect("space");
    let chores = vault.create_tag(&home, "Chores", None).expect("tag");
    let kept = add(&mut vault, "kept", &home, &[&chores]);
    vault.delete_space(&home).expect("delete space");
    vault.restore_space(&home).expect("restore space");
    assert_eq!(names(&vault, &home), ["Home", "Chores"]);
    assert_eq!(vault.task(&kept.id).expect("task").tags, [chores]);
}

#[test]
fn events_and_feeds_carry_tags_like_tasks() {
    let (_dir, mut vault) = vault();
    let work = vault.create_space("Work").expect("space");
    let talks = vault.create_tag(&work, "Talks", None).expect("tag");

    let event = vault
        .create_event(&NewEvent {
            title: "RustConf".into(),
            space_id: Some(work.clone()),
            when: When {
                start_date: "2026-12-16".into(),
                end_date: "2026-12-16".into(),
                ..When::default()
            },
            ..NewEvent::default()
        })
        .expect("event");
    assert_eq!(event.tags, std::slice::from_ref(&work));
    let edit = |tags: Vec<String>| EventEdit {
        title: event.title.clone(),
        notes: event.notes.clone(),
        location: event.location.clone(),
        tags,
        when: event.when.clone(),
        event_type: event.event_type,
        conference_status: event.conference_status,
        reminders: event.reminders.clone(),
        cfp: event.cfp.clone(),
    };
    assert_eq!(
        vault
            .update_event(&event.id, &edit(vec![talks.clone(), work.clone()]))
            .expect("update")
            .tags,
        [work.clone(), talks.clone()]
    );
    assert!(matches!(
        vault.update_event(&event.id, &edit(Vec::new())),
        Err(Error::Invalid(_))
    ));

    let feed = vault
        .create_feed(&NewFeed {
            url: "https://calendar.example.org/team.ics".into(),
            space_id: Some(work.clone()),
            tags: vec![talks.clone()],
            ..NewFeed::default()
        })
        .expect("feed");
    assert_eq!(feed.tags, std::slice::from_ref(&talks));
    assert_eq!(
        tags(&vault, &work)
            .iter()
            .map(|tag| (tag.items, tag.only_tag_of))
            .collect::<Vec<_>>(),
        [(1, 0), (2, 1)],
        "the feed holds the tag like a task would"
    );
    assert!(matches!(vault.delete_tag(&talks), Err(Error::Invalid(_))));
}
