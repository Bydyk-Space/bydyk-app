-- When the user means to work on a task: a date, optionally with a time and
-- the zone that time is pinned to, like the due date. It is separate from
-- the due date and from the start date. NULL when none is planned.
ALTER TABLE tasks ADD COLUMN work_date TEXT;
ALTER TABLE tasks ADD COLUMN work_time TEXT;
ALTER TABLE tasks ADD COLUMN work_zone TEXT;

-- Whether a logged reminder of a task counted down to that time (1) and not
-- to the due date (0), so it can be worded accordingly. Device-local.
ALTER TABLE reminder_log ADD COLUMN planned INTEGER NOT NULL DEFAULT 0;
