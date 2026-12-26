-- 點歌頁的「正在唱」 (docs/modules/songs.md 點歌): since when a song is being sung, and what its redemption cost.
-- When it was started (UTC, fixed-width RFC 3339, microseconds); NULL for those started before this was kept.
ALTER TABLE songs_requests ADD COLUMN started_at TEXT;
-- Channel points spent, beside `redemption_id`; NULL for redemptions from before this was kept.
ALTER TABLE songs_requests ADD COLUMN redemption_cost INTEGER;
ALTER TABLE songs_reviews ADD COLUMN redemption_cost INTEGER;
