-- Who did what the audit log records (25 December 2026): empty for the user,
-- otherwise the name of the assistant that acted through the app (see
-- `Vault::as_assistant`).
ALTER TABLE audit_log ADD COLUMN actor TEXT NOT NULL DEFAULT '';
