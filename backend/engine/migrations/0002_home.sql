-- The default space is called Home, no longer Inbox (24 December 2026). It
-- and its first tag are renamed only where they still have the old name, so
-- a name the user chose is kept. Where that name came from an edit, the edit
-- that won is rewritten as well, so the change log still agrees with the row.
UPDATE changes
SET value = '"Home"'
WHERE table_name IN ('spaces', 'tags')
  AND row_id = '00000000-0000-7000-8000-000000000001'
  AND column_name = 'name'
  AND value = '"Inbox"'
  AND hlc = (
      SELECT max(latest.hlc)
      FROM changes AS latest
      WHERE latest.table_name = changes.table_name
        AND latest.row_id = changes.row_id
        AND latest.column_name = changes.column_name
  );

UPDATE spaces
SET name = 'Home'
WHERE id = '00000000-0000-7000-8000-000000000001' AND name = 'Inbox';

UPDATE tags
SET name = 'Home'
WHERE id = '00000000-0000-7000-8000-000000000001' AND name = 'Inbox';
