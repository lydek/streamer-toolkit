-- VTuber Plus interactions: named lists of steps, run by hand or by the toolkit's events.
CREATE TABLE avatar_interactions (
    -- UUID v7, so ID order is creation order (the list order).
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    -- JSON array of steps, 1 to 5 (domain::Step).
    steps TEXT NOT NULL,
    -- JSON array of what runs it; empty until triggers are set.
    triggers TEXT NOT NULL DEFAULT '[]'
);
