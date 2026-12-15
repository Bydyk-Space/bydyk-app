# Daybook requirements

Status: agreed baseline, 14 December 2026. Items under "Open questions" are not yet decided.

Daybook is a local-first desktop app for task management and calendar planning. Tasks are the centre of the app; the calendar and external calendars feed into one unified list of what is coming up.

## Product

| Area                     | Decision                                                                                         |
| ------------------------ | ------------------------------------------------------------------------------------------------ |
| Audience                 | Public product, one user per installation. No sharing or collaboration.                          |
| Distribution             | Free and open source under the MIT licence.                                                      |
| Platforms, first release | macOS, Windows, Linux.                                                                           |
| Platforms, later         | iOS and Android, after sync.                                                                     |
| Data                     | Local SQLite database, always encrypted. Works fully offline.                                    |
| Sync                     | After the first release. Self-hosted by each user on their own Cloudflare account (Worker + D1). |

## Stack

| Layer    | Decision                                                                                                   |
| -------- | ---------------------------------------------------------------------------------------------------------- |
| Shell    | Tauri 2.                                                                                                   |
| Frontend | Svelte + TypeScript (SvelteKit in static single-page mode). Renders and collects input only.               |
| Core     | Rust. Owns all SQL, validation, repeat rules, reminders and later sync. The frontend calls typed commands. |
| Storage  | SQLite with SQLCipher encryption, through `rusqlite`.                                                      |

The core must not depend on desktop-only facilities, so it can be reused on mobile. Layouts are built responsive from the start for the same reason. The full list of technical decisions is in [roadmap.md](roadmap.md), step 1.

## Data model

Daybook has three kinds of things the user creates: scopes, tasks and events. There is deliberately no separate conference entity.

### Scopes

- A scope is a top-level area such as Work, Personal or Speaking.
- The hierarchy is one level: Scope > Task. Scopes do not nest and there are no projects inside scopes.
- A built-in default scope (Inbox) receives tasks created without choosing a scope.
- Events and external calendar feeds also belong to a scope.

### Tasks

| Field              | Notes                                                                                                                                                               |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Title              | Required.                                                                                                                                                           |
| Scope              | Required; defaults to Inbox.                                                                                                                                        |
| Done state         | Open or completed, with completion time.                                                                                                                            |
| Due                | A date, optionally with a time, optionally pinned to a time zone. A deadline entered as "23:59 in another zone" is stored in that zone and displayed in local time. |
| Start / defer date | The task stays out of the unified list until this date.                                                                                                             |
| Notes              | Plain text.                                                                                                                                                         |
| Order              | Manual position within its scope, stored as numbered positions (0, 1, 2, ...).                                                                                      |
| Linked event       | Optional; at most one. See "Links".                                                                                                                                 |

A default time zone can be set in Settings. When a task is first given a time, its zone starts as that default; it can be changed or cleared on each task. With no default, the zone starts empty and the time follows the user. The setting is kept per device.

Not in the first release: subtasks, tags, recurring tasks, priority.

### Events

- Daybook has its own events: title, scope, start and end (or all-day), time zone, location, notes.
- Events can repeat. A repeating event supports exceptions: editing or deleting one occurrence without changing the rest.
- An event can be marked as a conference. Only conference events show a submission status:
  `to submit`, `submitted`, `accepted`, `rejected`.
- The status is a manual control on the event. Nothing sets it automatically, and it is not connected to any task.

### Links between tasks and events

- One event can have many linked tasks. A task links to at most one event.
- On a repeating event, a task attaches to one occurrence, not the series.
- Linked tasks are ordinary tasks. None of them has a special role.

### Deletion and undo

- Deleting an event deletes its linked tasks, after a confirmation dialog that states how many tasks will be removed. Deleting one occurrence removes that occurrence's tasks; deleting a series removes the tasks of all its occurrences.
- Deleting a scope works the same way: its tasks go with it, after a confirmation that states how many.
- All deletion is soft: the items are marked deleted, not erased, so the action can be undone.
- After a delete, an "Undo" prompt shows for a few seconds. Deleted items also sit in a Trash view, where they can be restored for 30 days.
- After 30 days the content is erased: the text is blanked and removed from the change log. An empty marker stays so that other devices learn the item was deleted.
- Undoing the deletion of an event or scope restores it together with the tasks that were removed with it. Tasks deleted separately beforehand stay deleted.
- A task restored after its scope was deleted returns to the Inbox.

### Conference workflow

A conference is tracked with the pieces above and nothing else:

