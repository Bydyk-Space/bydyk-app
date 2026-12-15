# Daybook requirements

Status: agreed baseline, 14 December 2026; events revised 15 December 2026 (no repeating events). Items under "Open questions" are not yet decided.

Daybook is a local-first desktop app for task management and calendar planning. Tasks and events share one calendar, shown a week or a month at a time, and external calendars feed into it.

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
| UI kit   | shadcn-svelte components (Bits UI, Tailwind 4, Lucide icons, Inter font bundled with the app).             |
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
| Start / defer date | The task stays out of the calendar until this date.                                                                                                                 |
| Notes              | Plain text.                                                                                                                                                         |
| Order              | Manual position within its scope, stored as numbered positions (0, 1, 2, ...).                                                                                      |
| Linked event       | Optional; at most one. See "Links".                                                                                                                                 |

A default time zone can be set in Settings. When a task or an event is first given a time, its zone starts as that default; it can be changed or cleared each time. With no default, the zone starts empty and the time follows the user. The setting is kept per device.

Not in the first release: subtasks, tags, recurring tasks, priority.

### Events

- Daybook has its own events: title, scope, when, location, notes (plain text).
- An event has a start and an end, each a date with an optional time. Start and end either both have a time or neither does: without times the event is all-day, covering one or more whole days; with times it runs from the start date and time to the end date and time. The editor always shows date and time for both; setting one time fills in the other. Timed events can be pinned to a time zone the same way a task's due time can; they are stored as entered and shown in local time.
- An event that ends at midnight is not shown on the day that starts then.
- Events do not repeat. (Decided 15 December 2026; repeating events were in the earlier baseline.)
- An event has a type: meeting, appointment, conference or other (the starting value). The list is fixed in the app and can grow.
- Only a conference shows a conference status: `attending` (the starting value), `CFP submitted`, `speaking` (the proposal was accepted), `CFP rejected`.
- The status is a manual control in the event's editor. Nothing sets it automatically, and it is not connected to any task.

### Links between tasks and events

- One event can have many linked tasks. A task links to at most one event.
- Linked tasks are ordinary tasks. None of them has a special role, and a linked task can be in a different scope from its event.
- The link is set from either side: "Add task" in the event's editor, or the Event field in the task's editor.

### Deletion and undo

- Deleting an event deletes its linked tasks, open and completed, after a confirmation dialog that states how many tasks will be removed. An event with no tasks is deleted without asking, like a task.
- Deleting a scope works the same way: its tasks and events go with it, along with the tasks linked to those events, after a confirmation that states how many.
- All deletion is soft: the items are marked deleted, not erased, so the action can be undone.
- Every deletion can be undone: of a task, an event (with its tasks) or a scope (with its tasks and events). After a delete, an "Undo" prompt shows for a few seconds, also on top of an open dialog. Deleted items also sit in a Trash view, where they can be restored for 30 days.
- After 30 days the content is erased: the text is blanked and removed from the change log. An empty marker stays so that other devices learn the item was deleted.
- Undoing the deletion of an event or scope restores it together with the tasks that were removed with it. Tasks deleted separately beforehand stay deleted.
- A task or event restored after its scope was deleted returns to the Inbox. A task restored after its event was deleted comes back without the link.

### Conference workflow

A conference is tracked with the pieces above and nothing else:

1. A multi-day event of type conference, in whichever scope fits.
2. Linked tasks for the work around it: a CFP task due at the CFP closing time (with its time zone), writing the abstract, booking travel.
3. The conference status on the event, changed by hand: attending, then CFP submitted, then speaking if the proposal is accepted.

Both the conference dates and the CFP deadline appear on the calendar.

### External calendars

