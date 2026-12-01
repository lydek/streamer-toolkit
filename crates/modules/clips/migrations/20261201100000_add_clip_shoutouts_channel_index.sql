-- Channels shouted out before, one each with their latest shoutout (SO page suggestions).
CREATE INDEX clip_shoutouts_channel ON clip_shoutouts (channel_id, id);
