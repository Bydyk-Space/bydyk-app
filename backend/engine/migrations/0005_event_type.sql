-- An event has a type (meeting, appointment, conference or other) in place of
-- the yes/no conference flag. Only a conference has a conference status.
ALTER TABLE events ADD COLUMN event_type TEXT NOT NULL DEFAULT 'other';

UPDATE events SET event_type = 'conference' WHERE conference = 1;

ALTER TABLE events DROP COLUMN conference;

-- The change log names columns and holds JSON-encoded values, so it moves too.
UPDATE changes
   SET column_name = 'event_type',
       value = CASE WHEN value IN ('true', '1') THEN '"conference"' ELSE '"other"' END
 WHERE table_name = 'events' AND column_name = 'conference';
