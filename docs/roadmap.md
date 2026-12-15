# Daybook roadmap

Companion to [requirements.md](requirements.md). Steps are ordered by dependency; each ends with something that can be used and checked. No dates are attached yet.

| Step | Name                     | Result                                                                                                  |
| ---- | ------------------------ | ------------------------------------------------------------------------------------------------------- |
| 1    | Foundations              | An empty but real app: encrypted database, recovery code, typed core-to-UI bridge, CI on three systems. |
| 2    | Scopes and tasks         | A usable task manager with the unified list.                                                            |
| 3    | Events and calendar      | Own events, a month calendar, linked tasks, the conference workflow.                                    |
| 4    | ICS overlay              | External calendars shown read-only in the list and calendar.                                            |
| 5    | Reminders and background | Tray or menu bar presence, notifications, start at login.                                               |
| 6    | Public release           | Signed installers, auto-update, onboarding, backup and export.                                          |
| 7    | Sync                     | Self-hosted Cloudflare backend, device pairing, encrypted content.                                      |
| 8    | Mobile                   | iOS and Android apps on the same core.                                                                  |

Backlog after the first release, unordered: recurring tasks, subtasks, tags, priority, more calendar sources, quick capture.

## Step 1: Foundations

**Status, 14 December 2026:** built, and verified on macOS. Windows and Linux are covered by the CI workflow, which has not run yet because the repository has no remote.

**Done when:** on macOS, Windows and Linux, a fresh install creates an encrypted database, shows a recovery code, reopens without any prompt, and displays the seeded Inbox scope fetched through a typed command. Removing the keychain entry and entering the recovery code restores access. CI is green on all three systems.

### Technical decisions

Confirmed 14 December 2026.

| Choice               | Decision                                                                             | Reason                                                                                                                    |
| -------------------- | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------- |
| Licence              | MIT                                                                                  |                                                                                                                           |
| SQLite library       | `rusqlite` with bundled SQLCipher                                                    | SQLCipher support is a build feature, and a single-user local database gains little from an async pool.                   |
| Frontend setup       | SvelteKit in static single-page mode                                                 | It is the setup Tauri documents and gives routing for free.                                                               |
| Package manager      | pnpm                                                                                 |                                                                                                                           |
| Type bridge          | TypeScript bindings generated from Rust command signatures                           | The two sides cannot drift.                                                                                               |
| ID format            | UUIDv7                                                                               | Unique across devices and sorts by creation time.                                                                         |
| Change tracking      | Per-field "latest edit wins" with a change log                                       | Two devices editing different fields of one task both keep their change, and it works with encrypted field values.        |
| Key layout           | One root key; the database key and the sync key are derived from it                  | A single recovery code covers both the local file and synced content.                                                     |
| Recovery code format | Grouped letters and digits                                                           | Shorter to type than a word list, and nothing to ship or translate.                                                       |
| UI components        | shadcn-svelte (Bits UI and Tailwind 4), in its default look                          | Chosen 15 December 2026 over hand-written components and plain CSS: maintained date picker, menus, dialogs and toasts.    |
| Manual order         | Numbered positions: 0, 1, 2 and so on within a scope                                 | Chosen for simplicity. A move renumbers the rows in between, and two devices reordering at once can overwrite each other. |
| Dates and zones      | The `jiff` library; due dates stored as entered (date, optional time, optional zone) | Conversion to the user's zone happens when reading, so a moved laptop shows the right local time.                         |

### Tasks

