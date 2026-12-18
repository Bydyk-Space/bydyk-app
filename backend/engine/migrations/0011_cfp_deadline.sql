-- A conference's CFP deadline: when its call for proposals closes. A date,
-- optionally with a time and the zone that time is pinned to, like a task's
-- due date. NULL when there is none.
ALTER TABLE events ADD COLUMN cfp_date TEXT;
ALTER TABLE events ADD COLUMN cfp_time TEXT;
ALTER TABLE events ADD COLUMN cfp_zone TEXT;

-- A task that belongs to a conference can be due at that deadline instead of
-- on a date of its own (1). Its due date is then kept equal to the deadline:
-- it is rewritten whenever the deadline changes.
ALTER TABLE tasks ADD COLUMN due_at_cfp INTEGER NOT NULL DEFAULT 0;
