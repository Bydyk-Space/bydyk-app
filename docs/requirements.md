# Bydyk requirements

Status: agreed baseline, 14 December 2026; events revised 15 December 2026 (no repeating events). Items under "Open questions" are not yet decided.

Bydyk is a local-first desktop app for task management and calendar planning. Tasks and events share one calendar, shown a week or a month at a time, and external calendars feed into it.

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

Bydyk has three kinds of things the user creates: spaces, tasks and events. A space also has tags. There is deliberately no separate conference entity.

Upgrading Bydyk never asks the user for anything (decided 16 December 2026). In the tables that hold the user's data, the database requires nothing but an id: every other field is optional or has a starting value, so a new version can add fields without needing values for what is already stored. What an item must have, such as a title or dates that fit together, is checked by the Rust core whenever the item is saved, by any screen or, later, by sync; the screens only show what the core would refuse. Tests fail if a table breaks the first rule or if a row with nothing but its id breaks a view.

### Spaces

- A space is a top-level area such as Work, Personal or Speaking.
- The hierarchy is one level: Space > Task. Spaces do not nest and there are no projects inside spaces.
- A built-in default space, Home, receives tasks created without choosing a space. It was called Inbox until 24 December 2026; on upgrade it and its first tag were renamed where they still had that name.
- Events and external calendar feeds also belong to a space.
- Each space has an icon, picked from a fixed set of thirty when the space is added or in its settings (decided 18 December 2026). A space that never chose one shows a house (Home) or a folder. The icon is stored on the space as a name and synced; what each name looks like is the app's choice. It is shown beside the space's name, and in the sidebar it is also the space's switch in the calendar's filter, with two states: drawn in full while the space is shown, faint while it is switched off.
- A task, event or feed stays in the space it was added to: the space is chosen when it is added and is not changed afterwards (decided 18 December 2026). The one exception is the Trash rule below: what is restored after its space was deleted returns to Home.

### Tags

Decided 18 December 2026. Spaces no longer have a color of their own; tags do.

- A space has one or more tags. A tag is a name (any text, up to 40 characters, used once per space whatever its case) and a color, one of twelve muted tones. Tags belong to one space and are kept in an order the user sets.
- Every task and event carries at least one tag of its space and can carry several. A feed carries tags the same way, and its events are shown with them.
- A new space starts with one tag named after it. A new tag takes the first color no tag has yet, unless one is picked. Something added without choosing a tag gets the first tag of its space.
- In the calendar and the lists an item is marked by a dot in the colors of its tags: one color for one tag, split in equal parts for several. On events and feed events the dot is filled; on tasks it is hollow while the task is open and filled once it is done, and it also ticks the task off in the week view. A space itself is marked by its icon, not by a color. Feed events do not show their calendar's name in the calendar; it is in the event's details.
- A tag cannot be deleted while it is the only tag of its space, or the only tag of any task, event or feed that is not in the Trash; those are given another tag first. Deleting a tag takes it off everything that carried it and can be undone. Something that returns from the Trash with none of its tags left gets its space's first tag, and so does what returns to Home.
- Stored as two synced tables: `tags` (space, name, color, position) and `item_tags`, one row per item and tag whose id is the two ids together, switched on and off and never removed. Two devices that each add a tag to the same item both keep theirs.
- On upgrade each space got one tag with the space's name and the color it was shown in, and everything in it got that tag. Home's first tag has the same id on every device, like Home.
- "At least one tag" is enforced by the Rust core when something is saved. Reading copes with an item that has none, which is how one can arrive half-way from another device.

### Tasks

| Field              | Notes                                                                                                                                                               |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Title              | Required.                                                                                                                                                           |
| Space              | Required; defaults to Home.                                                                                                                                         |
| Done state         | Open or completed, with completion time.                                                                                                                            |
| Due                | A date, optionally with a time, optionally pinned to a time zone. A deadline entered as "23:59 in another zone" is stored in that zone and displayed in local time. |
| Start / defer date | The task stays out of the calendar until this date.                                                                                                                 |
| Notes              | Plain text.                                                                                                                                                         |
| Order              | Manual position within its space, stored as numbered positions (0, 1, 2, ...).                                                                                      |
| Linked event       | Optional; at most one. See "Links".                                                                                                                                 |

