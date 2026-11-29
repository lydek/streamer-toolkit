-- When a viewer without an avatar is next looked up (UTC, like the other times); NULL is due now.
ALTER TABLE viewers ADD COLUMN next_attempt_at TEXT;
CREATE INDEX viewers_avatar_due ON viewers (next_attempt_at) WHERE avatar_url IS NULL;
