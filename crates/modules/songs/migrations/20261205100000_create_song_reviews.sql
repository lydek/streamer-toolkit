-- 待審核 (docs/modules/songs.md): requests from chat no song matched for sure, waiting for the streamer. A review
-- leaves this table once it is queued or skipped.
CREATE TABLE songs_reviews (
    -- UUID v7.
    id TEXT PRIMARY KEY NOT NULL,
    -- The viewer's words.
    words TEXT NOT NULL,
    viewer_id TEXT,
    viewer_name TEXT,
    -- The closest song open to requests, when one was close enough; NULL too once it was deleted.
    song_id TEXT REFERENCES songs_songs (id) ON DELETE SET NULL,
    -- How close, in percent; 0 without a suggestion.
    score INTEGER NOT NULL DEFAULT 0 CHECK (score BETWEEN 0 AND 100),
    -- UTC, fixed-width RFC 3339 (microseconds).
    requested_at TEXT NOT NULL
);

CREATE INDEX songs_reviews_requested ON songs_reviews (requested_at);
