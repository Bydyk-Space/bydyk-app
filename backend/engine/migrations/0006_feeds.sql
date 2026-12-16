-- Calendar feeds: other people's and other apps' calendars, subscribed to by
-- address and shown read-only.

-- The subscriptions. A synced table, so it follows the conventions in 0001.
-- The address is a secret: whoever has it can read the calendar. It lives
-- only in this encrypted database.
CREATE TABLE feeds (
    id          TEXT PRIMARY KEY NOT NULL,
    scope_id    TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    name        TEXT NOT NULL DEFAULT '',  -- empty until the user or the calendar names it
    url         TEXT NOT NULL DEFAULT '',
    created_at  INTEGER,
    deleted_at  INTEGER,
    deletion_id TEXT,
    purged_at   INTEGER
) STRICT;

-- What happened the last time each feed was fetched. Per device, never
-- synced: every device fetches for itself.
CREATE TABLE feed_state (
    feed_id      TEXT PRIMARY KEY NOT NULL,
    attempted_at INTEGER,  -- Unix milliseconds of the last try, whether it worked or not
    fetched_at   INTEGER,  -- Unix milliseconds of the last try that worked
    error        TEXT      -- why the last try failed; NULL when it worked
) STRICT, WITHOUT ROWID;

-- The events of each feed as last fetched, one row per date: a repeating
-- event is unfolded into its occurrences when the feed is read. Per device,
-- never synced, and replaced as a whole on every fetch. The columns have the
-- same meaning as on `events`.
CREATE TABLE feed_events (
    id         INTEGER PRIMARY KEY,
    feed_id    TEXT NOT NULL,
    uid        TEXT NOT NULL DEFAULT '',  -- the feed's own id for the event
    title      TEXT NOT NULL DEFAULT '',
    location   TEXT NOT NULL DEFAULT '',
    notes      TEXT NOT NULL DEFAULT '',
    start_date TEXT NOT NULL,
    end_date   TEXT NOT NULL,
    start_time TEXT,
    end_time   TEXT,
    zone       TEXT
) STRICT;

CREATE INDEX feed_events_by_feed_and_start ON feed_events (feed_id, start_date);
