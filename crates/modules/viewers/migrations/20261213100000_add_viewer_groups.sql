-- 自訂身分組: the streamer's own viewer groups and who is in them.
CREATE TABLE viewer_groups (
    -- UUID v7, so id order is creation order.
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    -- #rrggbb.
    color TEXT NOT NULL,
    show_in_chat INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE viewer_group_members (
    group_id TEXT NOT NULL REFERENCES viewer_groups (id),
    twitch_user_id TEXT NOT NULL,
    PRIMARY KEY (group_id, twitch_user_id)
);

CREATE INDEX viewer_group_members_viewer ON viewer_group_members (twitch_user_id);

-- joined and left changes name the group as it was called then.
ALTER TABLE viewer_changes ADD COLUMN group_name TEXT;
