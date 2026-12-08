-- The rankings and counts leave out a partner channel's messages in Shared Chat; with this index they count the
-- channel's own messages per viewer on the index alone, never reading a payload. A query must repeat the expression
-- exactly (`json_extract(payload, '$.sharedFrom')`) for SQLite to use it.
CREATE INDEX chat_messages_own_user ON chat_messages (json_extract(payload, '$.sharedFrom'), user_id, sent_at);