- Read-only overlay. Daybook never writes to an external calendar.
- Source in the first release: ICS subscription URLs only. The URL is treated as a secret and stored in the encrypted database.
- Each feed is assigned to a scope when it is added. Its events follow that scope's filter toggle.
- Feeds refresh on a polling interval and are cached locally so they show offline.
- Feeds can contain repeating events even though Daybook's own events do not repeat. How those are expanded is an open question for the ICS step.

## Views

### Calendar (home)

The calendar is the main view; there is no separate list of upcoming items. (Decided 15 December 2026; the earlier baseline had a rolling "Upcoming" list as the home view.)

- Two layouts of the same days: a **week** (the default) and a **month**.
  - Week: seven day columns, each listing that day's events and tasks in full. A task can be completed in place. On a narrow window the days stack under one another.
  - Month: a grid of whole weeks with one short line per item.
- Getting around: previous and next (a week or a month at a time), Today, and a date picker that jumps to the week or month containing any chosen day. Going to a scope and back returns to the same week or month.
- The week starts on Monday unless changed in Settings to Sunday or Saturday; the setting is kept per device.
- It mixes tasks (on their due date), Daybook events (on every day they cover), external events, conference dates and CFP deadlines.
- The sidebar lists the scopes, Trash and Settings. The calendar has no entry of its own: it is what opens, and the app's name at the top of the sidebar leads back to it.
- Scope toggles in the sidebar filter it. Switching a scope off removes that scope's tasks, events and feeds; switching it on adds them back.
- Only tasks with a due date appear here. A task without one is found in its scope.
- Tasks with a start date in the future are hidden until that date. Completed tasks stay on their day, struck through.
- Within a day: first events with no start time that day (all-day events, and later days of an event that began earlier), by title; then everything with a time in time order, an event before a task at the same time; then tasks without a time grouped by scope (Inbox first, then scopes in their order), each group in manual order.
- An event that spans several days is shown on each day it covers, as one bar across the days, marked "day 2 of 3" in the week layout. Its start time shows on its first day and its end time on its last.
- An overdue task stays on the day it was due, marked red; there is no separate overdue section, so tasks overdue from earlier weeks are seen by going back or in their scope. Events are never overdue; one that has ended is dimmed.
- Every day has an add button for a new task or event on that day; clicking an item opens it.
- Dragging a task onto another day changes its date and keeps its time. Reordering is done in the scope view. Dragging never changes a task's scope.
- A day view and an hour grid are not in the first release.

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
- Repeating events; a day view and an hour grid in the calendar.
- Any connection between a conference's status and its tasks.
- Writing to external calendars; sign-in integrations with Google, Microsoft or CalDAV.
- Sharing, collaboration, multiple users.
- Sync and mobile (planned, later milestones).
- A separate conference or talk-proposal entity.

## Open questions

Needed before the milestone named in brackets.

1. **Links to external events (ICS overlay).** Whether a task can be linked to a read-only external event, for a conference that already sits in another calendar. Proposed: not in the first release.
2. **Repeating events in feeds (ICS overlay).** Feeds contain repeat rules; Daybook has no repeat engine of its own. Options: expand them with a library, or show only the first occurrence.
3. **Dragging events (later).** Whether an event can be dragged to another day in the calendar or the list, as a task can.
4. **The rejected status (later).** "CFP rejected" was kept from the earlier list of statuses; whether a rejected proposal should instead go back to "attending".
5. **Reminder details (reminders).** Defaults, snooze, several reminders per item, reminders for external events.
6. **Locale (release).** 12/24-hour clock and translations. Times are shown in 24-hour form for now.
7. **Quick capture (reminders).** Global hotkey, natural-language dates.
8. **Data safety (release).** Backup, plain export formats (the database file is unreadable without the key), import from other apps.
9. **Release engineering (release).** Signing certificates, Linux package formats, auto-update channel.
10. **Status and task linkage (later).** Whether and how a conference's status should relate to its linked tasks. Deliberately deferred.
11. **Emptying the Trash by hand (later).** Whether to offer "delete now" in addition to the 30-day erasure.
