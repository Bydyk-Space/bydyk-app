-- A task that repeats: worked on anew on each day from the day set to work
-- on it, at that time. 'daily' for every day, 'weekdays' for Monday to
-- Friday; NULL for a task that does not repeat. Its due date, if it has
-- one, is the last day.
ALTER TABLE tasks ADD COLUMN repeat TEXT;

-- The last day (YYYY-MM-DD) a repeating task was done on. Its days up to
-- and including this one count as done; NULL when none is.
ALTER TABLE tasks ADD COLUMN done_through TEXT;
