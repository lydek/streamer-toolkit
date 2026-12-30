-- Counting a stretch of the log (the chat log's periods) reads no payload: without this every message is looked up.
CREATE INDEX chat_messages_counting ON chat_messages (sent_at, json_extract(payload, '$.sharedFrom'));
-- The index above starts with sent_at, so it serves what this one did.
DROP INDEX chat_messages_sent_at;