1. **Repository.** Initialise git, add licence, README, ignore rules, formatter and linter configuration for Rust and TypeScript.
2. **Workspace layout.** A Cargo workspace with a core crate that has no Tauri dependency and a thin Tauri shell crate; the Svelte app alongside.
3. **App scaffold.** Tauri 2 + Svelte + TypeScript; a window opens on all three systems.
4. **Encrypted storage.** The core opens or creates the database in the app data directory with SQLCipher. It refuses to open without a key and never falls back to an unencrypted file.
5. **Key management.** Generate the root key at first launch and store it in the OS keychain. Passphrase fallback for Linux without a keyring service.
6. **Recovery code.** Show the code at first launch and require acknowledgement. A restore screen accepts the code and puts the key back in the keychain.
7. **Migrations.** Versioned, forward-only, applied at startup, with a copy of the database taken before each upgrade.
8. **Sync-ready conventions.** ID generation, timestamps, soft delete, device ID and the change log, written as core helpers that every later table uses. Tested here so step 2 inherits them.
9. **Command bridge.** Typed commands and a shared error type. One end-to-end example: list scopes, returning the seeded Inbox.
10. **App shell.** Responsive skeleton (scope sidebar, main list area), light and dark theme, settings storage.
11. **Tests and CI.** Core tests against temporary encrypted databases. CI on macOS, Windows and Linux: format, lint, tests, type check, build.
12. **Logging.** Local log file with rotation. No telemetry.

## Step 2: Scopes and tasks

**Status, 14 December 2026:** built. The engine is covered by tests; the screens have only been checked by type checker and linter, not by automated UI tests.

**Done when:** you can run your day's tasks out of Daybook.

- Scopes: create, rename, reorder, delete; the built-in Inbox. Each can be switched on or off in the upcoming list.
- Tasks: create, edit, complete, delete, with due date, time and zone, start date, plain-text notes.
- Manual ordering within a scope, stored as numbered positions.
- Unified list: overdue, today and the next seven days; scope toggles; drag to reschedule.
- Scope view, with completed tasks on request.
- Undo prompt after completing or deleting; Trash with 30-day erasure.

Left out of this step: archiving a scope (switching it off in the list covers hiding it) and keyboard shortcuts beyond normal tab and enter.

## Step 3: Events and calendar

**Status, 15 December 2026:** built. The engine is covered by tests; the screens have only been checked by type checker and linter, not by automated UI tests.

**Done when:** a conference can be tracked from CFP to result.

- Events: create, edit, delete; a type (meeting, appointment, conference, other); all-day and timed; time zones; location and notes.
- Calendar as the home view: a week of day columns by default, a month grid on a switch; previous, next, Today and jump to a date; drag to reschedule a task. It replaced the Upcoming list of step 2 on 15 December 2026.
- Events and tasks-by-due-date together on each day; multi-day events on each day they cover.
- Task-to-event links (many tasks per event), set from the event or from the task.
- Deleting an event soft-deletes its linked tasks after a confirmation with the task count; undo restores the event and those tasks together. Deleted events sit in the Trash like tasks.
- Conferences carry a manually set status: attending, CFP submitted, speaking, CFP rejected.
- Week start setting (Monday, Sunday or Saturday).

Decided 15 December 2026: events do not repeat. Left out of this step: a day view, an hour grid, and dragging events.

## Step 4: ICS overlay

**Done when:** your existing calendars appear read-only next to your own events.

- Add, edit and remove subscriptions, each assigned to a scope.
- Fetch on an interval, parse, cache for offline use; report feeds that fail.
- Decide how repeating events in feeds are shown (Daybook has no repeat engine of its own); handle feed time zones.
- External events in the calendar, visibly distinct and not editable.

## Step 5: Reminders and background

**Done when:** a reminder fires with the window closed.

- Tray or menu bar presence; close-to-tray; start at login.
- Reminders on tasks and events; notification scheduling in the core.
- Missed reminders shown at launch.

## Step 6: Public release

**Done when:** a stranger can install, use and update Daybook safely.

- Signed and notarised installers; Linux packages.
- Auto-update.
- First-run onboarding, including the recovery code.
- Backup, restore and plain-format export.
- Accessibility pass; user documentation.

## Step 7: Sync

**Done when:** two of your devices stay in step through your own Cloudflare account.

- Deployable Worker and D1 schema with a setup guide.
- Device pairing with the deployment secret and the recovery code.
- Upload and download of changes; merge rules; deletions.
- Content encrypted on the device before upload.
- Offline queueing and retry; a visible sync status.

## Step 8: Mobile

**Done when:** the calendar, task entry and reminders work on a phone.

- iOS and Android builds on the same Rust core.
- Touch layouts for the list, calendar and editors.
- Platform keychain, notifications and background limits.
