-- The schema of the first release. The migrations made while Bydyk was being
-- developed were folded into this one on 24 December 2026; it creates what
-- they built, in the same column order.
--
-- Conventions for every synced table:
--   * `id` is a UUIDv7 in text form, unless a comment says otherwise.
--   * every other column is nullable or has a default, because a row is
--     created by its first field change and filled in one field at a time.
--   * there are no foreign keys: under sync a row's fields can arrive before
--     the row it points at does.
--   * `deleted_at` (Unix milliseconds) marks a soft delete; NULL means live.
--     Rows deleted in one action share a `deletion_id`, so undoing that
--     action restores exactly those rows; `purged_at` is set when the content
--     of a long-deleted row has been erased.
--   * the table and its columns are registered in `changes.rs`.
--
-- Dates are YYYY-MM-DD, times HH:MM, and a zone is the IANA zone a time is
-- pinned to; a NULL zone means wherever the user is.

-- Device-local key/value settings. Never synced.
CREATE TABLE local_settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;

-- The change log: one row per field edit. This is what sync will exchange.
-- A cell's current value is the one carried by the change with the highest
-- `hlc` for that (table_name, row_id, column_name).
CREATE TABLE changes (
    hlc         TEXT PRIMARY KEY NOT NULL, -- hybrid logical clock stamp; unique across devices, sorts by time
    table_name  TEXT NOT NULL,
    row_id      TEXT NOT NULL,
    column_name TEXT NOT NULL,
    value       TEXT NOT NULL              -- JSON-encoded scalar; 'null' for SQL NULL
) STRICT, WITHOUT ROWID;

CREATE INDEX changes_by_cell ON changes (table_name, row_id, column_name, hlc);

-- Spaces. Synced.
CREATE TABLE spaces (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL DEFAULT '',
    created_at  INTEGER,
    deleted_at  INTEGER,
    position    INTEGER NOT NULL DEFAULT 0, -- manual order: 0, 1, 2, ...
    deletion_id TEXT,
    purged_at   INTEGER,
    -- One of the names in `spaces::Icon`; empty until one is chosen, and a
    -- space without one shows the inbox for the Inbox and a folder for the
    -- others.
    icon        TEXT NOT NULL DEFAULT ''
) STRICT;

-- Tasks. Synced.
CREATE TABLE tasks (
    id           TEXT PRIMARY KEY NOT NULL,
    space_id     TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    title        TEXT NOT NULL DEFAULT '',
    notes        TEXT NOT NULL DEFAULT '',  -- plain text
    due_date     TEXT,
    due_time     TEXT,                      -- only with due_date
    due_zone     TEXT,
    start_date   TEXT,                      -- the day work on it starts; not shown before then
    completed_at INTEGER,                   -- Unix milliseconds; NULL = open
    position     INTEGER NOT NULL DEFAULT 0, -- manual order within the space: 0, 1, 2, ...
    created_at   INTEGER,
    deleted_at   INTEGER,
    deletion_id  TEXT,
    purged_at    INTEGER,
    event_id     TEXT,                      -- the one event the task belongs to, if any
    -- Reminders as minutes before, a JSON array of whole numbers such as
    -- [10, 1440]. Tied to the task's time, so rescheduling moves them.
    reminders    TEXT NOT NULL DEFAULT '[]',
    -- 1: the task belongs to a conference and is due at its CFP deadline;
    -- its due date is then rewritten whenever the deadline changes.
    due_at_cfp   INTEGER NOT NULL DEFAULT 0,
    -- When the user means to work on the task, apart from the due date and
    -- the start date. NULL when none is planned.
    work_date    TEXT,
    work_time    TEXT,
    work_zone    TEXT,
    -- 'daily', 'weekdays' or 'weekly' (on the weekday of work_date): worked
    -- on anew each such day from work_date on, the due date being the last.
    -- NULL for a task that does not repeat. The days done are in task_days.
    repeat       TEXT
) STRICT;

CREATE INDEX tasks_open_by_due ON tasks (due_date)
    WHERE deleted_at IS NULL AND completed_at IS NULL;
CREATE INDEX tasks_by_event ON tasks (event_id) WHERE event_id IS NOT NULL;
CREATE INDEX tasks_by_space ON tasks (space_id, position);

-- Events: whole days (no times) or from a start time to an end time. Events
-- do not repeat. Synced.
CREATE TABLE events (
    id                TEXT PRIMARY KEY NOT NULL,
    space_id          TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    title             TEXT NOT NULL DEFAULT '',
    notes             TEXT NOT NULL DEFAULT '',  -- plain text
    location          TEXT NOT NULL DEFAULT '',
    start_date        TEXT,
    end_date          TEXT,                      -- the last day, equal to start_date for one day
    start_time        TEXT,                      -- NULL together with end_time = all day
    end_time          TEXT,
    zone              TEXT,
    created_at        INTEGER,
    deleted_at        INTEGER,
    deletion_id       TEXT,                      -- shared with the tasks deleted in the same action
    purged_at         INTEGER,
    -- Only for a conference: 'attending', 'submitted' (a proposal is in),
    -- 'speaking' (it was accepted) or 'rejected'. Set by hand.
    conference_status TEXT NOT NULL DEFAULT 'attending',
    event_type        TEXT NOT NULL DEFAULT 'other', -- meeting, appointment, conference or other
    reminders         TEXT NOT NULL DEFAULT '[]',    -- as on tasks
    -- A conference's CFP deadline, when its call for proposals closes; NULL
    -- when there is none.
    cfp_date          TEXT,
    cfp_time          TEXT,
    cfp_zone          TEXT
) STRICT;

CREATE INDEX events_by_start ON events (start_date) WHERE deleted_at IS NULL;

