-- Reminders: notifications some time before a task is due or an event starts.

-- On a task or an event: how many minutes before, as a JSON array of whole
-- numbers, for example [10, 1440]. Synced with the item, and tied to its
-- time, so rescheduling the item moves its reminders with it.
ALTER TABLE tasks ADD COLUMN reminders TEXT NOT NULL DEFAULT '[]';
ALTER TABLE events ADD COLUMN reminders TEXT NOT NULL DEFAULT '[]';

-- On a calendar feed: one reminder for every event in it, this many minutes
-- before each starts. NULL for none.
ALTER TABLE feeds ADD COLUMN reminder_minutes INTEGER;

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
    missed    INTEGER NOT NULL DEFAULT 0  -- came due while Daybook was not running; not yet seen
) STRICT, WITHOUT ROWID;
