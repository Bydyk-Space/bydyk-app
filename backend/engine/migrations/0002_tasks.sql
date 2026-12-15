-- Scopes gain a manual order and what the Trash needs.
ALTER TABLE scopes ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
ALTER TABLE scopes ADD COLUMN deletion_id TEXT;
ALTER TABLE scopes ADD COLUMN purged_at INTEGER;

-- Tasks. A synced table, so it follows the conventions in 0001: every column
-- but `id` has a default or is nullable. There is deliberately no foreign key
-- to scopes: under sync a task's fields can arrive before its scope does.
CREATE TABLE tasks (
    id           TEXT PRIMARY KEY NOT NULL,
    scope_id     TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    title        TEXT NOT NULL DEFAULT '',
    notes        TEXT NOT NULL DEFAULT '',  -- plain text
    due_date     TEXT,                      -- YYYY-MM-DD
    due_time     TEXT,                      -- HH:MM; only with due_date
    due_zone     TEXT,                      -- IANA zone the time is pinned to; NULL = wherever the user is
    start_date   TEXT,                      -- YYYY-MM-DD; hidden from the upcoming list before this day
    completed_at INTEGER,                   -- Unix milliseconds; NULL = open
    position     INTEGER NOT NULL DEFAULT 0, -- manual order within the scope: 0, 1, 2, ...
    created_at   INTEGER,
    deleted_at   INTEGER,
    -- Rows deleted in one action (a scope and its tasks) share an id, so
    -- undoing that action restores exactly those rows.
    deletion_id  TEXT,
    -- Set when the content of a long-deleted row has been erased.
    purged_at    INTEGER
) STRICT;

CREATE INDEX tasks_by_scope ON tasks (scope_id, position);
CREATE INDEX tasks_open_by_due ON tasks (due_date)
    WHERE deleted_at IS NULL AND completed_at IS NULL;
