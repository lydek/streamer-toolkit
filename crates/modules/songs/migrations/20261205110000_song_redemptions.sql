-- 頻道點數點歌與隨機點歌 (docs/modules/songs.md).
-- 1: picked at random (隨機點歌).
ALTER TABLE songs_requests ADD COLUMN random INTEGER NOT NULL DEFAULT 0;
-- The channel point redemption that asked for it (Twitch's IDs); it is settled on Twitch when the request leaves.
ALTER TABLE songs_requests ADD COLUMN redemption_id TEXT;
ALTER TABLE songs_requests ADD COLUMN reward_id TEXT;
ALTER TABLE songs_reviews ADD COLUMN redemption_id TEXT;
ALTER TABLE songs_reviews ADD COLUMN reward_id TEXT;

-- One request or review per redemption.
CREATE UNIQUE INDEX songs_requests_redemption ON songs_requests (redemption_id) WHERE redemption_id IS NOT NULL;
CREATE UNIQUE INDEX songs_reviews_redemption ON songs_reviews (redemption_id) WHERE redemption_id IS NOT NULL;
-- Last requested, and last picked at random, per song.
CREATE INDEX songs_requests_song ON songs_requests (song_id, requested_at);

-- What each redemption came to, written with the change that decided it and sent to Twitch after: fulfilled when the
-- song was sung, refunded on every other way out. One row per redemption, so it is never settled twice.
CREATE TABLE songs_settlements (
    redemption_id TEXT PRIMARY KEY NOT NULL,
    reward_id TEXT NOT NULL,
    -- 1: fulfilled; 0: refunded.
    fulfil INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'done', 'failed')),
    -- Why Twitch did not take it (a stable `<area>.<reason>` code), when failed.
    error TEXT,
    -- UTC, fixed-width RFC 3339 (microseconds).
    decided_at TEXT NOT NULL
);

CREATE INDEX songs_settlements_pending ON songs_settlements (state) WHERE state = 'pending';
