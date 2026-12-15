//! The request rules and the replies, and moving them to another reward.

use super::*;

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    /// The request rules and the replies.
    pub(crate) fn rules(&self) -> (SongRules, SongReplies) {
        let songs = settings::load(&self.data_dir).songs;
        (songs.rules, songs.replies)
    }

    /// Saves the request rules and replies once they are within the limits (blocked names trimmed, without a
    /// leading `@`, each once); they apply to requests from now on, never to what is queued. What was saved.
    pub(crate) fn set_rules(
        &self,
        mut rules: SongRules,
        replies: SongReplies,
    ) -> Result<(SongRules, SongReplies), RequestError> {
        let mut blocked: Vec<String> = Vec::new();
        for name in &rules.blocked {
            let name = name.trim().trim_start_matches('@').trim();
            if name.is_empty() || name.chars().count() > BLOCKED_NAME_MAX_CHARS {
                return Err(RequestError::InvalidRules);
            }
            if !blocked.iter().any(|b| normalize(b) == normalize(name)) {
                blocked.push(name.to_owned());
            }
        }
        let reward = |id: &Option<String>| {
            id.as_deref().is_none_or(|id| {
                (1..=REWARD_ID_MAX_CHARS).contains(&id.len())
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        };
        if !reward(&rules.reward_id)
            || !reward(&rules.random_reward_id)
            || (rules.reward_id.is_some() && rules.reward_id == rules.random_reward_id)
            || rules.random_days > SAME_SONG_DAYS_MAX
        {
            return Err(RequestError::InvalidRules);
        }
        let texts = [
            &replies.queued,
            &replies.random_queued,
            &replies.random_none,
            &replies.review,
            &replies.not_found,
            &replies.several,
            &replies.not_open,
            &replies.already_queued,
            &replies.full,
            &replies.too_many,
            &replies.cooldown,
            &replies.blocked,
        ];
        if !(1..=PER_VIEWER_MAX).contains(&rules.per_viewer)
            || rules.same_song_days > SAME_SONG_DAYS_MAX
            || blocked.len() > BLOCKED_MAX
            || texts.iter().any(|t| t.chars().count() > REPLY_MAX_CHARS)
        {
            return Err(RequestError::InvalidRules);
        }
        rules.blocked = blocked;
        let saved = settings::update(&self.data_dir, |s| {
            s.songs.rules = rules;
            s.songs.replies = replies;
        })
        .map_err(|_| RequestError::SaveFailed)?;
        Ok((saved.songs.rules, saved.songs.replies))
    }

    /// Points the 點歌 and 隨機點歌 settings at reward `to` where they used `from` (a reward taken over): which of
    /// the two used it, and why saving failed if it did.
    pub fn repoint_reward(&self, from: &str, to: &str) -> (bool, bool, Result<(), String>) {
        let rules = settings::load(&self.data_dir).songs.rules;
        let (song, random) = (
            rules.reward_id.as_deref() == Some(from),
            rules.random_reward_id.as_deref() == Some(from),
        );
        if !song && !random {
            return (false, false, Ok(()));
        }
        // Checked again inside the update, against the settings it writes.
        let (mut song, mut random) = (false, false);
        let saved = settings::update(&self.data_dir, |s| {
            let rules = &mut s.songs.rules;
            song = rules.reward_id.as_deref() == Some(from);
            random = rules.random_reward_id.as_deref() == Some(from);
            if song {
                rules.reward_id = Some(to.to_owned());
            }
            if random {
                rules.random_reward_id = Some(to.to_owned());
            }
        });
        (song, random, saved.map(|_| ()).map_err(|e| e.to_string()))
    }
}
