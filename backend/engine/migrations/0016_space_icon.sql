-- An icon for each space, shown beside its name and as its switch in the
-- calendar's filter. One of the names in `spaces::Icon`; empty until one is
-- chosen, and a space without one shows the inbox for the Inbox and a folder
-- for the others.
ALTER TABLE spaces ADD COLUMN icon TEXT NOT NULL DEFAULT '';
