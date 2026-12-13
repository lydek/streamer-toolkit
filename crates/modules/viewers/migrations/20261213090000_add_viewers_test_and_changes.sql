-- 測試帳號: left out of the leaderboard and the credits.
ALTER TABLE viewers ADD COLUMN is_test INTEGER NOT NULL DEFAULT 0;

-- Changes made by hand in the viewer list, for its history. Deleted with the viewer.
CREATE TABLE viewer_changes (
    id TEXT PRIMARY KEY NOT NULL,
    twitch_user_id TEXT NOT NULL,
    -- marked_test or unmarked_test.
    kind TEXT NOT NULL,
    -- UTC, fixed-width RFC 3339 (microseconds), so text order is time order.
    changed_at TEXT NOT NULL
);

CREATE INDEX viewer_changes_viewer ON viewer_changes (twitch_user_id, changed_at);
CREATE INDEX viewer_changes_time ON viewer_changes (changed_at);
