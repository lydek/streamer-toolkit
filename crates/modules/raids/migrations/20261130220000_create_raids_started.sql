-- Raids the broadcaster started from the toolkit, so recently raided channels can be left out of the live list.
CREATE TABLE raids_started (
    id INTEGER PRIMARY KEY,
    target_id TEXT NOT NULL,
    started_at TEXT NOT NULL
);
CREATE INDEX raids_started_at ON raids_started (started_at);
