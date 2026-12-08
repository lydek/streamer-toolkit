-- 點歌的 KEY (docs/modules/songs.md 練唱): semitones up (+) or down (−) to sing a request in, for 練唱台, which takes −6
-- to +6. 0 is the song's own key; existing requests start there.
ALTER TABLE songs_requests ADD COLUMN key_shift INTEGER NOT NULL DEFAULT 0 CHECK (key_shift BETWEEN -6 AND 6);
