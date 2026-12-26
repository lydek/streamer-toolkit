-- The title the last check saw, for the reminder that the next stream still has it (docs/architecture.md 本場摘要); NULL
-- for streams from before this was kept, or that no check saw.
ALTER TABLE stream_sessions ADD COLUMN title TEXT;
