-- The audit log (25 December 2026): one row per action the user took, such
-- as editing a task, restoring a backup or unlocking with the recovery code.
-- Looking at things is not recorded. Device-local and never synced, so it is
-- not in the change log; a restored backup takes over this table from the
-- database it replaces. Rows older than a year are deleted, and when an
-- item's content is erased from the Trash, so is what its rows say about it.
CREATE TABLE audit_log (
    id         INTEGER PRIMARY KEY,       -- in the order the actions happened
    at         INTEGER NOT NULL,          -- Unix milliseconds
    action     TEXT NOT NULL,             -- one of the names in `audit::Action`
    item_table TEXT,                      -- the table of the item acted on; NULL for none
    item_id    TEXT,
    title      TEXT NOT NULL DEFAULT '',  -- the item's title or name at the time
    -- JSON: {"changes": [{"field", "before", "after"}], "facts": [{"name", "value"}]}
    details    TEXT NOT NULL DEFAULT '{}'
) STRICT;

CREATE INDEX audit_log_by_item ON audit_log (item_table, item_id);
CREATE INDEX audit_log_by_time ON audit_log (at);
