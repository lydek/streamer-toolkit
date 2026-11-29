-- The stream summary reads one session's records; without this it scans every record.
CREATE INDEX activity_events_session ON activity_events (session_id, occurred_at);
