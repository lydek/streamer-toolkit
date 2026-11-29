-- Redemptions settled on Twitch by what they played: fulfilled when every part played, refunded when one did not.
-- One row per Twitch redemption that arrived while this was on and queued something to play (a reward sound,
-- reward media). `waiting` until its results are in, `decided` while it is sent (once: the change from `waiting`
-- is the guard), then `done` or `failed` with the error code.
CREATE TABLE redemption_settlements (
    twitch_redemption_id TEXT PRIMARY KEY NOT NULL,
    reward_id TEXT NOT NULL,
    expected_parts INTEGER NOT NULL CHECK (expected_parts BETWEEN 1 AND 2),
    -- UTC, fixed-width RFC 3339 (microseconds).
    arrived_at TEXT NOT NULL,
    decision TEXT CHECK (decision IN ('fulfill', 'refund')),
    state TEXT NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'decided', 'done', 'failed')),
    error TEXT
);

CREATE INDEX redemption_settlements_state ON redemption_settlements (state);