A default time zone can be set in Settings. When a task or an event is first given a time, its zone starts as that default; it can be changed or cleared each time. With no default, the zone starts empty and the time follows the user. The setting is kept per device.

Not in the first release: subtasks, tags, recurring tasks, priority.

### Events

- Bydyk has its own events: title, space, when, location, notes (plain text).
- An event has a start and an end, each a date with an optional time. Start and end either both have a time or neither does: without times the event is all-day, covering one or more whole days; with times it runs from the start date and time to the end date and time. The editor always shows date and time for both; setting one time fills in the other. Timed events can be pinned to a time zone the same way a task's due time can; they are stored as entered and shown in local time.
- An event that ends at midnight is not shown on the day that starts then.
- Events do not repeat. (Decided 15 December 2026; repeating events were in the earlier baseline.)
- An event has a type: meeting, appointment, conference or other (the starting value). The list is fixed in the app and can grow.
- Only a conference shows a conference status: `attending` (the starting value), `CFP submitted`, `speaking` (the proposal was accepted), `CFP rejected`.
- The status is a manual control in the event's editor. Nothing sets it automatically, and it is not connected to any task.
- A conference can have a CFP deadline: a date, optionally with a time and the zone it is pinned to, entered like a task's due date. On the calendar the deadline's day (in the user's time zone) carries a marker that lasts the whole day and is drawn like the conference's own days: "CFP deadline" with the conference's name, and the time it closes at when it has one. The marker is the conference's deadline, not a separate thing: it is not stored, clicking it opens the conference, and it is crossed out once the deadline has gone by. (Marker decided 18 December 2026; before that the deadline showed only through its tasks.)

### Links between tasks and events

- One event can have many linked tasks. A task links to at most one event.
- Linked tasks are ordinary tasks. None of them has a special role, and a linked task can be in a different space from its event.
- A task of a conference that has a CFP deadline can be set to be due at that deadline instead of on a date of its own. Its due date is then the deadline: when the deadline changes, the task moves with it, and so do its reminders and the day work on it starts. Dragging such a task to another day, or removing the deadline, leaves it with a date of its own. Such a task is not put on the deadline's day, which has the marker: while open it shows on today from the day work on it starts (the deadline's own day included), and on the day set to work on it if it has one; once done it stays on the day it was done, like any task.
- The link is set from either side: "Add task" in the event's editor, or the Event field in the task's editor.

### Deletion and undo

- Deleting an event deletes its linked tasks, open and completed, after a confirmation dialog that states how many tasks will be removed. An event with no tasks is deleted without asking, like a task.
- Deleting a space works the same way: its tasks and events go with it, along with the tasks linked to those events, after a confirmation that states how many.
- All deletion is soft: the items are marked deleted, not erased, so the action can be undone.
- Every deletion can be undone: of a task, an event (with its tasks) or a space (with its tasks and events). After a delete, an "Undo" prompt shows for a few seconds, also on top of an open dialog. Deleted items also sit in a Trash view, where they can be restored for 30 days.
- After 30 days the content is erased: the text is blanked and removed from the change log. An empty marker stays so that other devices learn the item was deleted.
- Undoing the deletion of an event or space restores it together with the tasks that were removed with it. Tasks deleted separately beforehand stay deleted.
- A task or event restored after its space was deleted returns to Home. A task restored after its event was deleted comes back without the link.

### Conference workflow

A conference is tracked with the pieces above and nothing else:

1. A multi-day event of type conference, in whichever space fits.
2. The CFP deadline on the event, and linked tasks for the work around it: a CFP task due at the deadline, writing the abstract, booking travel.
3. The conference status on the event, changed by hand: attending, then CFP submitted, then speaking if the proposal is accepted.

Both the conference dates and the CFP deadline appear on the calendar.

### External calendars (calendar feeds)

