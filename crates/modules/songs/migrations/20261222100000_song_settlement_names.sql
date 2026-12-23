-- Who a settlement is for and what they asked for, so one Twitch refuses can be found there by hand; a request that
-- never got into the queue has no row to tell it.
ALTER TABLE songs_settlements ADD COLUMN viewer_name TEXT;
ALTER TABLE songs_settlements ADD COLUMN asked TEXT;
