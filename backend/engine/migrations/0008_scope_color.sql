-- A color for each scope, shown as a small mark on its tasks and events.
-- One of the names in `scopes::Color`; empty until one is chosen, and a
-- scope without one is shown in a color nobody else has taken.
ALTER TABLE scopes ADD COLUMN color TEXT NOT NULL DEFAULT '';
