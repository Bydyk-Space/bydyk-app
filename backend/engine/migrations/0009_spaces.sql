-- Scopes are now called spaces. The table, the columns that point at it and
-- everything that names them move to the new word; the rows are untouched.
ALTER TABLE scopes RENAME TO spaces;
ALTER TABLE tasks RENAME COLUMN scope_id TO space_id;
ALTER TABLE events RENAME COLUMN scope_id TO space_id;
ALTER TABLE feeds RENAME COLUMN scope_id TO space_id;

DROP INDEX tasks_by_scope;
CREATE INDEX tasks_by_space ON tasks (space_id, position);

-- The change log names tables and columns, so it moves too.
UPDATE changes SET table_name = 'spaces' WHERE table_name = 'scopes';
UPDATE changes SET column_name = 'space_id' WHERE column_name = 'scope_id';

-- The spaces switched off in the calendar.
UPDATE local_settings SET key = 'hidden_spaces' WHERE key = 'hidden_scopes';
