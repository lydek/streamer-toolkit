-- What the chat filter did about real chat (simulated messages never get here); kept as long as chat records.
CREATE TABLE chat_filter_actions (
    id TEXT PRIMARY KEY NOT NULL,
    -- UTC, fixed-width RFC 3339 (microseconds), so text order is time order.
    at TEXT NOT NULL,
    user_id TEXT NOT NULL,
    user_name TEXT NOT NULL,
    message TEXT NOT NULL,
    rule TEXT NOT NULL,
    action TEXT NOT NULL,
    timeout_seconds INTEGER,
    failed INTEGER NOT NULL,
    -- A timeout or ban as Twitch answered it, to tell it apart from a later one before lifting it.
    ban_created_at TEXT,
    ban_end_time TEXT,
    undone INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX chat_filter_actions_at ON chat_filter_actions (at);
