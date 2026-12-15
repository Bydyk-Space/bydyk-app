-- A conference's status is about being there, not only about the talk
-- proposal: attending, submitted (a proposal is in), speaking (it was
-- accepted) or rejected. It replaces the submission status from 0003, whose
-- first and third values were named "to_submit" and "accepted".
ALTER TABLE events ADD COLUMN conference_status TEXT NOT NULL DEFAULT 'attending';

UPDATE events
   SET conference_status = CASE submission
           WHEN 'submitted' THEN 'submitted'
           WHEN 'accepted'  THEN 'speaking'
           WHEN 'rejected'  THEN 'rejected'
           ELSE 'attending'
       END;

ALTER TABLE events DROP COLUMN submission;

-- The change log names columns and holds JSON-encoded values, so it moves too.
UPDATE changes
   SET column_name = 'conference_status',
       value = CASE value
           WHEN '"submitted"' THEN '"submitted"'
           WHEN '"accepted"'  THEN '"speaking"'
           WHEN '"rejected"'  THEN '"rejected"'
           ELSE '"attending"'
       END
 WHERE table_name = 'events' AND column_name = 'submission';
