-- Time ranges of chat that was received but may not be saved (UTC, like the other times).
CREATE TABLE chat_gaps (
    id INTEGER PRIMARY KEY,
    started_at TEXT NOT NULL,
    ended_at TEXT NOT NULL,
    messages INTEGER NOT NULL DEFAULT 0,
    removals INTEGER NOT NULL DEFAULT 0,
    first_marks INTEGER NOT NULL DEFAULT 0,
    -- 1: a run ended without having saved everything; the range is a guess and the counts are unknown.
    estimated INTEGER NOT NULL DEFAULT 0
);
-- The one row exists while a run may hold unsaved chat; a clean end removes it.
CREATE TABLE chat_run (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    -- Everything received up to here is saved or in chat_gaps.
    saved_through TEXT NOT NULL
);
