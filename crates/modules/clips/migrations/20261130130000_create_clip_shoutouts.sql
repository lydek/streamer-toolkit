-- Shoutouts sent from the SO page, shown per stream session ("本場 SO").
CREATE TABLE clip_shoutouts (
    -- UUID v7, so ID order is creation order.
    id TEXT PRIMARY KEY NOT NULL,
    -- The stream session it was made in; NULL: before the first stream.
    session TEXT,
    -- RFC 3339 with milliseconds.
    at TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    channel_login TEXT NOT NULL,
    -- Twitch text.
    channel_name TEXT NOT NULL,
    -- The clip it queued; all three NULL when none.
    clip_id TEXT,
    clip_title TEXT,
    clip_duration_ms INTEGER,
    -- NULL: the Twitch shoutout went out; else the code of why not.
    shoutout_error TEXT
);
CREATE INDEX clip_shoutouts_session ON clip_shoutouts (session, id);
