-- The days a repeating task was done on, one row per task and day, so each
-- day is ticked off on its own and a skipped day stays skipped.
--
-- The id is "<task id>:<YYYY-MM-DD>": the same on every device, so the same
-- day ticked on two of them merges into one row. Unticking sets done to 0;
-- rows are never removed. They hold nothing the user wrote and simply stop
-- being read when their task is deleted.
CREATE TABLE task_days (
    id      TEXT PRIMARY KEY NOT NULL,
    task_id TEXT,
    day     TEXT,                       -- YYYY-MM-DD
    done    INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX task_days_by_task ON task_days (task_id);

-- This replaces the single "done through" date of the migration before,
-- which could not tell a skipped day from a done one.
DELETE FROM changes WHERE table_name = 'tasks' AND column_name = 'done_through';
ALTER TABLE tasks DROP COLUMN done_through;
