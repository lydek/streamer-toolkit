//! Records viewers in the order they were first seen; while they wait, a viewer's sightings are one entry, so a slow
//! database grows the queue only by distinct viewers, up to a cap. Avatars of viewers who have none are looked up
//! beside it, as the database schedules them, so lookups never hold up the records.

use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use tokio::sync::{mpsc, oneshot};
use toolkit_core::{
    events::{Alert, ChannelPointsRedemption, ChatMessage, Source},
    twitch::{ProfileImages, is_twitch_image},
};

use crate::domain::Sighting;
use toolkit_core::time::Timestamp;

const AVATAR_BATCH: u32 = 100;
const AVATAR_WINDOW: Duration = Duration::from_millis(100);
const SIGHTING_BATCH: usize = 200;
const SIGHTING_WINDOW: Duration = Duration::from_millis(75);
/// How many distinct viewers wait to be recorded at most (the batch being written comes on top).
const PENDING_CAP: usize = 10_000;
const FIRST_RETRY: Duration = Duration::from_millis(500);
const MAX_RETRY: Duration = Duration::from_secs(30);
/// After a lookup that could not be done and did not say when to try again.
const LOOKUP_RETRY: Duration = Duration::from_secs(30);
/// After an answer without a usable avatar; also the longest wait a lookup may ask for.
const NO_AVATAR_RETRY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, thiserror::Error)]
#[error("viewers.storage_failed: {0}")]
pub(crate) struct RepositoryError(pub(crate) String);

/// What recording a sighting found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// The viewer has no avatar yet.
    pub(crate) no_avatar: bool,
    /// The toolkit had never seen this viewer before.
    pub(crate) new: bool,
    /// When the viewer was last seen before this sighting; `None` for a new one.
    pub(crate) last_seen_before: Option<Timestamp>,
}

/// What a chat message's sender was to the toolkit before it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChatSeen {
    /// Never seen before (the fallback for 第一次聊天).
    pub new: bool,
    /// When last seen before this message (any sighting, not only chat); `None` for a new viewer.
    pub last_seen_before: Option<Timestamp>,
}

/// A viewer waiting to be recorded: their sightings since the last write, as one.
#[derive(Debug, Clone)]
pub(crate) struct Pending {
    /// The latest names, and the latest roles any of them showed.
    pub(crate) sighting: Sighting,
    pub(crate) first: Timestamp,
    pub(crate) last: Timestamp,
}

