-- The user's answer to an invitation, for events that come from a feed.

-- A feed lists everyone invited to an event without saying which of them is
-- the user. This is the address to look for; empty when not given.
ALTER TABLE feeds ADD COLUMN email TEXT NOT NULL DEFAULT '';

-- The answer found for that address: 'accepted', 'declined', 'tentative' or
-- 'pending' (not answered yet). NULL when the feed has no email set or the
-- user is not among the event's attendees.
ALTER TABLE feed_events ADD COLUMN response TEXT;