1. A multi-day event marked as a conference, in whichever scope fits.
2. Linked tasks for the work around it: a CFP task due at the CFP closing time (with its time zone), writing the abstract, booking travel.
3. The submission status on the event, changed by hand as the CFP progresses.

Both the conference dates and the CFP deadline appear in the unified list and on the calendar.

### External calendars

- Read-only overlay. Daybook never writes to an external calendar.
- Source in the first release: ICS subscription URLs only. The URL is treated as a secret and stored in the encrypted database.
- Each feed is assigned to a scope when it is added. Its events follow that scope's filter toggle.
- Feeds refresh on a polling interval and are cached locally so they show offline.
- Repeating events in feeds are expanded with the same repeat-rule engine as Daybook's own events.

## Views

### Unified list (home)

- One rolling list: overdue tasks first, then today, tomorrow, and the following seven days.
- It mixes tasks (by due date), Daybook events, external events, conference dates and CFP deadlines.
- Scope toggles filter it. Switching a scope off removes that scope's tasks, events and feeds from the list; switching it on adds them back.
- Only tasks with a due date appear here. A task without one is found in its scope.
- Tasks with a start date in the future are hidden until that date.
- Within a day: tasks with a time come first in time order, then tasks without a time grouped by scope (Inbox first, then scopes in their order), each group in manual order. Events will slot in by time.
- A task whose time has passed today stays under today, marked overdue. Tasks from earlier days are in the overdue section.
- Dragging a task onto another day changes its date and keeps its time. Reordering is done in the scope view. Dragging never changes a task's scope.

### Calendar

- Shows Daybook events, external events, and tasks on their due date.
- The same scope toggles apply.

### Scope view

- The tasks of one scope in their manual order.

## Reminders and background behaviour

- Closing the window leaves Daybook running in the tray (Windows, Linux) or menu bar (macOS) so reminders fire.
- Start at login is a setting.
- Reminders missed while the app was not running are shown at next launch.

## Security and encryption

- The local database is always encrypted. There is no unencrypted mode.
- A random root key is generated at first launch and stored in the operating system's keychain. The user is never asked for a password in normal use.
- The database key and, later, the sync key are both derived from the root key.
- At first launch Daybook shows a recovery code: the root key written as grouped letters and digits. The code restores access if the keychain entry is lost, and is entered once on each additional device when sync is set up.
- Without the keychain entry and without the recovery code, the data cannot be recovered. The app must make this clear at first launch.
- Linux systems without a keyring service need a passphrase fallback.
- When sync arrives, content is encrypted on the device before upload, so the copy on Cloudflare is unreadable without the user's key. This is in addition to D1's own at-rest encryption.

## Sync (after first release)

- Each user deploys the sync backend to their own Cloudflare account. There are no Daybook accounts, no billing and no central service.
- Devices authenticate to the user's own deployment with a secret from that deployment.
- The local schema is sync-ready from the first milestone: UUIDv7 identifiers, soft deletes, and a change log.
- Merging is per field, latest edit wins: two devices editing different fields of the same task both keep their change. This works on encrypted field values because only timestamps are compared.

## Out of scope for the first release

- Subtasks, tags, recurring tasks, task priority.
- Any connection between a conference's submission status and its tasks.
- Writing to external calendars; sign-in integrations with Google, Microsoft or CalDAV.
- Sharing, collaboration, multiple users.
- Sync and mobile (planned, later milestones).
- A separate conference or talk-proposal entity.

## Open questions

Needed before the milestone named in brackets.

1. **Links to external events (ICS overlay).** Whether a task can be linked to a read-only external event, for a conference that already sits in another calendar. Proposed: not in the first release.
2. **Multi-day events in the list (events).** Proposed: shown under each day they span, marked "day 2 of 3".
3. **Calendar views (events).** Which of day, week, month are needed first.
4. **Repeat editing (events).** Whether "this and following" is offered alongside "this one" and "all".
5. **Reminder details (reminders).** Defaults, snooze, several reminders per item, reminders for external events.
6. **Locale (events).** Week start, 12/24-hour clock, translations. Times are shown in 24-hour form for now.
7. **Quick capture (reminders).** Global hotkey, natural-language dates.
8. **Data safety (release).** Backup, plain export formats (the database file is unreadable without the key), import from other apps.
9. **Release engineering (release).** Signing certificates, Linux package formats, auto-update channel.
10. **Status and task linkage (later).** Whether and how a conference's submission status should relate to its linked tasks. Deliberately deferred.
11. **Emptying the Trash by hand (later).** Whether to offer "delete now" in addition to the 30-day erasure.