pub(crate) trait ViewerRepository: Send + Sync + 'static {
    /// Adds each viewer or updates their name, roles (when known) and last seen.
    fn record(
        &self,
        sightings: &[Pending],
    ) -> impl Future<Output = Result<Vec<Recorded>, RepositoryError>> + Send;
    fn set_avatar(
        &self,
        user_id: &str,
        url: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// At most `limit` viewers without an avatar whose next lookup is due at `now`.
    fn due_avatars(
        &self,
        now: Timestamp,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;
    /// Schedules the next lookup of these viewers.
    fn postpone_avatars(
        &self,
        ids: &[String],
        until: Timestamp,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// The earliest scheduled lookup, when any viewer without an avatar has one.
    fn next_avatar_at(
        &self,
    ) -> impl Future<Output = Result<Option<Timestamp>, RepositoryError>> + Send;
}

type Answer = oneshot::Sender<ChatSeen>;

#[derive(Default)]
struct Queue {
    waiting: HashMap<String, (Pending, Option<Answer>)>,
    /// The keys of `waiting`, first seen first.
    order: VecDeque<String>,
    /// Sightings of new viewers not recorded since the last log, because the queue was full.
    turned_away: u64,
    /// The last write failed: nobody waits for an answer until one succeeds.
    failing: bool,
}

impl Queue {
    fn push(&mut self, sighting: Sighting, at: Timestamp, answer: Option<Answer>) {
        let answer = answer.filter(|_| !self.failing);
        if let Some((pending, _)) = self.waiting.get_mut(&sighting.user_id) {
            // Already seen by the sighting that waits, so answered now and never overtaking it.
            if let Some(answer) = answer {
                let _ = answer.send(ChatSeen {
                    new: false,
                    last_seen_before: Some(pending.last),
                });
            }
            let roles = sighting.roles.or(pending.sighting.roles);
            pending.sighting = Sighting { roles, ..sighting };
            pending.last = at;
        } else if self.waiting.len() < PENDING_CAP {
            let id = sighting.user_id.clone();
            self.order.push_back(id.clone());
            let pending = Pending {
                sighting,
                first: at,
                last: at,
            };
            self.waiting.insert(id, (pending, answer));
        } else {
            if self.turned_away == 0 {
                tracing::error!(
                    cap = PENDING_CAP,
                    "viewer queue full; new viewers are not recorded until it drains"
                );
            }
            self.turned_away += 1;
        }
    }

    fn take(&mut self, limit: usize) -> (Vec<Pending>, Vec<Option<Answer>>) {
        let n = limit.min(self.order.len());
        self.order
            .drain(..n)
            .filter_map(|id| self.waiting.remove(&id))
            .unzip()
    }
}

fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap()
}

pub struct ViewerService {
    queue: Arc<Mutex<Queue>>,
    /// Wakes the worker; dropping it ends the worker once the queue is empty.
    wake: mpsc::Sender<()>,
}

impl ViewerService {
    /// Spawns the workers; needs a Tokio runtime.
    pub(crate) fn start<R: ViewerRepository>(repo: R, profiles: Arc<dyn ProfileImages>) -> Self {
        let repo = Arc::new(repo);
        let queue = Arc::<Mutex<Queue>>::default();
        let (wake, woken) = mpsc::channel(1);
        // The lookups start at once: viewers from earlier runs may be waiting for an avatar.
        let (avatars, scheduled) = mpsc::channel(1);
        tokio::spawn(look_up_avatars(repo.clone(), profiles, scheduled));
        tokio::spawn(record_viewers(repo, queue.clone(), woken, avatars));
        Self { queue, wake }
    }

    fn push(&self, sighting: Sighting, answer: Option<Answer>) {
        let mut queue = lock(&self.queue);
        // Taken under the lock, so a viewer's times never go backwards.
        queue.push(sighting, Timestamp::now(), answer);
        drop(queue);
        let _ = self.wake.try_send(());
    }

    /// Simulated events never create or change viewers. The time is taken now, so a busy queue never makes a
    /// viewer look seen later than they were.
    fn see(&self, sighting: Sighting, source: Source) {
        if source == Source::Twitch {
            self.push(sighting, None);
        }
    }

    pub fn receive_chat(&self, m: &ChatMessage, source: Source) {
        self.see(Sighting::from_chat(m), source);
    }

    /// Records a chat message's sender like [`Self::receive_chat`] and tells what they were before it: never seen
    /// (the fallback for 第一次聊天 when Twitch's own mark cannot be read) or when last seen (the chat bot's 回訪),
    /// read before this sighting updates it. Nothing (not new, never seen) for simulations or when it cannot be
    /// stored now.
    pub fn receive_chat_seen(
        &self,
        m: &ChatMessage,
        source: Source,
    ) -> impl Future<Output = ChatSeen> + Send + use<> {
        let (seen, answer) = oneshot::channel();
        if source == Source::Twitch {
            self.push(Sighting::from_chat(m), Some(seen));
        } else {
            drop(seen);
        }
        async move { answer.await.unwrap_or_default() }
    }

    pub fn receive_alert(&self, a: &Alert, source: Source) {
        if let Some(sighting) = Sighting::from_alert(a) {
            self.see(sighting, source);
        }
    }

    pub fn receive_redemption(&self, r: &ChannelPointsRedemption, source: Source) {
        self.see(Sighting::from_redemption(r), source);
    }
}

async fn record_viewers<R: ViewerRepository>(
    repo: Arc<R>,
    queue: Arc<Mutex<Queue>>,
    mut woken: mpsc::Receiver<()>,
    avatars: mpsc::Sender<()>,
) {
    loop {
        let idle = lock(&queue).waiting.is_empty();
        if idle {
            if woken.recv().await.is_none() {
                break;
            }
            tokio::time::sleep(SIGHTING_WINDOW).await;
            continue;
        }
        let (batch, mut answers) = lock(&queue).take(SIGHTING_BATCH);
        // A database that keeps failing is retried until it takes the batch; nothing is dropped.
        let mut wait = FIRST_RETRY;
        let results = loop {
            match repo.record(&batch).await {
                Ok(results) => break results,
                Err(e) => {
                    let turned_away = {
                        let mut queue = lock(&queue);
                        queue.failing = true;
                        for (_, answer) in queue.waiting.values_mut() {
                            answer.take();
                        }
                        queue.turned_away
                    };
                    answers.iter_mut().for_each(|a| *a = None);
                    tracing::error!(error = %e, count = batch.len(), turned_away, retry_in = ?wait,
                        "viewer sightings not stored; trying again");
                    tokio::time::sleep(wait).await;
                    wait = (wait * 2).min(MAX_RETRY);
                }
            }
        };
        let turned_away = {
            let mut queue = lock(&queue);
            queue.failing = false;
            std::mem::take(&mut queue.turned_away)
        };
        if turned_away > 0 {
            tracing::warn!(
                count = turned_away,
                "sightings of new viewers not recorded: the queue was full"
            );
        }
        if results.iter().any(|r| r.no_avatar) {
            let _ = avatars.try_send(());
        }
        for (answer, recorded) in answers.into_iter().zip(results) {
            if let Some(answer) = answer {
                let _ = answer.send(ChatSeen {
                    new: recorded.new,
                    last_seen_before: recorded.last_seen_before,
                });
            }
        }
    }
}

/// Looks up the due avatars, then sleeps until the next one is due or a viewer without one is recorded. Ends when
/// the record worker does.
async fn look_up_avatars<R: ViewerRepository>(
    repo: Arc<R>,
    profiles: Arc<dyn ProfileImages>,
    mut scheduled: mpsc::Receiver<()>,
) {
    loop {
        let wait = match look_up_due(&*repo, &*profiles).await {
            Ok(Some(wait)) if wait.is_zero() => continue,
            Ok(wait) => wait.unwrap_or(NO_AVATAR_RETRY),
            Err(e) => {
                tracing::warn!(error = %e, "viewer avatar schedule not read or stored");
                tokio::time::sleep(LOOKUP_RETRY).await;
                continue;
            }
        };
        match tokio::time::timeout(wait, scheduled.recv()).await {
            Ok(None) => break,
            // Viewers recorded together are asked together.
            Ok(Some(())) => tokio::time::sleep(AVATAR_WINDOW).await,
            Err(_) => {}
        }
    }
}

/// One batch of due lookups. Returns how long until there is more to do (`None`: nothing scheduled).
async fn look_up_due<R: ViewerRepository>(
    repo: &R,
    profiles: &dyn ProfileImages,
) -> Result<Option<Duration>, RepositoryError> {
    let ids = repo.due_avatars(Timestamp::now(), AVATAR_BATCH).await?;
    if ids.is_empty() {
        let next = repo.next_avatar_at().await?;
        return Ok(next.map(|at| {
            Duration::try_from(at.duration_since(Timestamp::now())).unwrap_or_default()
        }));
    }
    let answer = tokio::time::timeout(Duration::from_secs(35), profiles.profile_images(&ids)).await;
    match answer {
        Ok(Ok(images)) => {
            let mut without = Vec::new();
            for id in &ids {
                match images.get(id).filter(|u| is_twitch_image(u)) {
                    Some(url) => repo.set_avatar(id, url).await?,
                    None => without.push(id.clone()),
                }
            }
            if !without.is_empty() {
                repo.postpone_avatars(&without, Timestamp::now() + NO_AVATAR_RETRY)
                    .await?;
            }
        }
        failed => {
            // Twitch's wait is for the whole account, so nobody else is asked meanwhile either.
            let wait = match failed {
                Ok(Err(wait)) => wait.min(NO_AVATAR_RETRY),
                _ => LOOKUP_RETRY,
            };
            repo.postpone_avatars(&ids, Timestamp::now() + wait).await?;
            tokio::time::sleep(wait).await;
        }
    }
    Ok(Some(Duration::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Roles;

    fn sighting(id: &str, name: &str, roles: Option<Roles>) -> Sighting {
        Sighting {
            user_id: id.into(),
            login: name.to_lowercase(),
            name: name.into(),
            roles,
        }
    }

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn a_waiting_viewer_is_one_entry_with_both_times_and_the_latest_known_values() {
        let vip = Roles {
            vip: true,
            ..Roles::default()
        };
        let mut queue = Queue::default();
        let (first, mut answered_first) = oneshot::channel();
        queue.push(sighting("7", "Old", Some(vip)), at(1), Some(first));
        let (again, mut answered_again) = oneshot::channel();
        queue.push(sighting("7", "New", None), at(2), Some(again));
        assert_eq!(
            answered_again.try_recv().unwrap(),
            ChatSeen {
                new: false,
                last_seen_before: Some(at(1)),
            }
        );
        assert!(answered_first.try_recv().is_err(), "waits for the write");
        let (batch, answers) = queue.take(10);
        assert_eq!(batch.len(), 1);
        assert_eq!((batch[0].first, batch[0].last), (at(1), at(2)));
        assert_eq!(batch[0].sighting, sighting("7", "New", Some(vip)));
        assert!(answers[0].is_some());
    }

    #[test]
    fn the_queue_never_holds_more_than_the_cap() {
        let mut queue = Queue::default();
        for _ in 0..PENDING_CAP + 5 {
            queue.push(
                sighting("7", "Same", None),
                at(1),
                Some(oneshot::channel().0),
            );
            queue.push(sighting("7", "Same", None), at(1), None);
        }
        assert_eq!((queue.waiting.len(), queue.order.len()), (1, 1));
        for n in 0..PENDING_CAP + 5 {
            let answer = (n % 2 == 0).then(|| oneshot::channel().0);
            queue.push(sighting(&format!("v{n}"), "Other", None), at(1), answer);
        }
        assert_eq!(
            (queue.waiting.len(), queue.order.len()),
            (PENDING_CAP, PENDING_CAP)
        );
        // "7" took one place.
        assert_eq!(queue.turned_away, 6);
        // A viewer already waiting is still merged.
        queue.push(sighting("7", "Renamed", None), at(2), None);
        assert_eq!(queue.waiting["7"].0.sighting.name, "Renamed");
        assert_eq!(queue.turned_away, 6);
    }
}
