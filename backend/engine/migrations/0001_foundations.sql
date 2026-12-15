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

-- Conventions for every synced table:
--   * `id` is a UUIDv7 in text form.
--   * every other column is nullable or has a default, because a row is
--     created by its first field change and filled in one field at a time.
--   * `deleted_at` (Unix milliseconds) marks a soft delete; NULL means live.
--   * the table and its columns are registered in `changes.rs`.
CREATE TABLE scopes (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL DEFAULT '',
    created_at INTEGER,
    deleted_at INTEGER
) STRICT;

-- The Inbox has the same well-known id on every device, so it is one row after sync.
INSERT INTO scopes (id, name, created_at)
VALUES ('00000000-0000-7000-8000-000000000001', 'Inbox', 0);
