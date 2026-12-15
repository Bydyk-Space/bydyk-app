-- Events. A synced table, so it follows the conventions in 0001: every column
-- but `id` has a default or is nullable, and there is no foreign key to scopes.
--
-- An event covers whole days (no times) or runs from a start time to an end
-- time. Events do not repeat.
CREATE TABLE events (
    id          TEXT PRIMARY KEY NOT NULL,
    scope_id    TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    title       TEXT NOT NULL DEFAULT '',
    notes       TEXT NOT NULL DEFAULT '',  -- plain text
    location    TEXT NOT NULL DEFAULT '',
    start_date  TEXT,                      -- YYYY-MM-DD
    end_date    TEXT,                      -- YYYY-MM-DD; the last day, equal to start_date for one day
    start_time  TEXT,                      -- HH:MM; NULL together with end_time = all day
    end_time    TEXT,                      -- HH:MM
    zone        TEXT,                      -- IANA zone the times are pinned to; NULL = wherever the user is
    conference  INTEGER NOT NULL DEFAULT 0, -- 1 = a conference, which has a submission status
    submission  TEXT NOT NULL DEFAULT 'to_submit', -- to_submit, submitted, accepted, rejected; set by hand
    created_at  INTEGER,
    deleted_at  INTEGER,
    deletion_id TEXT,                      -- shared with the tasks deleted in the same action
    purged_at   INTEGER
) STRICT;

CREATE INDEX events_by_start ON events (start_date) WHERE deleted_at IS NULL;

-- A task can belong to one event. No foreign key, for the same reason as scope_id.
ALTER TABLE tasks ADD COLUMN event_id TEXT;

CREATE INDEX tasks_by_event ON tasks (event_id) WHERE event_id IS NOT NULL;