-- Calendar feeds: other people's and other apps' calendars, subscribed to by
-- address and shown read-only. Synced. The address is a secret: whoever has
-- it can read the calendar. It lives only in this encrypted database.
CREATE TABLE feeds (
    id               TEXT PRIMARY KEY NOT NULL,
    space_id         TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    name             TEXT NOT NULL DEFAULT '',  -- empty until the user or the calendar names it
    url              TEXT NOT NULL DEFAULT '',
    created_at       INTEGER,
    deleted_at       INTEGER,
    deletion_id      TEXT,
    purged_at        INTEGER,
    -- A feed lists everyone invited to an event without saying which of
    -- them is the user. This is the address to look for; empty when not given.
    email            TEXT NOT NULL DEFAULT '',
    -- One reminder for every event in the feed, this many minutes before
    -- each starts. NULL for none.
    reminder_minutes INTEGER
) STRICT;

-- What happened the last time each feed was fetched. Per device, never
-- synced: every device fetches for itself.
CREATE TABLE feed_state (
    feed_id      TEXT PRIMARY KEY NOT NULL,
    attempted_at INTEGER,  -- Unix milliseconds of the last try, whether it worked or not
    fetched_at   INTEGER,  -- Unix milliseconds of the last try that worked
    error        TEXT      -- why the last try failed; NULL when it worked
) STRICT, WITHOUT ROWID;

-- The events of each feed as last fetched, one row per date: a repeating
-- event is unfolded into its occurrences when the feed is read. Per device,
-- never synced, and replaced as a whole on every fetch. The columns mean
-- what they do on `events`.
CREATE TABLE feed_events (
    id         INTEGER PRIMARY KEY,
    feed_id    TEXT NOT NULL,
    uid        TEXT NOT NULL DEFAULT '',  -- the feed's own id for the event
    title      TEXT NOT NULL DEFAULT '',
    location   TEXT NOT NULL DEFAULT '',
    notes      TEXT NOT NULL DEFAULT '',
    start_date TEXT NOT NULL,
    end_date   TEXT NOT NULL,
    start_time TEXT,
    end_time   TEXT,
    zone       TEXT,
    -- The user's answer for the feed's email: 'accepted', 'declined',
    -- 'tentative' or 'pending' (not answered yet). NULL when the feed has no
    -- email set or the user is not among the event's attendees.
    response   TEXT
) STRICT;

CREATE INDEX feed_events_by_feed_and_start ON feed_events (feed_id, start_date);

-- The reminders this device has dealt with, so each is given once. Per
-- device, never synced: every device reminds for itself. The key names the
-- item, the reminder and the moment it was for, so an item moved to another
-- time is reminded about again.
CREATE TABLE reminder_log (
    key       TEXT PRIMARY KEY NOT NULL,
    kind      TEXT NOT NULL,              -- task, event or external
    item_id   TEXT NOT NULL,
    space_id  TEXT NOT NULL DEFAULT '',
    title     TEXT NOT NULL DEFAULT '',   -- as it was when the reminder came due
    starts_at INTEGER NOT NULL,           -- Unix milliseconds the item is due or starts
    all_day   INTEGER NOT NULL DEFAULT 0, -- the item has a date but no time
    due_at    INTEGER NOT NULL,           -- Unix milliseconds the reminder was for
    missed    INTEGER NOT NULL DEFAULT 0, -- came due while Bydyk was not running; not yet seen
    planned   INTEGER NOT NULL DEFAULT 0  -- counted down to the task's work time, not its due date
) STRICT, WITHOUT ROWID;

-- The days a repeating task was done on, one row per task and day, so each
-- day is ticked off on its own and a skipped day stays skipped. Synced.
--
-- The id is "<task id>:<YYYY-MM-DD>": the same on every device, so the same
-- day ticked on two of them merges into one row. Unticking sets done to 0;
-- rows are never removed. They hold nothing the user wrote and simply stop
-- being read when their task is deleted.
CREATE TABLE task_days (
    id      TEXT PRIMARY KEY NOT NULL,
    task_id TEXT,
    day     TEXT,
    done    INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX task_days_by_task ON task_days (task_id);

-- Tags: the labels of a space, each with a color. A space has one or more,
-- and every task, event and calendar feed in it carries at least one.
-- Synced.
CREATE TABLE tags (
    id         TEXT PRIMARY KEY NOT NULL,
    space_id   TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    name       TEXT NOT NULL DEFAULT '',
    color      TEXT NOT NULL DEFAULT '',   -- one of the names in `tags::Color`
    position   INTEGER NOT NULL DEFAULT 0, -- manual order within the space: 0, 1, 2, ...
    created_at INTEGER,
    deleted_at INTEGER
) STRICT;

CREATE INDEX tags_by_space ON tags (space_id, position);

-- Which item carries which tag, one row per pair. Synced. The id is
-- "<item id>:<tag id>": the same on every device, so the same pair made on
-- two of them merges into one row. Taking a tag off sets tagged to 0; rows
-- are never removed. An item is a task, an event or a feed; their ids never
-- collide, so the row does not say which.
CREATE TABLE item_tags (
    id      TEXT PRIMARY KEY NOT NULL,
    item_id TEXT,
    tag_id  TEXT,
    tagged  INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX item_tags_by_item ON item_tags (item_id);
CREATE INDEX item_tags_by_tag ON item_tags (tag_id);

-- The Inbox and its first tag have the same well-known id on every device,
-- so each is one row after sync.
INSERT INTO spaces (id, name, created_at)
VALUES ('00000000-0000-7000-8000-000000000001', 'Inbox', 0);
INSERT INTO tags (id, space_id, name, color, position, created_at)
VALUES ('00000000-0000-7000-8000-000000000001', '00000000-0000-7000-8000-000000000001',
        'Inbox', 'slate', 0, 0);
