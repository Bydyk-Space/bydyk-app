-- Tags: the labels of a space, each with a color. A space has one or more,
-- and every task, event and calendar feed in it carries at least one. The
-- color a space used to have now belongs to its tags.
--
-- Both tables are synced, so they follow the conventions in 0001.
CREATE TABLE tags (
    id         TEXT PRIMARY KEY NOT NULL,
    space_id   TEXT NOT NULL DEFAULT '00000000-0000-7000-8000-000000000001', -- the Inbox
    name       TEXT NOT NULL DEFAULT '',
    color      TEXT NOT NULL DEFAULT '',   -- one of the names in `tags::Color`
    position   INTEGER NOT NULL DEFAULT 0, -- manual order within the space: 0, 1, 2, ...
    created_at INTEGER,
    deleted_at INTEGER
) STRICT;
CREATE INDEX tags_by_space ON tags (space_id, position);

-- Which item carries which tag, one row per pair. The id is
-- "<item id>:<tag id>": the same on every device, so the same pair made on
-- two of them merges into one row. Taking a tag off sets tagged to 0; rows
-- are never removed. An item is a task, an event or a feed; their ids never
-- collide, so the row does not say which.
CREATE TABLE item_tags (
    id      TEXT PRIMARY KEY NOT NULL,
    item_id TEXT,
    tag_id  TEXT,
    tagged  INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX item_tags_by_item ON item_tags (item_id);
CREATE INDEX item_tags_by_tag ON item_tags (tag_id);

-- Every space starts with one tag named after it, in the color the space
-- was shown in, so nothing changes color. The tag takes the space's id as
-- its own: the Inbox's tag is then the same row on every device, like the
-- Inbox. A space that never chose a color was shown in the first one no
-- other space had, the Inbox first and then oldest first; it keeps that one.
WITH palette (n, color) AS (
         VALUES (0, 'slate'), (1, 'steel'), (2, 'sage'), (3, 'clay'),
                (4, 'plum'), (5, 'ochre'), (6, 'teal'), (7, 'rose'),
                (8, 'olive'), (9, 'indigo'), (10, 'terracotta'), (11, 'mocha')),
     free (color, turn) AS (
         SELECT color, row_number() OVER (ORDER BY n)
           FROM palette
          WHERE color NOT IN (SELECT color FROM spaces WHERE deleted_at IS NULL)),
     unset (id, turn) AS (
         SELECT id, row_number() OVER (
                    ORDER BY id != '00000000-0000-7000-8000-000000000001',
                             coalesce(created_at, 0), id)
           FROM spaces
          WHERE deleted_at IS NULL
            AND color NOT IN (SELECT color FROM palette))
INSERT INTO tags (id, space_id, name, color, position, created_at)
SELECT s.id, s.id, s.name,
       coalesce((SELECT p.color FROM palette p WHERE p.color = s.color),
                (SELECT f.color FROM unset u JOIN free f ON f.turn = u.turn WHERE u.id = s.id),
                'slate'),
       0, s.created_at
  FROM spaces s;

-- Everything in a space gets that tag.
INSERT INTO item_tags (id, item_id, tag_id, tagged)
SELECT id || ':' || space_id, id, space_id, 1 FROM tasks
UNION ALL
SELECT id || ':' || space_id, id, space_id, 1 FROM events
UNION ALL
SELECT id || ':' || space_id, id, space_id, 1 FROM feeds;

-- The new rows go into the change log like any edit made on this device,
-- stamped with the current time. A database that is only now being created
-- has no device id yet and nothing but the Inbox's tag, which needs no entry.
INSERT INTO changes (hlc, table_name, row_id, column_name, value)
SELECT printf('%012x-%04x-%s', device.millis + edit.turn / 65536, edit.turn % 65536, device.id),
       edit.table_name, edit.row_id, edit.column_name, edit.value
  FROM (SELECT row_number() OVER () - 1 AS turn, table_name, row_id, column_name, value
          FROM (SELECT 'tags' AS table_name, id AS row_id, 'space_id' AS column_name,
                       json_quote(space_id) AS value FROM tags
                UNION ALL SELECT 'tags', id, 'name', json_quote(name) FROM tags
                UNION ALL SELECT 'tags', id, 'color', json_quote(color) FROM tags
                UNION ALL SELECT 'tags', id, 'position', json_quote(position) FROM tags
                UNION ALL SELECT 'tags', id, 'created_at', json_quote(created_at) FROM tags
                UNION ALL SELECT 'item_tags', id, 'item_id', json_quote(item_id) FROM item_tags
                UNION ALL SELECT 'item_tags', id, 'tag_id', json_quote(tag_id) FROM item_tags
                UNION ALL SELECT 'item_tags', id, 'tagged', json_quote(tagged) FROM item_tags)
       ) AS edit,
       (SELECT value AS id,
               CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER) AS millis
          FROM local_settings
         WHERE key = 'device_id') AS device;

-- Spaces no longer have a color.
DELETE FROM changes WHERE table_name = 'spaces' AND column_name = 'color';
ALTER TABLE spaces DROP COLUMN color;
