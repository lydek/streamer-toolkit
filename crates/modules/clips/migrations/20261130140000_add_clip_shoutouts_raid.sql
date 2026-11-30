-- 1: sent by itself for a raid ("揪團自動").
ALTER TABLE clip_shoutouts ADD COLUMN raid INTEGER NOT NULL DEFAULT 0;