- Calendars are managed in the settings of the space they belong to, opened with the pencil shown when pointing at a space in the menu (or on the space's page): the dialog lists the space's calendars and adds, edits, refreshes and removes them. There is no separate calendars screen.

- Read-only overlay. Bydyk never writes to an external calendar, and an external event cannot be edited, completed or linked in Bydyk; opening one shows its details.
- Source in the first release: iCalendar (ICS) subscription addresses only, `https://`, `http://` or `webcal://`. The address is a secret: it is stored in the encrypted database, never shown again after it is saved (only the server's name is), and never written to the log.
- Each feed is assigned to a space when it is added. Its events show and hide with that space's toggle. A feed can be given a name; otherwise it takes the calendar's own.
- Feeds are fetched every 30 minutes while Bydyk is open, on request ("Refresh now"), and when added. What was fetched is cached locally, so it shows offline. A fetch that fails is reported on the feed and what was fetched before stays.
- Repeating events in feeds are shown on every date they fall on, including skipped and moved occurrences, although Bydyk's own events do not repeat. They are unfolded when the feed is fetched, from 370 days back to 550 days ahead; a rule with no end is shown up to that horizon, which moves with each fetch.
- Times follow the feed's time zones, including the Windows zone names Outlook uses, and are shown in local time. Cancelled events are left out.
- Bydyk finds the user's answer to each invitation among the event's attendees (accepted, declined, maybe, not answered yet) and shows it in the event's details; a declined event is left out of the calendar altogether. An event that is over, the user's own or from a linked calendar, is dimmed and its title crossed out: nothing more to do. A feed does not say which attendee is the user, so Bydyk takes the one address invited to nearly every event with guests (at least nine in ten, and more than anyone else) to be the calendar's owner. A feed can be given the user's email address instead, for when that guess is wrong; changing it fetches the feed again. For calendars that leave attendees out, no answer is shown.
- Removing a feed is undoable like any deletion: it goes to the Trash for 30 days, and deleting a space takes its feeds with it. When a feed is erased, its address and fetched events go too.
- The subscriptions will sync with everything else; the fetched events will not, since each device fetches for itself.

## Views

### Calendar (home)

The calendar is the main view; there is no separate list of upcoming items. (Decided 15 December 2026; the earlier baseline had a rolling "Upcoming" list as the home view.)

- Two layouts of the same days: a **week** (the default) and a **month**.
  - Week: seven day columns, each listing that day's events and tasks in full. It is a calendar week, starting on the day set in Settings. (A view of today and the six days after it was tried on 18 December 2026 and taken back the same day.) While it shows the current week or month the view follows the date: Bydyk looks at the clock every half minute and whenever its window is shown, so today's mark moves on in the morning and a new week or month appears when it begins; a view moved elsewhere stays where it is. A task can be completed in place. On a narrow window the days stack under one another.
  - Month: a grid of whole weeks with one short line per item.
- Getting around: previous and next (a week or a month at a time), Today, and a date picker that jumps to the week or month containing any chosen day. Going to a space and back returns to the same week or month.
- The week starts on Monday unless changed in Settings to Sunday or Saturday; the setting is kept per device.
- Text size is Small, Medium or Large, set in Settings and kept per device. Medium is the default; everything in the window scales with it.
- Times are written in 24-hour form (15:30) unless changed in Settings to am and pm (3:30 pm); the setting is kept per device and applies everywhere a time is shown or picked.
- It mixes tasks (on their due date), Bydyk events (on every day they cover), external events, conference dates and CFP deadlines.
- The sidebar lists the spaces and Trash. Adding a space and Settings are icons beside the "Spaces" heading, shown while that row is pointed at or reached by keyboard. The calendar with every space in it has no entry of its own: it is what opens. Clicking a space narrows the calendar to that space, and clicking it again shows every space; Trash opens and closes the same way.
- Two boxes before the dates in the header, Events and then Tasks, leave either kind out as a whole (decided 18 December 2026). Events here means everything that is not a task: Bydyk's events, linked calendars' events and CFP deadline markers. With Tasks off, a space's "No date" list is left out too. The choice holds across the week and month views and the spaces' own calendars while Bydyk is open; it is not stored, so both are on again after a restart.
- With Events on and Tasks off, the week is drawn on a time grid (decided 18 December 2026): an hour scale down the left, and each event with set times within one day placed at its start and as tall as it is long (never shorter than half an hour, so it can be read). Events that overlap sit side by side and share the width. What lasts all day is in a row above the grid: events without times, events of several days and CFP deadline markers. The scale covers 08:00 to 18:00 and stretches to whole hours around anything earlier or later that week; a line marks the time now on today. The whole scale fits the window (decided 19 December 2026): the hours share the height left under the all-day row, so the day is seen without scrolling unless the window is too short to read it. The month view, and a window too narrow to put the days side by side, keep the lists.
- Space toggles in the sidebar filter it. Switching a space off removes that space's tasks, events and feeds; switching it on adds them back.
- Only tasks with a due date appear here. A task without one is found in its space.
- A task has a deadline (its due date) and a day work on it starts: its own start date, or a set number of days before the deadline when it has none (7 by default, changed in Settings; kept per device). A task always shows on its deadline day. From the day work starts until it is done, it also shows on today, after the day's own items, worded with the days left ("Due: 3 days") and colored by how near that is: red with one day left, orange with three or fewer, yellow with five or fewer, gray beyond; nearest deadline first. In the week view the time or deadline sits above the title. Within a day, what is still ahead comes first and what is settled sits below it in the same order: tasks that are done and one-day events that are over, both shown crossed out (decided 18 December 2026). An overdue task is not settled and keeps its place; an event of several days stays in its row at the top so its days line up. A completed task sits on the day it was done, struck through, and stays there; it is no longer on its deadline day or on the day set to work on it, when those are other days (decided 18 December 2026). Above its title it says when it was due.
- A task can also have a time to work on it: a day with an optional time and zone, separate from the deadline and from the start date (decided 18 December 2026). The task shows on that day too, in time order when it has a time, with its deadline noted on the card; when that is also the deadline day it shows once, at the time to work. Dragging it from there moves the day to work, not the deadline. An open task whose day to work has passed is carried on today. A task may have a time to work on it and no deadline.
- A task with a day to work on it can repeat: every day, on weekdays (Monday to Friday), or every week on the weekday of its first day; decided 18 December 2026. It then shows on each of its days from that day, at the time to work if it has one; its due date, if set, is its last day and is not a deadline worked towards (nothing is carried on today, and it has no start date). It is ticked off day by day, each day on its own: a done day is a row of its own (table `task_days`, one per task and day, synced; its id is the task's id and the day, so the same day ticked on two devices is one row). Ticking today leaves an earlier skipped day skipped; it is caught up on by ticking that day itself, and unticking a day touches no other. A day that has passed without it shows the task as missed, in the overdue color; nothing of it is carried forward. In a space's list the task is done when today is. Reminders are given for each day not yet done. A repeating task cannot be dragged to another day. Events still do not repeat.
- The task editor keeps the deadline, the time to work and the start date together in one group, "Dates".
- Within a day: first the events that cover several days, each on the same line on every one of its days in a week so that its days line up across the columns (a day leaves a line empty where an event above has ended or not begun; the earlier and the longer event take the upper lines); then one-day events with no start time, by title; then everything with a time in time order, an event before a task at the same time; then tasks without a time grouped by space (Home first, then spaces in their order), each group in manual order.
- An event that spans several days is shown on each day it covers, as one bar across the days, marked "day 2 of 3" in the week layout. Its start time shows on its first day and its end time on its last.
- An overdue task stays on the day it was due, marked red, and is carried on today like a task being worked on, worded "Overdue: 3 days", ahead of the others. There is no separate overdue section. Events are never overdue; one that has ended is dimmed and crossed out.
- Every day has an add button for a new task or event on that day, shown while the day is pointed at or reached by keyboard; clicking an item opens it.
- A right click on a task or an event opens Bydyk's own menu in place of the webview's. On a task: mark as done or not done, edit, delete. On an event: edit, delete. On a feed event: details, manage its calendar. Nothing else has a right-click menu, except text fields, which keep the system's menu for cut, copy and paste.
- Dragging a task onto another day changes its date and keeps its time. Reordering is done in the space view. Dragging never changes a task's space.
- A day view and an hour grid are not in the first release.

### Space view

- Clicking a space in the menu shows that space's own calendar: the same week and month views with only its tasks, events and linked calendars, whether or not the space is switched on in the shared calendar. New tasks and events added there start in that space.
- Under the calendar, a "No date" list holds the space's open tasks that have no due date, in their manual order; they have no day to sit on. The list is absent when there are none.
- Renaming a space, changing its icon, reordering and deleting it, and managing its tags (adding, renaming, recoloring, ordering, deleting) and its calendars, are done in its settings dialog. Changes to tags and calendars are saved at once. Spaces can also be put in order by dragging them in the menu; Home stays first.

## Backups

Decided 18 December 2026.

- A backup is a copy of the database file, encrypted with the same key as the original. It holds everything, settings and linked-calendar addresses included, and is as unreadable as the database itself.
- One is made each day Bydyk runs, in the backups folder beside the data; the last seven are kept. Settings (its Backups tab) shows the day of the newest and has "Back up now…" to save one anywhere.
- Restoring replaces everything with the chosen backup, after a confirmation that names the file. What is there is first copied to the backups folder (the last three such copies are kept), so a restore can be undone by restoring that copy. A backup from an older version is upgraded as it is opened.
- A file is checked before anything is replaced: it must be a Bydyk database that this installation's key opens and that this version can read. Otherwise it is refused and nothing changes.
- Reminders that came due between the backup and the restore are not announced afterwards.
- Not built yet: restoring a backup on a fresh installation with the recovery code (part of first-run onboarding).
- There is no plain-format export (dropped 18 December 2026): the encrypted backup is the only copy Bydyk makes.

## Activity (audit log)

Decided 25 December 2026, for 0.2.0.

- Bydyk records what the user does, one entry per action: creating, editing, completing, deleting and restoring tasks, events, spaces, tags and linked calendars; showing or hiding a space; changing settings; saving and restoring backups; setting up, unlocking (and the failed attempts before it) and showing, saving or confirming the recovery code. Bydyk erasing old items from the Trash is recorded too.
- Looking at things is not recorded, nor are moves within a list (manual order), fetching linked calendars, or daily backups.
- An edit lists each field it changed with its value before and after, references (space, event, tags) by name. Something added lists what it was given. A deletion says what went with it, such as the tasks of a deleted space. A linked calendar's address is a secret, so only its host is kept.
- An entry about something already done (an unlock, a saved backup, a restore) never fails it: if the log cannot be written, that is reported in the diagnostics log.
- The log is in the encrypted database, written in the same transaction as the change it describes. It is device-local and never synced. Restoring a backup keeps this device's log, and the restore is recorded in it.
- Entries are kept for a year. When an item's content is erased from the Trash, the title and values its entries hold are erased too; the entries themselves stay, saying an erased item was acted on.
- Settings has an Activity tab: the log newest first, by day, a page at a time. There is no search or export yet.

## Assistants (MCP)

Decided 25 December 2026, for 0.2.0.

- An assistant the user already has (Claude Desktop, Claude Code and other clients of the Model Context Protocol) can work with Bydyk's data. Bydyk itself calls no AI service and holds no AI key: the assistant asks, Bydyk answers.
- The running app is the server. It listens on a socket file in its data folder that only the user can open. A client launches Bydyk's own binary as `bydyk mcp`, which only passes bytes between the client and that socket. The app stays the only writer of the database and the key never leaves it; Bydyk has to be running and unlocked.
- What an assistant may do is chosen in Settings › Assistants and checked on every request: nothing (the default), read, or read and change. A refusal says where to change it, so the assistant can tell the user.
- Reading covers spaces and tags, tasks, the user's events, the calendar for a range of days (events from linked calendars included, read-only) and a search of titles, notes and locations.
- Changing covers adding, editing, completing and deleting tasks; adding, editing and deleting events; adding and renaming spaces and tags. Deletions go to the Trash as the user's own do. Spaces and tags cannot be deleted by an assistant.
- Never offered: settings, backups, the recovery code, linked calendars' addresses, and the audit log.
- What an assistant changes is recorded in the audit log under the name the assistant gave, and the window shows the change at once.
- Unix sockets only for now, which covers macOS and Linux.

## Reminders and background behaviour

Decided 16 December 2026.

- A task or an event has up to five reminders, each a time before it is due or starts (at the time, minutes, hours, days or weeks before; four weeks at most). They are stored on the item and sync with it, so rescheduling the item moves its reminders. A task with a time to work on it is reminded about that time ("Planned for today at 14:00") and not about its deadline. For an item with a time, the editor offers to set a group of reminders in one go: 10 minutes and 1 minute before by default, changed in Settings (kept per device). There is no reminder at a fixed date and time, and no snooze.
- An item with a date but no time is reminded about at one time of day set in Settings (09:00 by default, kept per device), on the day or as many days before as the reminder says.
- A linked calendar has one reminder setting for all of its events (off by default), set where the calendar is edited. Meetings the user declined are passed over; the reminders a calendar file carries itself are not used.
- A reminder is a system notification with the item's title and when it is ("Due today at 15:00"). Each is given once per device. Completed tasks are not reminded about, and saving an item never announces a reminder whose moment has already gone by.
- A reminder that came due while Bydyk was not running (more than five minutes late, up to a week back) is not announced; these are listed in the window when it next opens, until dismissed.
- Closing the window leaves Bydyk running in the tray (Windows, Linux) or menu bar (macOS) so reminders fire; the icon's menu opens the window or quits. A setting turns this off, and then closing quits.
- Bydyk can start when the user logs in (off by default); started that way it stays in the background. The system keeps this setting.

## Security and encryption

- The local database is always encrypted. There is no unencrypted mode.
- A random root key is generated at first launch and stored in the operating system's keychain. The user is never asked for a password in normal use.
- The database key and, later, the sync key are both derived from the root key.
- At first launch Bydyk shows a recovery code: the root key written as grouped letters and digits. The code restores access if the keychain entry is lost, and is entered once on each additional device when sync is set up.
- Without the keychain entry and without the recovery code, the data cannot be recovered. The app must make this clear at first launch.
- Linux systems without a keyring service need a passphrase fallback.
- When sync arrives, content is encrypted on the device before upload, so the copy on Cloudflare is unreadable without the user's key. This is in addition to D1's own at-rest encryption.

## Sync (after first release)

- Each user deploys the sync backend to their own Cloudflare account. There are no Bydyk accounts, no billing and no central service.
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
2. **The feed library (later).** Feeds are read with `calcard`, whose repository is archived and which depends on the unmaintained `chrono`; accepted for now with an exception in `deny.toml`. Revisit when a maintained alternative has matured.
3. **Dragging events (later).** Whether an event can be dragged to another day in the calendar or the list, as a task can.
4. **The rejected status (later).** "CFP rejected" was kept from the earlier list of statuses; whether a rejected proposal should instead go back to "attending".
5. **Reminder details (later).** Snooze, a default reminder for new items, and opening the item from its notification. Several reminders per item and reminders for external events were settled on 16 December 2026.
6. **Locale (release).** Translations, and whether the time format should start from the system's setting. It is 24-hour until changed in Settings.
7. **Quick capture (reminders).** Global hotkey, natural-language dates.
8. **Data safety (release).** Backup. A plain export was dropped on 18 December 2026; import from other apps is not planned.
9. **Release engineering (release).** Signing certificates, Linux package formats, auto-update channel.
10. **Status and task linkage (later).** Whether and how a conference's status should relate to its linked tasks. Deliberately deferred.
11. **Emptying the Trash by hand (later).** Whether to offer "delete now" in addition to the 30-day erasure.
